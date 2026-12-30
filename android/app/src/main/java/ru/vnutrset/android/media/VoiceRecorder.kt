package ru.vnutrset.android.media

import android.content.Context
import android.media.MediaRecorder
import android.os.Build
import java.io.File
import kotlin.math.abs

data class RecordedVoice(
    val bytes: ByteArray,
    val durationMs: Int,
    val waveform: List<Int>,
)

/**
 * Records Ogg/Opus voice messages natively using Android 10+ (API 29+) `MediaRecorder`.
 */
class VoiceRecorder(private val context: Context) {
    private var recorder: MediaRecorder? = null
    private var outputFile: File? = null
    private var startedAtMs: Long = 0L
    private val amplitudeSamples = mutableListOf<Int>()

    fun isSupported(): Boolean = Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q

    fun start(): Result<Unit> {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.Q) {
            return Result.failure(IllegalStateException("Запись голосовых требует Android 10 или выше"))
        }
        cancel()
        return runCatching {
            val dir = File(context.cacheDir, "voice").apply { mkdirs() }
            val file = File(dir, "rec_${System.currentTimeMillis()}.ogg")
            val mr = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
                MediaRecorder(context)
            } else {
                @Suppress("DEPRECATION")
                MediaRecorder()
            }
            mr.setAudioSource(MediaRecorder.AudioSource.MIC)
            mr.setOutputFormat(MediaRecorder.OutputFormat.OGG)
            mr.setAudioEncoder(MediaRecorder.AudioEncoder.OPUS)
            mr.setAudioSamplingRate(48_000)
            mr.setAudioEncodingBitRate(32_000)
            mr.setOutputFile(file.absolutePath)
            mr.prepare()
            mr.start()
            recorder = mr
            outputFile = file
            startedAtMs = System.currentTimeMillis()
            amplitudeSamples.clear()
        }
    }

    fun sampleAmplitude(): Int {
        val raw = runCatching { recorder?.maxAmplitude ?: 0 }.getOrDefault(0)
        val norm = ((raw / 32767f) * 255f).toInt().coerceIn(0, 255)
        if (amplitudeSamples.size < 256) {
            amplitudeSamples.add(norm)
        }
        return norm
    }

    fun elapsedMs(): Int = (System.currentTimeMillis() - startedAtMs).toInt().coerceAtLeast(0)

    fun stopAndRead(): Result<RecordedVoice> {
        val mr = recorder ?: return Result.failure(IllegalStateException("Запись не запущена"))
        val file = outputFile ?: return Result.failure(IllegalStateException("Файл записи не найден"))
        val dur = elapsedMs().coerceAtLeast(500)
        recorder = null
        outputFile = null
        return runCatching {
            mr.stop()
            mr.release()
            val bytes = file.readBytes()
            file.delete()
            val waveform = downsampleWaveform(amplitudeSamples, 32)
            amplitudeSamples.clear()
            RecordedVoice(bytes = bytes, durationMs = dur, waveform = waveform)
        }.onFailure {
            runCatching { mr.release() }
            file.delete()
            amplitudeSamples.clear()
        }
    }

    fun cancel() {
        runCatching {
            recorder?.stop()
            recorder?.release()
        }
        recorder = null
        outputFile?.delete()
        outputFile = null
        amplitudeSamples.clear()
    }

    private fun downsampleWaveform(src: List<Int>, targetBars: Int): List<Int> {
        if (src.isEmpty()) return List(targetBars) { 64 }
        return List(targetBars) { idx ->
            val from = (idx * src.size) / targetBars
            val to = (((idx + 1) * src.size) / targetBars).coerceAtLeast(from + 1).coerceAtMost(src.size)
            var peak = 24
            for (i in from until to) {
                peak = maxOf(peak, abs(src[i]))
            }
            peak.coerceIn(0, 255)
        }
    }
}
