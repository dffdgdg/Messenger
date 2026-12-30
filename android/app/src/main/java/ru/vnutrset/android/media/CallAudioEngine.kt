package ru.vnutrset.android.media

import android.annotation.SuppressLint
import android.content.Context
import android.media.AudioAttributes
import android.media.AudioFormat
import android.media.AudioManager
import android.media.AudioRecord
import android.media.AudioTrack
import android.media.MediaRecorder
import android.media.audiofx.AcousticEchoCanceler
import android.media.audiofx.NoiseSuppressor
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import okhttp3.Request
import okhttp3.Response
import okhttp3.WebSocket
import okhttp3.WebSocketListener
import okio.ByteString
import okio.ByteString.Companion.toByteString
import io.github.jaredmdobson.concentus.OpusApplication
import io.github.jaredmdobson.concentus.OpusDecoder
import io.github.jaredmdobson.concentus.OpusEncoder
import ru.vnutrset.android.data.ApiClient
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.LinkedBlockingQueue
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicInteger
import kotlin.math.sqrt

/**
 * Real-time call audio engine speaking the exact `/ws/v1/calls/{call_id}/audio` binary format:
 * - Outbound: `[seq: u32 BE][opus_bytes]` (48 kHz mono, 20 ms / 960 samples, Concentus)
 * - Inbound:  `[sender_user_id: u64 BE][seq: u32 BE][opus_bytes]`
 *
 * Enables Android hardware [AcousticEchoCanceler] + [NoiseSuppressor] in `MODE_IN_COMMUNICATION`.
 */
