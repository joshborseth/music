package app.music.android

import android.Manifest
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Build
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.BackHandler
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Home
import androidx.compose.material.icons.rounded.LibraryMusic
import androidx.compose.material.icons.rounded.Search
import androidx.compose.material3.Icon
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.NavigationBarItemDefaults
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.dp
import androidx.core.content.ContextCompat
import app.music.android.controller.AppContainer
import app.music.android.controller.AuthState
import app.music.android.protocol.LIKED_PLAYLIST_ID
import app.music.android.ui.components.CenteredLoading
import app.music.android.ui.navigation.ActiveSheet
import app.music.android.ui.navigation.Destination
import app.music.android.ui.navigation.RootTab
import app.music.android.ui.navigation.toDestination
import app.music.android.ui.player.ActionSheetHost
import app.music.android.ui.player.FullPlayerOverlay
import app.music.android.ui.player.MiniPlayerBar
import app.music.android.ui.screens.AccountScreen
import app.music.android.ui.screens.AlbumDetailScreen
import app.music.android.ui.screens.ArtistDetailScreen
import app.music.android.ui.screens.DownloadedDetailScreen
import app.music.android.ui.screens.HomeScreen
import app.music.android.ui.screens.LibraryScreen
import app.music.android.ui.screens.MoodDetailScreen
import app.music.android.ui.screens.MyPlaylistDetailScreen
import app.music.android.ui.screens.PlaylistDetailScreen
import app.music.android.ui.screens.SearchScreen
import app.music.android.ui.screens.SignInScreen
import app.music.android.ui.theme.JoshifyColors
import app.music.android.ui.theme.JoshifyTheme
import kotlinx.coroutines.flow.MutableStateFlow

sealed interface ShortcutCommand {
    data object OpenLiked : ShortcutCommand
    data object OpenSearch : ShortcutCommand
    data object OpenPlayer : ShortcutCommand
    data class OpenPlaylist(val playlistId: String) : ShortcutCommand
}

class MainActivity : ComponentActivity() {

    private val shortcutCommands = MutableStateFlow<ShortcutCommand?>(null)

    private val requestNotifications = registerForActivityResult(
        ActivityResultContracts.RequestPermission(),
    ) { /* Media notification displays automatically when granted */ }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge(
            statusBarStyle = SystemBarStyle.dark(android.graphics.Color.TRANSPARENT),
            navigationBarStyle = SystemBarStyle.dark(android.graphics.Color.TRANSPARENT),
        )
        handleIntent(intent)
        maybeAskNotificationPermission()

        val container = (application as JoshifyApplication).container
        container.bootstrap()

        setContent {
            JoshifyTheme {
                JoshifyAppRoot(
                    container = container,
                    shortcutCommands = shortcutCommands,
                )
            }
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        handleIntent(intent)
    }

    private fun handleIntent(intent: Intent?) {
        when (intent?.action) {
            ACTION_OPEN_LIKED -> shortcutCommands.value = ShortcutCommand.OpenLiked
            ACTION_OPEN_SEARCH, Intent.ACTION_SEARCH -> shortcutCommands.value = ShortcutCommand.OpenSearch
            ACTION_OPEN_PLAYER -> shortcutCommands.value = ShortcutCommand.OpenPlayer
            ACTION_OPEN_PLAYLIST -> {
                val id = intent.getStringExtra(EXTRA_PLAYLIST_ID)
                if (!id.isNullOrBlank()) {
                    shortcutCommands.value = ShortcutCommand.OpenPlaylist(id)
                }
            }
        }
    }

    private fun maybeAskNotificationPermission() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            val granted = ContextCompat.checkSelfPermission(
                this,
                Manifest.permission.POST_NOTIFICATIONS,
            ) == PackageManager.PERMISSION_GRANTED
            if (!granted) {
                requestNotifications.launch(Manifest.permission.POST_NOTIFICATIONS)
            }
        }
    }

    companion object {
        const val ACTION_OPEN_LIKED = "app.music.android.action.OPEN_LIKED"
        const val ACTION_OPEN_SEARCH = "app.music.android.action.OPEN_SEARCH"
        const val ACTION_OPEN_PLAYER = "app.music.android.action.OPEN_PLAYER"
        const val ACTION_OPEN_PLAYLIST = "app.music.android.action.OPEN_PLAYLIST"
        const val EXTRA_PLAYLIST_ID = "playlist_id"
    }
}

