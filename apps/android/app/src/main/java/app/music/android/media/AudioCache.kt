package app.music.android.media

import android.content.Context
import android.net.Uri
import android.util.Log
import androidx.annotation.OptIn
import androidx.media3.common.util.UnstableApi
import androidx.media3.database.StandaloneDatabaseProvider
import androidx.media3.datasource.DataSource
import androidx.media3.datasource.DefaultDataSource
import androidx.media3.datasource.cache.CacheDataSource
import androidx.media3.datasource.cache.LeastRecentlyUsedCacheEvictor
import androidx.media3.datasource.cache.SimpleCache
import androidx.media3.datasource.okhttp.OkHttpDataSource
import androidx.media3.exoplayer.source.DefaultMediaSourceFactory
import java.io.File
import java.io.FileOutputStream
import java.security.MessageDigest
import java.util.concurrent.ConcurrentHashMap
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import okhttp3.OkHttpClient
import okhttp3.Request

/**
 * Manages two tiers of local audio storage:
 * 1. Permanent user downloads (`filesDir/downloads/<hash>.audio`) that never evict.
 * 2. Media3 [SimpleCache] (`cacheDir/media3_audio`, 512 MB LRU) for automatic caching
 *    and queue prefetching.
 */
@OptIn(UnstableApi::class)
class AudioCache(
    private val context: Context,
    private val httpClient: OkHttpClient,
) {
    private val downloadsDir = File(context.filesDir, "downloads").apply { mkdirs() }
    private val cacheDir = File(context.cacheDir, "media3_audio").apply { mkdirs() }
    private val inFlightPrefetches = ConcurrentHashMap.newKeySet<String>()

    val simpleCache: SimpleCache by lazy {
        SimpleCache(
            cacheDir,
            LeastRecentlyUsedCacheEvictor(CACHE_MAX_BYTES),
            StandaloneDatabaseProvider(context),
        )
    }

    private val upstreamFactory: DataSource.Factory by lazy {
        val okHttpFactory = OkHttpDataSource.Factory(httpClient)
        DefaultDataSource.Factory(context, okHttpFactory)
    }

    val cacheDataSourceFactory: CacheDataSource.Factory by lazy {
        CacheDataSource.Factory()
            .setCache(simpleCache)
            .setUpstreamDataSourceFactory(upstreamFactory)
            .setFlags(CacheDataSource.FLAG_IGNORE_CACHE_ON_ERROR)
    }

    fun createMediaSourceFactory(): DefaultMediaSourceFactory =
        DefaultMediaSourceFactory(context).setDataSourceFactory(cacheDataSourceFactory)

    fun downloadedFile(videoId: String): File =
        File(downloadsDir, "${safeKey(videoId)}.audio")

    fun isDownloaded(videoId: String): Boolean {
        val file = downloadedFile(videoId)
        return file.isFile && file.length() > 0L
    }

    /** Returns a local `file://` URI if downloaded, otherwise the remote `/audio/:videoId` URL. */
    fun playbackUri(videoId: String, remoteUrl: String): Uri {
        val local = downloadedFile(videoId)
        return if (local.isFile && local.length() > 0L) {
            Uri.fromFile(local)
        } else {
            Uri.parse(remoteUrl)
        }
    }

    /** Download a song permanently to [downloadsDir] with atomic rename. */
    suspend fun downloadPermanent(
        videoId: String,
        remoteUrl: String,
        origin: String,
    ): Boolean = withContext(Dispatchers.IO) {
        val dest = downloadedFile(videoId)
        if (dest.isFile && dest.length() > 0L) return@withContext true
        val part = File(downloadsDir, "${safeKey(videoId)}.part")
        try {
            val request = Request.Builder()
                .url(remoteUrl)
                .header("Origin", origin)
                .get()
                .build()
            httpClient.newCall(request).execute().use { response ->
                if (!response.isSuccessful) return@withContext false
                response.body.byteStream().use { input ->
                    FileOutputStream(part).use { output ->
                        input.copyTo(output, bufferSize = 32 * 1024)
                    }
                }
            }
            if (part.length() <= 0L) {
                part.delete()
                return@withContext false
            }
            if (dest.exists()) dest.delete()
            part.renameTo(dest)
        } catch (e: Exception) {
            Log.w(TAG, "Failed to download $videoId", e)
            part.delete()
            false
        }
    }

    fun deletePermanent(videoId: String) {
        downloadedFile(videoId).delete()
    }

    /** Warm a track into the Media3 cache in the background (best effort). */
    suspend fun prefetch(videoId: String, remoteUrl: String, origin: String) = withContext(Dispatchers.IO) {
        if (isDownloaded(videoId)) return@withContext
        if (!inFlightPrefetches.add(videoId)) return@withContext
        try {
            val dataSource = cacheDataSourceFactory.createDataSource()
            val spec = androidx.media3.datasource.DataSpec.Builder()
                .setUri(remoteUrl)
                .setKey(remoteUrl)
                .setHttpRequestHeaders(mapOf("Origin" to origin))
                .build()
            try {
                dataSource.open(spec)
                val buffer = ByteArray(32 * 1024)
                var total = 0L
                while (total < PREFETCH_MAX_BYTES) {
                    val read = dataSource.read(buffer, 0, buffer.size)
                    if (read <= 0) break
                    total += read
                }
            } finally {
                runCatching { dataSource.close() }
            }
        } catch (e: Exception) {
            Log.d(TAG, "Prefetch skipped for $videoId: ${e.message}")
        } finally {
            inFlightPrefetches.remove(videoId)
        }
    }

    fun downloadedStorageBytes(): Long =
        downloadsDir.listFiles()?.sumOf { if (it.isFile) it.length() else 0L } ?: 0L

    fun cacheStorageBytes(): Long = runCatching { simpleCache.cacheSpace }.getOrDefault(0L)

    private fun safeKey(videoId: String): String {
        val digest = MessageDigest.getInstance("SHA-256").digest(videoId.toByteArray())
        return digest.take(16).joinToString("") { "%02x".format(it) }
    }

    companion object {
        private const val TAG = "AudioCache"
        private const val CACHE_MAX_BYTES = 512L * 1024L * 1024L
        private const val PREFETCH_MAX_BYTES = 16L * 1024L * 1024L
    }
}
