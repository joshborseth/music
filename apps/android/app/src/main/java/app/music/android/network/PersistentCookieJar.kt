package app.music.android.network

import android.content.Context
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.json.Json
import okhttp3.Cookie
import okhttp3.CookieJar
import okhttp3.HttpUrl

@Serializable
private data class StoredCookie(
    val name: String,
    val value: String,
    val expiresAt: Long,
    val domain: String,
    val path: String,
    val secure: Boolean,
    val httpOnly: Boolean,
    val hostOnly: Boolean,
) {
    fun toOkHttp(): Cookie {
        val builder = Cookie.Builder()
            .name(name)
            .value(value)
            .expiresAt(expiresAt)
            .path(path)
        if (hostOnly) builder.hostOnlyDomain(domain) else builder.domain(domain)
        if (secure) builder.secure()
        if (httpOnly) builder.httpOnly()
        return builder.build()
    }

    companion object {
        fun fromOkHttp(cookie: Cookie) = StoredCookie(
            name = cookie.name,
            value = cookie.value,
            expiresAt = cookie.expiresAt,
            domain = cookie.domain,
            path = cookie.path,
            secure = cookie.secure,
            httpOnly = cookie.httpOnly,
            hostOnly = cookie.hostOnly,
        )
    }
}

/**
 * SharedPreferences-backed OkHttp [CookieJar] so Better Auth session cookies
 * persist across app restarts and work identically across RPC, WebSocket, and Media3.
 */
class PersistentCookieJar(context: Context) : CookieJar {
    private val prefs = context.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
    private val json = Json { ignoreUnknownKeys = true }
    private val lock = Any()
    private val cookies = mutableListOf<Cookie>()

    init {
        val raw = prefs.getString(KEY_COOKIES, null)
        if (!raw.isNullOrBlank()) {
            runCatching {
                val now = System.currentTimeMillis()
                json.decodeFromString(ListSerializer(StoredCookie.serializer()), raw)
                    .filter { it.expiresAt > now }
                    .mapTo(cookies) { it.toOkHttp() }
            }
        }
    }

    override fun saveFromResponse(url: HttpUrl, cookies: List<Cookie>) {
        if (cookies.isEmpty()) return
        synchronized(lock) {
            val now = System.currentTimeMillis()
            for (incoming in cookies) {
                this.cookies.removeAll {
                    it.name == incoming.name &&
                        it.domain == incoming.domain &&
                        it.path == incoming.path
                }
                if (incoming.expiresAt > now && incoming.value.isNotEmpty()) {
                    this.cookies.add(incoming)
                }
            }
            persistLocked()
        }
    }

    override fun loadForRequest(url: HttpUrl): List<Cookie> {
        synchronized(lock) {
            val now = System.currentTimeMillis()
            val removed = cookies.removeAll { it.expiresAt <= now }
            if (removed) persistLocked()
            return cookies.filter { it.matches(url) }
        }
    }

    fun clear() {
        synchronized(lock) {
            cookies.clear()
            prefs.edit().remove(KEY_COOKIES).apply()
        }
    }

    private fun persistLocked() {
        val serialized = json.encodeToString(
            ListSerializer(StoredCookie.serializer()),
            cookies.map { StoredCookie.fromOkHttp(it) },
        )
        prefs.edit().putString(KEY_COOKIES, serialized).apply()
    }

    companion object {
        private const val PREFS_NAME = "joshify_cookies"
        private const val KEY_COOKIES = "cookies"
    }
}
