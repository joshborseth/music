package app.music.android.network

import app.music.android.protocol.SIGNED_IN_PATH
import app.music.android.protocol.SIGN_IN_PATH
import app.music.android.protocol.SIGN_OUT_PATH
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import okhttp3.FormBody
import okhttp3.OkHttpClient
import okhttp3.Request

sealed interface AuthCheckResult {
    data object Ready : AuthCheckResult
    data object NeedsSignIn : AuthCheckResult
    data class Unreachable(val message: String) : AuthCheckResult
}

sealed interface SignInResult {
    data object Success : SignInResult
    data object WrongPassword : SignInResult
    data object TooManyTries : SignInResult
    data class Failed(val message: String) : SignInResult
}

/**
 * Native HTTP sign-in/sign-out client against `apps/server/src/access/gate.ts`.
 * No WebView is ever used.
 */
class AuthClient(
    baseClient: OkHttpClient,
    private val cookieJar: PersistentCookieJar,
) {
    private val noRedirectClient: OkHttpClient = baseClient.newBuilder()
        .followRedirects(false)
        .followSslRedirects(false)
        .build()

    suspend fun checkSignedIn(origin: String): AuthCheckResult = withContext(Dispatchers.IO) {
        val request = Request.Builder()
            .url(origin.trimEnd('/') + SIGNED_IN_PATH)
            .get()
            .build()
        runCatching {
            noRedirectClient.newCall(request).execute().use { response ->
                when (response.code) {
                    204, in 200..299 -> AuthCheckResult.Ready
                    401 -> AuthCheckResult.NeedsSignIn
                    else -> AuthCheckResult.Unreachable("Server returned HTTP ${response.code}")
                }
            }
        }.getOrElse { error ->
            AuthCheckResult.Unreachable(error.message ?: "Could not reach server")
        }
    }

    suspend fun signIn(
        origin: String,
        username: String,
        password: String,
    ): SignInResult = withContext(Dispatchers.IO) {
        val cleanOrigin = origin.trimEnd('/')
        val body = FormBody.Builder()
            .add("username", username.trim())
            .add("password", password)
            .build()
        val request = Request.Builder()
            .url(cleanOrigin + SIGN_IN_PATH)
            .header("Origin", cleanOrigin)
            .post(body)
            .build()
        runCatching {
            noRedirectClient.newCall(request).execute().use { response ->
                when (response.code) {
                    303, 302, 200, 204 -> SignInResult.Success
                    401 -> SignInResult.WrongPassword
                    429 -> SignInResult.TooManyTries
                    else -> SignInResult.Failed("Sign-in failed (HTTP ${response.code})")
                }
            }
        }.getOrElse { error ->
            SignInResult.Failed(error.message ?: "Could not reach server")
        }
    }

    suspend fun signOut(origin: String) = withContext(Dispatchers.IO) {
        val cleanOrigin = origin.trimEnd('/')
        val request = Request.Builder()
            .url(cleanOrigin + SIGN_OUT_PATH)
            .header("Origin", cleanOrigin)
            .post(FormBody.Builder().build())
            .build()
        runCatching {
            noRedirectClient.newCall(request).execute().close()
        }
        cookieJar.clear()
    }
}