@Composable
private fun JoshifyAppRoot(
    container: AppContainer,
    shortcutCommands: MutableStateFlow<ShortcutCommand?>,
) {
    val authState by container.authState.collectAsState()

    when (val auth = authState) {
        is AuthState.Checking -> {
            Box(
                modifier = Modifier
                    .fillMaxSize()
                    .background(JoshifyColors.Background),
            ) {
                CenteredLoading()
            }
        }
        is AuthState.NeedsSignIn -> {
            SignInScreen(container = container, initialMessage = auth.message)
        }
        is AuthState.Ready, is AuthState.OfflineReady -> {
            AuthenticatedShell(
                container = container,
                shortcutCommands = shortcutCommands,
                startOnLibrary = auth is AuthState.OfflineReady,
            )
        }
    }
}

@Composable
private fun AuthenticatedShell(
    container: AppContainer,
    shortcutCommands: MutableStateFlow<ShortcutCommand?>,
    startOnLibrary: Boolean,
) {
    val playback by container.playbackController.model.collectAsState()
    val pendingShortcut by shortcutCommands.collectAsState()

    var currentTab by remember { mutableStateOf(if (startOnLibrary) RootTab.Library else RootTab.Home) }
    val backStack = remember { mutableStateListOf<Destination>() }
    var showFullPlayer by remember { mutableStateOf(false) }
    var activeSheet by remember { mutableStateOf<ActiveSheet?>(null) }

    fun push(dest: Destination) {
        backStack.add(dest)
    }

    fun pop() {
        if (backStack.isNotEmpty()) backStack.removeAt(backStack.lastIndex)
    }

    LaunchedEffect(pendingShortcut) {
        when (val cmd = pendingShortcut) {
            is ShortcutCommand.OpenLiked -> {
                currentTab = RootTab.Library
                backStack.clear()
                backStack.add(Destination.MyPlaylist(LIKED_PLAYLIST_ID))
                showFullPlayer = false
                shortcutCommands.value = null
            }
            is ShortcutCommand.OpenSearch -> {
                currentTab = RootTab.Search
                backStack.clear()
                showFullPlayer = false
                shortcutCommands.value = null
            }
            is ShortcutCommand.OpenPlayer -> {
                if (playback.currentEntry != null) showFullPlayer = true
                shortcutCommands.value = null
            }
            is ShortcutCommand.OpenPlaylist -> {
                currentTab = RootTab.Library
                backStack.clear()
                backStack.add(Destination.MyPlaylist(cmd.playlistId))
                showFullPlayer = false
                shortcutCommands.value = null
            }
            null -> Unit
        }
    }

    BackHandler(enabled = showFullPlayer || backStack.isNotEmpty()) {
        if (showFullPlayer) {
            showFullPlayer = false
        } else {
            pop()
        }
    }

    Box(
        modifier = Modifier
            .fillMaxSize()
            .background(JoshifyColors.Background),
    ) {
        Scaffold(
            containerColor = JoshifyColors.Background,
            bottomBar = {
                Column(modifier = Modifier.background(JoshifyColors.Background)) {
                    if (playback.currentEntry != null) {
                        MiniPlayerBar(
                            container = container,
                            model = playback,
                            onOpenFullPlayer = { showFullPlayer = true },
                        )
                    }
                    NavigationBar(
                        containerColor = JoshifyColors.Surface,
                        tonalElevation = 0.dp,
                    ) {
                        val tabs = listOf(
                            Triple(RootTab.Home, Icons.Rounded.Home, "Home"),
                            Triple(RootTab.Search, Icons.Rounded.Search, "Search"),
                            Triple(RootTab.Library, Icons.Rounded.LibraryMusic, "Library"),
                        )
                        tabs.forEach { (tab, icon, label) ->
                            val selected = currentTab == tab && backStack.isEmpty()
                            NavigationBarItem(
                                selected = selected,
                                onClick = {
                                    currentTab = tab
                                    backStack.clear()
                                },
                                icon = { Icon(icon, contentDescription = label) },
                                label = { Text(label) },
                                colors = NavigationBarItemDefaults.colors(
                                    selectedIconColor = JoshifyColors.Primary,
                                    selectedTextColor = JoshifyColors.Primary,
                                    unselectedIconColor = JoshifyColors.TextSecondary,
                                    unselectedTextColor = JoshifyColors.TextSecondary,
                                    indicatorColor = JoshifyColors.Primary.copy(alpha = 0.14f),
                                ),
                            )
                        }
                    }
                }
            },
        ) { innerPadding ->
            val topDestination = backStack.lastOrNull()
            val contentBottom = PaddingValues(bottom = innerPadding.calculateBottomPadding())

            if (topDestination != null) {
                when (topDestination) {
                    is Destination.Album -> AlbumDetailScreen(
                        albumId = topDestination.albumId,
                        container = container,
                        bottomPadding = contentBottom,
                        onBack = ::pop,
                        onNavigate = ::push,
                        onSongMore = { activeSheet = ActiveSheet.SongActions(it) },
                    )
                    is Destination.Playlist -> PlaylistDetailScreen(
                        playlistId = topDestination.playlistId,
                        container = container,
                        bottomPadding = contentBottom,
                        onBack = ::pop,
                        onSongMore = { activeSheet = ActiveSheet.SongActions(it) },
                    )
                    is Destination.MyPlaylist -> MyPlaylistDetailScreen(
                        playlistId = topDestination.playlistId,
                        container = container,
                        bottomPadding = contentBottom,
                        onBack = ::pop,
                        onSongMore = { activeSheet = ActiveSheet.SongActions(it) },
                    )
                    is Destination.Artist -> ArtistDetailScreen(
                        artistId = topDestination.artistId,
                        container = container,
                        bottomPadding = contentBottom,
                        onBack = ::pop,
                        onNavigate = ::push,
                        onSongMore = { activeSheet = ActiveSheet.SongActions(it) },
                    )
                    is Destination.Mood -> MoodDetailScreen(
                        params = topDestination.params,
                        fallbackTitle = topDestination.title,
                        colorHex = topDestination.colorHex,
                        container = container,
                        bottomPadding = contentBottom,
                        onBack = ::pop,
                        onNavigate = ::push,
                        onSongMore = { activeSheet = ActiveSheet.SongActions(it) },
                    )
                    is Destination.Downloaded -> DownloadedDetailScreen(
                        key = topDestination.key,
                        container = container,
                        bottomPadding = contentBottom,
                        onBack = ::pop,
                        onSongMore = { activeSheet = ActiveSheet.SongActions(it) },
                    )
                    is Destination.Account -> AccountScreen(
                        container = container,
                        bottomPadding = contentBottom,
                        onBack = ::pop,
                    )
                }
            } else {
                when (currentTab) {
                    RootTab.Home -> HomeScreen(
                        container = container,
                        bottomPadding = contentBottom,
                        onNavigate = ::push,
                        onSongMore = { activeSheet = ActiveSheet.SongActions(it) },
                    )
                    RootTab.Search -> SearchScreen(
                        container = container,
                        bottomPadding = contentBottom,
                        onNavigate = ::push,
                        onSongMore = { activeSheet = ActiveSheet.SongActions(it) },
                    )
                    RootTab.Library -> LibraryScreen(
                        container = container,
                        bottomPadding = contentBottom,
                        onNavigate = ::push,
                        onNewPlaylist = { activeSheet = ActiveSheet.NewPlaylist() },
                        onSongMore = { activeSheet = ActiveSheet.SongActions(it) },
                    )
                }
            }
        }

        // Full Player overlay
        FullPlayerOverlay(
            visible = showFullPlayer,
            container = container,
            model = playback,
            onDismiss = { showFullPlayer = false },
            onOpenDevices = { activeSheet = ActiveSheet.Devices },
            onOpenSleepTimer = { activeSheet = ActiveSheet.SleepTimer },
            onOpenSongActions = { activeSheet = ActiveSheet.SongActions(it) },
            onOpenPlayingFrom = { from -> from.toDestination()?.let(::push) },
        )

        // Notice toast pill
        playback.notice?.let { msg ->
            Surface(
                color = JoshifyColors.SurfaceHighlight,
                shape = RoundedCornerShape(24.dp),
                shadowElevation = 6.dp,
                modifier = Modifier
                    .align(Alignment.BottomCenter)
                    .padding(bottom = 156.dp, start = 20.dp, end = 20.dp)
                    .clickable { container.playbackController.dismissNotice() },
            ) {
                Text(
                    text = msg,
                    color = Color.White,
                    modifier = Modifier.padding(horizontal = 18.dp, vertical = 10.dp),
                )
            }
        }

        // Action bottom sheets
        ActionSheetHost(
            sheet = activeSheet,
            container = container,
            playback = playback,
            onDismiss = { activeSheet = null },
            onOpenSheet = { activeSheet = it },
            onNavigate = ::push,
        )
    }
}