class CallAudioEngine(
    private val context: Context,
    private val api: ApiClient,
    private val scope: CoroutineScope,
    private val onSpeakingChanged: (Boolean) -> Unit,
) {
    private val running = AtomicBoolean(false)
    private val muted = AtomicBoolean(false)
    private val seq = AtomicInteger(0)
    private val peerQueues = ConcurrentHashMap<Long, LinkedBlockingQueue<ByteArray>>()
    private val peerDecoders = ConcurrentHashMap<Long, OpusDecoder>()

    private var ws: WebSocket? = null
    private var wsJob: Job? = null
    private var captureThread: Thread? = null
    private var playbackThread: Thread? = null
    private var aec: AcousticEchoCanceler? = null
    private var ns: NoiseSuppressor? = null
    private var audioRecord: AudioRecord? = null
    private var audioTrack: AudioTrack? = null

    fun setMuted(value: Boolean) {
        muted.set(value)
        if (value) onSpeakingChanged(false)
    }

    fun setSpeakerphone(enabled: Boolean) {
        val am = context.getSystemService(Context.AUDIO_SERVICE) as AudioManager
        am.mode = AudioManager.MODE_IN_COMMUNICATION
        @Suppress("DEPRECATION")
        am.isSpeakerphoneOn = enabled
    }

    fun start(callId: String, initialMuted: Boolean, speakerOn: Boolean) {
        if (!running.compareAndSet(false, true)) return
        muted.set(initialMuted)
        setSpeakerphone(speakerOn)

        wsJob = scope.launch(Dispatchers.IO) {
            var backoffMs = 800L
            while (isActive && running.get()) {
                val ok = runCatching { connectAudioSocket(callId) }.getOrDefault(false)
                if (!running.get()) break
                delay(backoffMs)
                backoffMs = if (ok) 800L else (backoffMs * 2).coerceAtMost(8_000L)
            }
        }

        startCapture()
        startPlayback()
    }

    fun stop() {
        if (!running.compareAndSet(true, false)) return
        wsJob?.cancel()
        wsJob = null
        ws?.close(1000, "call left")
        ws = null
        captureThread?.interrupt()
        playbackThread?.interrupt()
        captureThread = null
        playbackThread = null
        runCatching { aec?.release() }
        runCatching { ns?.release() }
        aec = null
        ns = null
        runCatching { audioRecord?.stop(); audioRecord?.release() }
        runCatching { audioTrack?.stop(); audioTrack?.release() }
        audioRecord = null
        audioTrack = null
        peerQueues.clear()
        peerDecoders.clear()
        val am = context.getSystemService(Context.AUDIO_SERVICE) as AudioManager
        am.mode = AudioManager.MODE_NORMAL
        onSpeakingChanged(false)
    }

    private suspend fun connectAudioSocket(callId: String): Boolean {
        val ticket = api.issueWsTicket()
        val url = "${api.wsBaseUrl()}/ws/v1/calls/$callId/audio?ticket=$ticket"
        val done = kotlinx.coroutines.CompletableDeferred<Boolean>()
        var opened = false
        val listener = object : WebSocketListener() {
            override fun onOpen(webSocket: WebSocket, response: Response) {
                opened = true
            }

            override fun onMessage(webSocket: WebSocket, bytes: ByteString) {
                val raw = bytes.toByteArray()
                if (raw.size <= 12) return
                val buf = ByteBuffer.wrap(raw).order(ByteOrder.BIG_ENDIAN)
                val senderId = buf.long
                buf.int // seq (reserved for future jitter reordering)
                val opus = ByteArray(raw.size - 12)
                buf.get(opus)
                val q = peerQueues.getOrPut(senderId) { LinkedBlockingQueue(12) }
                if (q.size >= 12) q.poll()
                q.offer(opus)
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

    @SuppressLint("MissingPermission")
    private fun startCapture() {
        val minBuf = AudioRecord.getMinBufferSize(
            SAMPLE_RATE,
            AudioFormat.CHANNEL_IN_MONO,
            AudioFormat.ENCODING_PCM_16BIT,
        )
        if (minBuf <= 0) return

        captureThread = Thread({
            val record = runCatching {
                AudioRecord(
                    MediaRecorder.AudioSource.VOICE_COMMUNICATION,
                    SAMPLE_RATE,
                    AudioFormat.CHANNEL_IN_MONO,
                    AudioFormat.ENCODING_PCM_16BIT,
                    maxOf(minBuf * 2, FRAME_SAMPLES * 4),
                )
            }.getOrNull() ?: return@Thread
            audioRecord = record

            val sid = record.audioSessionId
            if (AcousticEchoCanceler.isAvailable()) {
                aec = AcousticEchoCanceler.create(sid)?.apply { enabled = true }
            }
            if (NoiseSuppressor.isAvailable()) {
                ns = NoiseSuppressor.create(sid)?.apply { enabled = true }
            }

            val encoder = OpusEncoder(SAMPLE_RATE, 1, OpusApplication.OPUS_APPLICATION_VOIP).apply {
                bitrate = 32_000
            }
            val pcm = ShortArray(FRAME_SAMPLES)
            val opusBuf = ByteArray(1500)
            var lastSpeaking = false

            runCatching { record.startRecording() }
            while (running.get() && !Thread.currentThread().isInterrupted) {
                val read = record.read(pcm, 0, FRAME_SAMPLES)
                if (read != FRAME_SAMPLES) continue
                if (muted.get()) {
                    if (lastSpeaking) {
                        lastSpeaking = false
                        onSpeakingChanged(false)
                    }
                    continue
                }
                var sumSq = 0.0
                for (s in pcm) {
                    val v = s / 32768.0
                    sumSq += v * v
                }
                val rms = sqrt(sumSq / FRAME_SAMPLES)
                val speaking = rms > 0.015
                if (speaking != lastSpeaking) {
                    lastSpeaking = speaking
                    onSpeakingChanged(speaking)
                }
                val socket = ws ?: continue
                val encodedLen = runCatching {
                    encoder.encode(pcm, 0, FRAME_SAMPLES, opusBuf, 0, opusBuf.size)
                }.getOrDefault(0)
                if (encodedLen <= 0) continue
                val packet = ByteBuffer.allocate(4 + encodedLen).order(ByteOrder.BIG_ENDIAN)
                packet.putInt(seq.getAndIncrement())
                packet.put(opusBuf, 0, encodedLen)
                socket.send(packet.array().toByteString())
            }
        }, "call-audio-capture").apply {
            isDaemon = true
            start()
        }
    }

    private fun startPlayback() {
        val minBuf = AudioTrack.getMinBufferSize(
            SAMPLE_RATE,
            AudioFormat.CHANNEL_OUT_MONO,
            AudioFormat.ENCODING_PCM_16BIT,
        )
        if (minBuf <= 0) return

        playbackThread = Thread({
            val track = runCatching {
                AudioTrack.Builder()
                    .setAudioAttributes(
                        AudioAttributes.Builder()
                            .setUsage(AudioAttributes.USAGE_VOICE_COMMUNICATION)
                            .setContentType(AudioAttributes.CONTENT_TYPE_SPEECH)
                            .build(),
                    )
                    .setAudioFormat(
                        AudioFormat.Builder()
                            .setEncoding(AudioFormat.ENCODING_PCM_16BIT)
                            .setSampleRate(SAMPLE_RATE)
                            .setChannelMask(AudioFormat.CHANNEL_OUT_MONO)
                            .build(),
                    )
                    .setBufferSizeInBytes(maxOf(minBuf * 2, FRAME_SAMPLES * 4))
                    .setTransferMode(AudioTrack.MODE_STREAM)
                    .build()
            }.getOrNull() ?: return@Thread
            audioTrack = track
            runCatching { track.play() }

            val mixed = IntArray(FRAME_SAMPLES)
            val peerPcm = ShortArray(FRAME_SAMPLES)
            val outPcm = ShortArray(FRAME_SAMPLES)

            while (running.get() && !Thread.currentThread().isInterrupted) {
                mixed.fill(0)
                var hasAudio = false
                for ((peerId, q) in peerQueues) {
                    val pkt = q.poll() ?: continue
                    val dec = peerDecoders.getOrPut(peerId) { OpusDecoder(SAMPLE_RATE, 1) }
                    val decoded = runCatching {
                        dec.decode(pkt, 0, pkt.size, peerPcm, 0, FRAME_SAMPLES, false)
                    }.getOrDefault(0)
                    if (decoded == FRAME_SAMPLES) {
                        hasAudio = true
                        for (i in 0 until FRAME_SAMPLES) {
                            mixed[i] += peerPcm[i].toInt()
                        }
                    }
                }
                if (hasAudio) {
                    for (i in 0 until FRAME_SAMPLES) {
                        outPcm[i] = mixed[i].coerceIn(Short.MIN_VALUE.toInt(), Short.MAX_VALUE.toInt()).toShort()
                    }
                    track.write(outPcm, 0, FRAME_SAMPLES)
                } else {
                    Thread.sleep(10)
                }
            }
        }, "call-audio-playback").apply {
            isDaemon = true
            start()
        }
    }

    companion object {
        private const val SAMPLE_RATE = 48_000
        private const val FRAME_SAMPLES = 960 // 20 ms
    }
}
