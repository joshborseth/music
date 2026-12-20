package app.music.android.network

import app.music.android.protocol.AccountRole
import app.music.android.protocol.AlbumDetails
import app.music.android.protocol.AlbumSummary
import app.music.android.protocol.ArtistDetails
import app.music.android.protocol.ArtistSummary
import app.music.android.protocol.CreatedInvite
import app.music.android.protocol.EffectOptionSerializer
import app.music.android.protocol.HomeFeed
import app.music.android.protocol.LibrarySong
import app.music.android.protocol.MoodDetails
import app.music.android.protocol.MoodGroup
import app.music.android.protocol.MyLibrary
import app.music.android.protocol.MyPlaylistDetails
import app.music.android.protocol.People
import app.music.android.protocol.PlaylistDetails
import app.music.android.protocol.PlaylistEdit
import app.music.android.protocol.PlaylistEditResult
import app.music.android.protocol.PlaylistSummary
import app.music.android.protocol.RPC_PATH
import app.music.android.protocol.RadioStation
import app.music.android.protocol.Song
import app.music.android.protocol.SongDetails
import app.music.android.protocol.TopResult
import app.music.android.protocol.Viewer
import java.util.concurrent.atomic.AtomicLong
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlinx.serialization.KSerializer
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.builtins.nullable
import kotlinx.serialization.builtins.serializer
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.buildJsonArray
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody

sealed class RpcException(message: String) : Exception(message) {
    class Unauthorized : RpcException("Sign in required")
    class NotFound(val id: String) : RpcException("Not found: $id")
    class Account(val reason: String, message: String) : RpcException(message)
    class Server(message: String) : RpcException(message)
    class Network(message: String, cause: Throwable? = null) : RpcException(message) {
        init {
            if (cause != null) initCause(cause)
        }
    }
}

/**
 * Native Effect RPC v4 NDJSON client speaking to `POST /rpc`.
 */
