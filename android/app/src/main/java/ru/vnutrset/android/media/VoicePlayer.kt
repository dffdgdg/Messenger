package ru.vnutrset.android.media

import android.content.Context
import android.media.MediaPlayer
import android.media.PlaybackParams
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import ru.vnutrset.android.data.ApiClient
import java.io.File

data class VoicePlayState(
    val messageId: Long? = null,
    val playing: Boolean = false,
    val positionMs: Int = 0,
    val durationMs: Int = 0,
    val speed: Float = 1f,
)

/**
 * Plays server-hosted Ogg/Opus voice messages natively via [MediaPlayer]
 * with speed control (`1x`, `1.5x`, `2x`).
 */
class VoicePlayer(
    private val context: Context,
    private val api: ApiClient,
    private val scope: CoroutineScope,
) {
    private val _state = MutableStateFlow(VoicePlayState())
    val state: StateFlow<VoicePlayState> = _state

    private var player: MediaPlayer? = null
    private var ticker: Job? = null

    fun toggle(messageId: Long, downloadUrl: String, fallbackDurationMs: Int) {
        val cur = _state.value
        if (cur.messageId == messageId && player != null) {
            if (cur.playing) {
                runCatching { player?.pause() }
                _state.value = cur.copy(playing = false)
            } else {
                runCatching {
                    applySpeed(cur.speed)
                    player?.start()
                }
                _state.value = cur.copy(playing = true)
            }
            return
        }

        stop()
        scope.launch(Dispatchers.IO) {
            val res = runCatching {
                val dir = File(context.cacheDir, "voice").apply { mkdirs() }
                val cached = File(dir, "voice_$messageId.ogg")
                if (!cached.exists() || cached.length() == 0L) {
                    val bytes = api.downloadAuthorized(downloadUrl)
                    cached.writeBytes(bytes)
                }
                cached
            }
            val file = res.getOrNull() ?: return@launch
            scope.launch(Dispatchers.Main) {
                val speed = _state.value.speed
                val mp = MediaPlayer()
                runCatching {
                    mp.setDataSource(file.absolutePath)
                    mp.prepare()
                    mp.setOnCompletionListener {
                        _state.value = VoicePlayState(speed = _state.value.speed)
                    }
                    player = mp
                    applySpeed(speed)
                    mp.start()
                    val dur = mp.duration.takeIf { it > 0 } ?: fallbackDurationMs
                    _state.value = VoicePlayState(
                        messageId = messageId,
                        playing = true,
                        positionMs = 0,
                        durationMs = dur,
                        speed = speed,
                    )
                    startTicker()
                }.onFailure {
                    mp.release()
                }
            }
        }
    }

    fun cycleSpeed() {
        val next = when (_state.value.speed) {
            1f -> 1.5f
            1.5f -> 2f
            else -> 1f
        }
        _state.value = _state.value.copy(speed = next)
        if (_state.value.playing) {
            applySpeed(next)
        }
    }

    fun seekToFraction(messageId: Long, fraction: Float) {
        val cur = _state.value
        val mp = player ?: return
        if (cur.messageId != messageId || cur.durationMs <= 0) return
        val target = (cur.durationMs * fraction.coerceIn(0f, 1f)).toInt()
        runCatching {
            mp.seekTo(target)
            _state.value = cur.copy(positionMs = target)
        }
    }

    private fun applySpeed(speed: Float) {
        val mp = player ?: return
        runCatching {
            val params: PlaybackParams = mp.playbackParams
            params.speed = speed
            mp.playbackParams = params
        }
    }

    private fun startTicker() {
        ticker?.cancel()
        ticker = scope.launch(Dispatchers.Main) {
            while (isActive) {
                val mp = player ?: break
                val cur = _state.value
                if (cur.playing) {
                    val pos = runCatching { mp.currentPosition }.getOrDefault(cur.positionMs)
                    val dur = runCatching { mp.duration }.getOrDefault(cur.durationMs).coerceAtLeast(cur.durationMs)
                    _state.value = cur.copy(positionMs = pos, durationMs = dur)
                }
                delay(120L)
            }
        }
    }

    fun stop() {
        ticker?.cancel()
        ticker = null
        runCatching {
            player?.stop()
            player?.release()
        }
        player = null
        _state.value = VoicePlayState(speed = _state.value.speed)
    }
}
