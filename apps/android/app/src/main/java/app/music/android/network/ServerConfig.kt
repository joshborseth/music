package app.music.android.network

import android.content.Context
import android.os.Build
import app.music.android.protocol.SessionProtocol
import java.util.UUID
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

/**
 * Persistent server address and device identity for this Android phone.
 */
class ServerConfig(context: Context) {
    private val prefs = context.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)

    private val _origin = MutableStateFlow(
        normalizeOrigin(prefs.getString(KEY_ORIGIN, DEFAULT_PUBLIC_ORIGIN) ?: DEFAULT_PUBLIC_ORIGIN),
    )
    val origin: StateFlow<String> = _origin.asStateFlow()

    val deviceId: String = prefs.getString(KEY_DEVICE_ID, null) ?: UUID.randomUUID().toString().also { id ->
        prefs.edit().putString(KEY_DEVICE_ID, id).apply()
    }

    val deviceName: String = prefs.getString(KEY_DEVICE_NAME, null)
        ?: defaultDeviceName().also { name ->
            prefs.edit().putString(KEY_DEVICE_NAME, name).apply()
        }

    fun setOrigin(raw: String): String {
        val normalized = normalizeOrigin(raw)
        prefs.edit().putString(KEY_ORIGIN, normalized).apply()
        _origin.value = normalized
        return normalized
    }

    fun sessionWebSocketUrl(originValue: String = origin.value): String {
        val wsScheme = when {
            originValue.startsWith("https://") -> "wss://" + originValue.removePrefix("https://")
            originValue.startsWith("http://") -> "ws://" + originValue.removePrefix("http://")
            else -> "wss://$originValue"
        }
        return wsScheme.trimEnd('/') + SessionProtocol.SESSION_PATH
    }

    fun audioUrl(videoId: String, originValue: String = origin.value): String =
        originValue.trimEnd('/') + SessionProtocol.audioPath(videoId)

    companion object {
        private const val PREFS_NAME = "joshify_config"
        private const val KEY_ORIGIN = "server_origin"
        private const val KEY_DEVICE_ID = "device_id"
        private const val KEY_DEVICE_NAME = "device_name"

        const val DEFAULT_PUBLIC_ORIGIN = "https://joshify.tail76a394.ts.net"
        const val DEFAULT_LAN_ORIGIN = "http://192.168.1.67:4310"

        fun normalizeOrigin(raw: String): String {
            val trimmed = raw.trim().trimEnd('/')
            if (trimmed.isEmpty()) return DEFAULT_PUBLIC_ORIGIN
            return if (trimmed.startsWith("http://") || trimmed.startsWith("https://")) {
                trimmed
            } else {
                "https://$trimmed"
            }
        }

        private fun defaultDeviceName(): String {
            val model = Build.MODEL?.trim().orEmpty()
            return if (model.isNotEmpty()) model else "Android"
        }
    }
}