class MusicRpcClient(
    private val httpClient: OkHttpClient,
    private val serverConfig: ServerConfig,
    private val onUnauthorized: () -> Unit = {},
) {
    private val nextRequestId = AtomicLong(1L)

    private val json = Json {
        classDiscriminator = "_tag"
        ignoreUnknownKeys = true
        encodeDefaults = true
        explicitNulls = true
    }

    private suspend fun <Resp> call(
        tag: String,
        payload: JsonElement,
        responseSerializer: KSerializer<Resp>,
    ): Resp = withContext(Dispatchers.IO) {
        val origin = serverConfig.origin.value.trimEnd('/')
        val requestId = nextRequestId.getAndIncrement().toString()
        val envelope = buildJsonObject {
            put("_tag", JsonPrimitive("Request"))
            put("id", JsonPrimitive(requestId))
            put("tag", JsonPrimitive(tag))
            put("payload", payload)
            put("headers", buildJsonArray {})
        }
        val bodyText = json.encodeToString(JsonElement.serializer(), envelope) + "\n"
        val request = Request.Builder()
            .url(origin + RPC_PATH)
            .header("Origin", origin)
            .header("Accept", NDJSON_MEDIA_TYPE)
            .post(bodyText.toRequestBody(NDJSON_MEDIA_TYPE.toMediaType()))
            .build()

        val rawResponse = try {
            httpClient.newCall(request).execute().use { response ->
                if (response.code == 401) {
                    onUnauthorized()
                    throw RpcException.Unauthorized()
                }
                if (!response.isSuccessful) {
                    throw RpcException.Server("HTTP ${response.code}")
                }
                response.body.string()
            }
        } catch (e: RpcException) {
            throw e
        } catch (e: Exception) {
            throw RpcException.Network(e.message ?: "Network error", e)
        }

        val exitLine = rawResponse
            .lineSequence()
            .map { it.trim() }
            .firstOrNull { it.isNotEmpty() }
            ?: throw RpcException.Server("Empty RPC response for $tag")

        val exitObj = json.parseToJsonElement(exitLine).jsonObject
        val exit = exitObj["exit"]?.jsonObject
            ?: throw RpcException.Server("Missing exit in RPC response for $tag")

        when (exit["_tag"]?.jsonPrimitive?.content) {
            "Success" -> {
                val value = exit["value"] ?: JsonNull
                json.decodeFromJsonElement(responseSerializer, value)
            }
            "Failure" -> {
                val causes = exit["cause"]?.jsonArray.orEmpty()
                val first = causes.firstOrNull()?.jsonObject
                val errorObj = first?.get("error")?.jsonObject
                val errorTag = errorObj?.get("_tag")?.jsonPrimitive?.content
                when (errorTag) {
                    "MusicNotFoundError" -> throw RpcException.NotFound(
                        errorObj["id"]?.jsonPrimitive?.content.orEmpty(),
                    )
                    "AccountError" -> throw RpcException.Account(
                        reason = errorObj["reason"]?.jsonPrimitive?.content ?: "Failed",
                        message = errorObj["message"]?.jsonPrimitive?.content ?: "Account error",
                    )
                    else -> {
                        val msg = errorObj?.get("message")?.jsonPrimitive?.content
                            ?: first?.get("defect")?.toString()
                            ?: "Request failed ($tag)"
                        throw RpcException.Server(msg)
                    }
                }
            }
            else -> throw RpcException.Server("Unexpected RPC exit for $tag")
        }
    }

    private suspend fun callVoid(tag: String, payload: JsonElement) {
        call(tag, payload, JsonElement.serializer())
    }

    // CATALOG & SEARCH

    suspend fun searchSongs(query: String): List<Song> =
        call("searchSongs", queryPayload(query), ListSerializer(Song.serializer()))

    suspend fun searchArtists(query: String): List<ArtistSummary> =
        call("searchArtists", queryPayload(query), ListSerializer(ArtistSummary.serializer()))

    suspend fun searchAlbums(query: String): List<AlbumSummary> =
        call("searchAlbums", queryPayload(query), ListSerializer(AlbumSummary.serializer()))

    suspend fun searchPlaylists(query: String): List<PlaylistSummary> =
        call("searchPlaylists", queryPayload(query), ListSerializer(PlaylistSummary.serializer()))

    suspend fun searchTopResult(query: String): TopResult? =
        call("searchTopResult", queryPayload(query), EffectOptionSerializer(TopResult.serializer())).value

    suspend fun searchSuggestions(query: String): List<String> =
        call("searchSuggestions", queryPayload(query), ListSerializer(String.serializer()))

    suspend fun getMoodsAndGenres(): List<MoodGroup> =
        call("getMoodsAndGenres", JsonNull, ListSerializer(MoodGroup.serializer()))

    suspend fun getMood(params: String): MoodDetails =
        call("getMood", buildJsonObject { put("params", JsonPrimitive(params)) }, MoodDetails.serializer())

    suspend fun getSong(videoId: String): SongDetails =
        call("getSong", buildJsonObject { put("videoId", JsonPrimitive(videoId)) }, SongDetails.serializer())

    suspend fun getArtist(artistId: String): ArtistDetails =
        call("getArtist", buildJsonObject { put("artistId", JsonPrimitive(artistId)) }, ArtistDetails.serializer())

    suspend fun getAlbum(albumId: String): AlbumDetails =
        call("getAlbum", buildJsonObject { put("albumId", JsonPrimitive(albumId)) }, AlbumDetails.serializer())

    suspend fun getPlaylist(playlistId: String): PlaylistDetails =
        call("getPlaylist", buildJsonObject { put("playlistId", JsonPrimitive(playlistId)) }, PlaylistDetails.serializer())

    suspend fun getSongRadio(videoId: String): List<Song> =
        call("getSongRadio", buildJsonObject { put("videoId", JsonPrimitive(videoId)) }, ListSerializer(Song.serializer()))

    suspend fun getRadio(station: RadioStation): List<Song> =
        call(
            "getRadio",
            buildJsonObject {
                put("station", json.encodeToJsonElement(RadioStation.serializer(), station))
            },
            ListSerializer(Song.serializer()),
        )

    suspend fun getArtworkBackdrop(artworkUrl: String): String? =
        call(
            "getArtworkBackdrop",
            buildJsonObject { put("artworkUrl", JsonPrimitive(artworkUrl)) },
            String.serializer().nullable,
        )

    // HOME & LIBRARY

    suspend fun getHome(): HomeFeed =
        call("getHome", JsonNull, HomeFeed.serializer())

    suspend fun getNewReleases(): List<AlbumSummary> =
        call("getNewReleases", JsonNull, ListSerializer(AlbumSummary.serializer()))

    suspend fun getMyLibrary(): MyLibrary =
        call("getMyLibrary", JsonNull, MyLibrary.serializer())

    suspend fun getLibrarySongs(): List<LibrarySong> =
        call("getLibrarySongs", JsonNull, ListSerializer(LibrarySong.serializer()))

    suspend fun getMyPlaylist(playlistId: String): MyPlaylistDetails =
        call(
            "getMyPlaylist",
            buildJsonObject { put("playlistId", JsonPrimitive(playlistId)) },
            MyPlaylistDetails.serializer(),
        )

    suspend fun editPlaylists(edit: PlaylistEdit): PlaylistEditResult =
        call(
            "editPlaylists",
            buildJsonObject {
                put("edit", json.encodeToJsonElement(PlaylistEdit.serializer(), edit))
            },
            PlaylistEditResult.serializer(),
        )

    // ACCOUNTS

    suspend fun getViewer(): Viewer =
        call("getViewer", JsonNull, Viewer.serializer())

    suspend fun getPeople(): People =
        call("getPeople", JsonNull, People.serializer())

    suspend fun createInvite(name: String, role: AccountRole): CreatedInvite =
        call(
            "createInvite",
            buildJsonObject {
                put("name", JsonPrimitive(name))
                put("role", JsonPrimitive(role.name))
            },
            CreatedInvite.serializer(),
        )

    suspend fun revokeInvite(inviteId: String): People =
        call("revokeInvite", buildJsonObject { put("inviteId", JsonPrimitive(inviteId)) }, People.serializer())

    suspend fun setRole(userId: String, role: AccountRole): People =
        call(
            "setRole",
            buildJsonObject {
                put("userId", JsonPrimitive(userId))
                put("role", JsonPrimitive(role.name))
            },
            People.serializer(),
        )

    suspend fun resetPassword(userId: String, password: String) =
        callVoid(
            "resetPassword",
            buildJsonObject {
                put("userId", JsonPrimitive(userId))
                put("password", JsonPrimitive(password))
            },
        )

    suspend fun removePerson(userId: String): People =
        call("removePerson", buildJsonObject { put("userId", JsonPrimitive(userId)) }, People.serializer())

    suspend fun changePassword(currentPassword: String, newPassword: String) =
        callVoid(
            "changePassword",
            buildJsonObject {
                put("currentPassword", JsonPrimitive(currentPassword))
                put("newPassword", JsonPrimitive(newPassword))
            },
        )

    private fun queryPayload(query: String) = buildJsonObject {
        put("query", JsonPrimitive(query))
    }

    companion object {
        private const val NDJSON_MEDIA_TYPE = "application/ndjson"
    }
}
