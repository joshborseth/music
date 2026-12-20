package app.music.android.network

import android.util.Log
import app.music.android.protocol.ClientMessage
import app.music.android.protocol.ServerMessage
import app.music.android.protocol.SessionProtocol
import java.util.concurrent.atomic.AtomicInteger
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.Response
import okhttp3.WebSocket
import okhttp3.WebSocketListener

sealed interface SocketEvent {
    data class Opened(val generation: Int) : SocketEvent
    data class Message(val generation: Int, val message: ServerMessage) : SocketEvent
    data class Closed(val generation: Int) : SocketEvent
    data class Unauthorized(val generation: Int) : SocketEvent
}

/**
 * Manages the active `/session` WebSocket connection, counting sent messages
 * from 1 per connection so `PlaybackReducer` can match server `ack`s.
 */
class SessionSocketClient(
    private val httpClient: OkHttpClient,
    private val serverConfig: ServerConfig,
    private val onEvent: (SocketEvent) -> Unit,
) {
    private val lock = Any()
    private var activeSocket: WebSocket? = null
    private var activeGeneration: Int = -1
    private val sentCount = AtomicInteger(0)

    fun connect(generation: Int) {
        val origin = serverConfig.origin.value.trimEnd('/')
        val wsUrl = serverConfig.sessionWebSocketUrl(origin)
        val request = Request.Builder()
            .url(wsUrl)
            .header("Origin", origin)
            .build()

        synchronized(lock) {
            activeSocket?.close(1000, "reconnecting")
            activeSocket = null
            activeGeneration = generation
            sentCount.set(0)
        }

        val socket = httpClient.newWebSocket(
            request,
            object : WebSocketListener() {
                override fun onOpen(webSocket: WebSocket, response: Response) {
                    if (!isCurrent(webSocket, generation)) {
                        webSocket.close(1000, "stale")
                        return
                    }
                    onEvent(SocketEvent.Opened(generation))
                }

                override fun onMessage(webSocket: WebSocket, text: String) {
                    if (!isCurrent(webSocket, generation)) return
                    runCatching { SessionProtocol.decodeServerMessage(text) }
                        .onSuccess { onEvent(SocketEvent.Message(generation, it)) }
                        .onFailure { Log.w(TAG, "Ignoring undecodable session message", it) }
                }

                override fun onClosing(webSocket: WebSocket, code: Int, reason: String) {
                    webSocket.close(1000, null)
                }

                override fun onClosed(webSocket: WebSocket, code: Int, reason: String) {
                    if (clearIfCurrent(webSocket, generation)) {
                        onEvent(SocketEvent.Closed(generation))
                    }
                }

                override fun onFailure(webSocket: WebSocket, t: Throwable, response: Response?) {
                    val isUnauth = response?.code == 401
                    if (clearIfCurrent(webSocket, generation)) {
                        if (isUnauth) {
                            onEvent(SocketEvent.Unauthorized(generation))
                        } else {
                            onEvent(SocketEvent.Closed(generation))
                        }
                    }
                }
            },
        )

        synchronized(lock) {
            if (activeGeneration == generation) {
                activeSocket = socket
            } else {
                socket.close(1000, "superseded")
            }
        }
    }

    fun disconnect() {
        synchronized(lock) {
            activeSocket?.close(1000, "disconnect")
            activeSocket = null
            activeGeneration = -1
            sentCount.set(0)
        }
    }

    /** Send a single message, returning its 1-based connection sequence number if queued. */
    fun send(message: ClientMessage): Int? = synchronized(lock) {
        val socket = activeSocket ?: return null
        val encoded = SessionProtocol.encodeClientMessage(message)
        if (socket.send(encoded)) {
            sentCount.incrementAndGet()
        } else {
            null
        }
    }

    /** Send multiple messages atomically in order (used for offline handover). */
    fun sendBatch(messages: List<ClientMessage>): Int? = synchronized(lock) {
        val socket = activeSocket ?: return null
        var lastSeq: Int? = null
        for (msg in messages) {
            val encoded = SessionProtocol.encodeClientMessage(msg)
            if (socket.send(encoded)) {
                lastSeq = sentCount.incrementAndGet()
            } else {
                return null
            }
        }
        lastSeq
    }

    private fun isCurrent(socket: WebSocket, generation: Int): Boolean = synchronized(lock) {
        activeSocket === socket && activeGeneration == generation
    }

    private fun clearIfCurrent(socket: WebSocket, generation: Int): Boolean = synchronized(lock) {
        if (activeSocket === socket && activeGeneration == generation) {
            activeSocket = null
            true
        } else {
            false
        }
    }

    companion object {
        private const val TAG = "SessionSocket"
    }
}
