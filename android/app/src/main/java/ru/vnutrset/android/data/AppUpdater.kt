package ru.vnutrset.android.data

import android.content.Context
import android.content.Intent
import android.net.Uri
import androidx.core.content.FileProvider
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import okhttp3.OkHttpClient
import okhttp3.Request
import ru.vnutrset.android.BuildConfig
import java.io.File
import java.io.IOException
import java.util.concurrent.TimeUnit

@Serializable
data class AppUpdateManifest(
    @SerialName("version_code") val versionCode: Int,
    @SerialName("version_name") val versionName: String,
    @SerialName("apk_url") val apkUrl: String,
    val notes: String = "",
)

/**
 * Checks GitHub Releases (`android-latest/version.json`) and launches the system
 * installer for newer APKs downloaded into app cache via [FileProvider].
 */
object AppUpdater {
    private val http: OkHttpClient = OkHttpClient.Builder()
        .connectTimeout(8, TimeUnit.SECONDS)
        .readTimeout(60, TimeUnit.SECONDS)
        .followRedirects(true)
        .build()

    suspend fun checkForUpdate(): AppUpdateManifest? = withContext(Dispatchers.IO) {
        val bust = System.currentTimeMillis()
        val sep = if (BuildConfig.UPDATE_MANIFEST_URL.contains('?')) '&' else '?'
        val req = Request.Builder()
            .url("${BuildConfig.UPDATE_MANIFEST_URL}${sep}t=$bust")
            .header("Cache-Control", "no-cache, no-store")
            .header("Pragma", "no-cache")
            .build()
        http.newCall(req).execute().use { resp ->
            if (!resp.isSuccessful) return@withContext null
            val raw = resp.body?.string().orEmpty()
            val manifest = AppJson.decodeFromString<AppUpdateManifest>(raw)
            if (manifest.versionCode > BuildConfig.VERSION_CODE && manifest.apkUrl.startsWith("https://")) {
                manifest
            } else {
                null
            }
        }
    }

    suspend fun downloadAndInstall(context: Context, manifest: AppUpdateManifest): Result<Unit> =
        withContext(Dispatchers.IO) {
            runCatching {
                val updatesDir = File(context.cacheDir, "updates").apply { mkdirs() }
                val apkFile = File(updatesDir, "vnutrset-android.apk")
                val req = Request.Builder().url(manifest.apkUrl).build()
                http.newCall(req).execute().use { resp ->
                    if (!resp.isSuccessful) {
                        throw IOException("Не удалось скачать обновление (HTTP ${resp.code})")
                    }
                    val body = resp.body ?: throw IOException("Пустой ответ сервера")
                    apkFile.outputStream().use { out ->
                        body.byteStream().copyTo(out)
                    }
                }
                val uri: Uri = FileProvider.getUriForFile(
                    context,
                    "${context.packageName}.fileprovider",
                    apkFile,
                )
                val installIntent = Intent(Intent.ACTION_VIEW).apply {
                    setDataAndType(uri, "application/vnd.android.package-archive")
                    addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
                    addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                }
                context.startActivity(installIntent)
            }
        }
}
