package app.music.android.controller

import android.content.Context
import android.content.Intent
import androidx.core.content.pm.ShortcutInfoCompat
import androidx.core.content.pm.ShortcutManagerCompat
import androidx.core.graphics.drawable.IconCompat
import app.music.android.MainActivity
import app.music.android.R
import app.music.android.protocol.MyLibrary

/**
 * Publishes dynamic Android app shortcuts for user playlists so JoshOS search
 * and long-press app menus surface them natively.
 */
class ShortcutUpdater(private val context: Context) {

    fun updateFromLibrary(library: MyLibrary) {
        runCatching {
            val shortcuts = library.playlists
                .filterNot { it.isLiked }
                .take(3)
                .mapIndexed { index, playlist ->
                    val intent = Intent(context, MainActivity::class.java).apply {
                        action = MainActivity.ACTION_OPEN_PLAYLIST
                        putExtra(MainActivity.EXTRA_PLAYLIST_ID, playlist.id)
                    }
                    ShortcutInfoCompat.Builder(context, "playlist_${playlist.id}")
                        .setShortLabel(playlist.title.take(24).ifBlank { "Playlist" })
                        .setLongLabel(playlist.title.take(48).ifBlank { "Playlist" })
                        .setIcon(IconCompat.createWithResource(context, R.drawable.ic_launcher_monochrome))
                        .setRank(index)
                        .setIntent(intent)
                        .build()
                }
            ShortcutManagerCompat.setDynamicShortcuts(context, shortcuts)
        }
    }
}
