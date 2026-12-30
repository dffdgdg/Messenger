package ru.vnutrset.android.data

import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import okhttp3.Request
import okhttp3.Response
import okhttp3.WebSocket
import okhttp3.WebSocketListener
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicLong

/**
 * Maintains the single-use-ticket `/ws/v1` connection with heartbeat ping and exponential backoff.
 */
class RealtimeWsClient(
    private val api: ApiClient,
    private val scope: CoroutineScope,
) {
    private val _events = MutableSharedFlow<ServerEvent>(extraBufferCapacity = 128)
    val events: SharedFlow<ServerEvent> = _events

    private val running = AtomicBoolean(false)
    private val pingNonce = AtomicLong(1L)
    private var loopJob: Job? = null
    private var socket: WebSocket? = null

    fun start() {
        if (!running.compareAndSet(false, true)) return
        loopJob = scope.launch(Dispatchers.IO) {
            var backoffMs = 1_000L
            while (isActive && running.get()) {
                val connectedOk = runCatching { connectOnce() }.getOrDefault(false)
                if (!running.get()) break
                _events.tryEmit(ServerEvent.Disconnected)
                delay(backoffMs)
                backoffMs = if (connectedOk) 1_000L else (backoffMs * 2).coerceAtMost(30_000L)
            }
        }
    }

    fun stop() {
        running.set(false)
        socket?.close(1000, "client stop")
        socket = null
        loopJob?.cancel()
        loopJob = null
    }

    fun sendMediaState(callId: String, isMuted: Boolean, isSpeaking: Boolean) {
        val json = """{"type":"call_media_state","call_id":"$callId","is_muted":$isMuted,"is_speaking":$isSpeaking}"""
        socket?.send(json)
    }

    fun sendTyping(chatId: Long, isTyping: Boolean) {
        val json = """{"type":"typing","chat_id":$chatId,"is_typing":$isTyping}"""
        socket?.send(json)
    }

    private suspend fun connectOnce(): Boolean {
        val ticket = api.issueWsTicket()
        val url = "${api.wsBaseUrl()}/ws/v1?ticket=$ticket"
        val done = kotlinx.coroutines.CompletableDeferred<Boolean>()
        var hadOpen = false
        val listener = object : WebSocketListener() {
            override fun onOpen(webSocket: WebSocket, response: Response) {
                hadOpen = true
                webSocket.send("""{"type":"hello","protocol_version":1}""")
                _events.tryEmit(ServerEvent.Connected)
            }

            override fun onMessage(webSocket: WebSocket, text: String) {
                ApiClient.parseServerEvent(text)?.let { _events.tryEmit(it) }
            }

            override fun onClosing(webSocket: WebSocket, code: Int, reason: String) {
                webSocket.close(code, reason)
            }

            override fun onClosed(webSocket: WebSocket, code: Int, reason: String) {
                done.complete(hadOpen)
            }

            override fun onFailure(webSocket: WebSocket, t: Throwable, response: Response?) {
                done.complete(hadOpen)
            }
        }
        val req = Request.Builder().url(url).build()
        val ws = api.http.newWebSocket(req, listener)
        socket = ws

        val pingJob = scope.launch(Dispatchers.IO) {
            while (isActive && !done.isCompleted) {
                delay(25_000L)
                ws.send("""{"type":"ping","nonce":${pingNonce.getAndIncrement()}}""")
            }
        }
        val result = done.await()
        pingJob.cancel()
        if (socket === ws) socket = null
        return result
    }
}
