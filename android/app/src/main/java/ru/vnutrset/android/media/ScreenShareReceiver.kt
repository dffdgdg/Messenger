package ru.vnutrset.android.media

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import okhttp3.Request
import okhttp3.Response
import okhttp3.WebSocket
import okhttp3.WebSocketListener
import okio.ByteString
import ru.vnutrset.android.data.ApiClient
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.util.concurrent.atomic.AtomicBoolean

data class ScreenFrame(
    val presenterId: Long,
    val bitmap: Bitmap,
    val width: Int,
    val height: Int,
    val fps: Int,
)

/**
 * Receives live JPEG frames from `/ws/v1/calls/{call_id}/screen`:
 * `[presenter_user_id: u64 BE][seq: u32 BE][width: u16 BE][height: u16 BE][jpeg_bytes]`.
 */
class ScreenShareReceiver(
    private val api: ApiClient,
    private val scope: CoroutineScope,
) {
    private val _frame = MutableStateFlow<ScreenFrame?>(null)
    val frame: StateFlow<ScreenFrame?> = _frame

    private val running = AtomicBoolean(false)
    private var ws: WebSocket? = null
    private var loopJob: Job? = null

    fun start(callId: String) {
        if (!running.compareAndSet(false, true)) return
        loopJob = scope.launch(Dispatchers.IO) {
            var backoffMs = 800L
            while (isActive && running.get()) {
                val ok = runCatching { connectOnce(callId) }.getOrDefault(false)
                if (!running.get()) break
                delay(backoffMs)
                backoffMs = if (ok) 800L else (backoffMs * 2).coerceAtMost(8_000L)
            }
        }
    }

    fun stop() {
        running.set(false)
        loopJob?.cancel()
        loopJob = null
        ws?.close(1000, "screen viewer closed")
        ws = null
        _frame.value = null
    }

    private suspend fun connectOnce(callId: String): Boolean {
        val ticket = api.issueWsTicket()
        val url = "${api.wsBaseUrl()}/ws/v1/calls/$callId/screen?ticket=$ticket"
        val done = kotlinx.coroutines.CompletableDeferred<Boolean>()
        var opened = false
        var lastSeq = -1L
        var lastPresenter = -1L
        var fpsCount = 0
        var fpsWindowStart = System.currentTimeMillis()
        var currentFps = 0

        val listener = object : WebSocketListener() {
            override fun onOpen(webSocket: WebSocket, response: Response) {
                opened = true
            }

            override fun onMessage(webSocket: WebSocket, bytes: ByteString) {
                val raw = bytes.toByteArray()
                if (raw.size <= 16) return
                val buf = ByteBuffer.wrap(raw).order(ByteOrder.BIG_ENDIAN)
                val presenterId = buf.long
                val seq = buf.int.toLong() and 0xFFFF_FFFFL
                val width = buf.short.toInt() and 0xFFFF
                val height = buf.short.toInt() and 0xFFFF
                if (presenterId != lastPresenter) {
                    lastPresenter = presenterId
                    lastSeq = -1L
                }
                if (seq <= lastSeq && lastSeq - seq < 10_000L) return
                lastSeq = seq

                val bmp = BitmapFactory.decodeByteArray(raw, 16, raw.size - 16) ?: return
                fpsCount++
                val now = System.currentTimeMillis()
                if (now - fpsWindowStart >= 1_000L) {
                    currentFps = fpsCount
                    fpsCount = 0
                    fpsWindowStart = now
                }
                _frame.value = ScreenFrame(
                    presenterId = presenterId,
                    bitmap = bmp,
                    width = width,
                    height = height,
                    fps = currentFps,
                )
            }

            override fun onClosed(webSocket: WebSocket, code: Int, reason: String) {
                done.complete(opened)
            }

            override fun onFailure(webSocket: WebSocket, t: Throwable, response: Response?) {
                done.complete(opened)
            }
        }
        val socket = api.http.newWebSocket(Request.Builder().url(url).build(), listener)
        ws = socket
        val res = done.await()
        if (ws === socket) ws = null
        return res
    }
}
