package ru.vnutrset.android.data

import android.content.Context
import android.content.SharedPreferences
import androidx.security.crypto.EncryptedSharedPreferences
import androidx.security.crypto.MasterKey

/**
 * Persists server origin (editable for local Wi-Fi testing) and refresh token
 * using Android Keystore (`EncryptedSharedPreferences`, AES-256-GCM).
 */
class SessionStore(context: Context) {
    private val prefs: SharedPreferences = runCatching {
        val masterKey = MasterKey.Builder(context)
            .setKeyScheme(MasterKey.KeyScheme.AES256_GCM)
            .build()
        EncryptedSharedPreferences.create(
            context,
            PREFS_NAME,
            masterKey,
            EncryptedSharedPreferences.PrefKeyEncryptionScheme.AES256_SIV,
            EncryptedSharedPreferences.PrefValueEncryptionScheme.AES256_GCM,
        )
    }.getOrElse {
        context.getSharedPreferences(PREFS_NAME_FALLBACK, Context.MODE_PRIVATE)
    }

    var serverUrl: String
        get() = prefs.getString(KEY_SERVER_URL, DEFAULT_SERVER_URL) ?: DEFAULT_SERVER_URL
        set(value) = prefs.edit().putString(KEY_SERVER_URL, normalizeUrl(value)).apply()

    var refreshToken: String?
        get() = prefs.getString(KEY_REFRESH_TOKEN, null)?.takeIf { it.isNotBlank() }
        set(value) {
            val editor = prefs.edit()
            if (value.isNullOrBlank()) {
                editor.remove(KEY_REFRESH_TOKEN)
            } else {
                editor.putString(KEY_REFRESH_TOKEN, value)
            }
            editor.apply()
        }

    var lastUsername: String
        get() = prefs.getString(KEY_USERNAME, "") ?: ""
        set(value) = prefs.edit().putString(KEY_USERNAME, value.trim()).apply()

    private val uiPrefs: SharedPreferences =
        context.getSharedPreferences(UI_PREFS_NAME, Context.MODE_PRIVATE)

    var themeMode: String
        get() = uiPrefs.getString(KEY_THEME_MODE, "dark") ?: "dark"
        set(value) = uiPrefs.edit().putString(KEY_THEME_MODE, value).apply()

    fun loadAllDrafts(): Map<Long, String> {
        val out = mutableMapOf<Long, String>()
        for ((k, v) in uiPrefs.all) {
            if (k.startsWith(DRAFT_PREFIX) && v is String && v.isNotBlank()) {
                val cid = k.removePrefix(DRAFT_PREFIX).toLongOrNull() ?: continue
                out[cid] = v
            }
        }
        return out
    }

    fun setDraft(chatId: Long, text: String) {
        val editor = uiPrefs.edit()
        if (text.isBlank()) {
            editor.remove("$DRAFT_PREFIX$chatId")
        } else {
            editor.putString("$DRAFT_PREFIX$chatId", text)
        }
        editor.apply()
    }

    fun clearDrafts() {
        val editor = uiPrefs.edit()
        uiPrefs.all.keys.filter { it.startsWith(DRAFT_PREFIX) }.forEach { editor.remove(it) }
        editor.apply()
    }

    fun clearAuth() {
        refreshToken = null
    }

    companion object {
        private const val PREFS_NAME = "vnutrset_secure_session"
        private const val PREFS_NAME_FALLBACK = "vnutrset_session_fallback"
        private const val UI_PREFS_NAME = "vnutrset_ui_prefs"
        private const val KEY_SERVER_URL = "server_url"
        private const val KEY_REFRESH_TOKEN = "refresh_token"
        private const val KEY_USERNAME = "username"
        private const val KEY_THEME_MODE = "theme_mode"
        private const val DRAFT_PREFIX = "draft_"
        const val DEFAULT_SERVER_URL = "http://192.168.1.1:8080"

        fun normalizeUrl(raw: String): String {
            var clean = raw.trim().trimEnd('/')
            if (clean.isEmpty()) return DEFAULT_SERVER_URL
            if (!clean.startsWith("http://") && !clean.startsWith("https://")) {
                clean = "http://$clean"
            }
            return clean
        }
    }
}
