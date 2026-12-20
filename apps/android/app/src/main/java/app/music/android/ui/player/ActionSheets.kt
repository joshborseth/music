@file:OptIn(ExperimentalMaterial3Api::class)

package app.music.android.ui.player

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.PlaylistAdd
import androidx.compose.material.icons.automirrored.rounded.QueueMusic
import androidx.compose.material.icons.rounded.Add
import androidx.compose.material.icons.rounded.Album
import androidx.compose.material.icons.rounded.Bedtime
import androidx.compose.material.icons.rounded.Check
import androidx.compose.material.icons.rounded.Favorite
import androidx.compose.material.icons.rounded.FavoriteBorder
import androidx.compose.material.icons.rounded.Person
import androidx.compose.material.icons.rounded.PowerSettingsNew
import androidx.compose.material.icons.rounded.QueuePlayNext
import androidx.compose.material.icons.rounded.Radio
import androidx.compose.material.icons.rounded.Smartphone
import androidx.compose.material.icons.rounded.Tv
import androidx.compose.material.icons.automirrored.rounded.VolumeUp
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Slider
import androidx.compose.material3.SliderDefaults
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import app.music.android.controller.AppContainer
import app.music.android.playback.DeviceStatus
import app.music.android.playback.PlaybackModel
import app.music.android.playback.SLEEP_TIMER_MINUTES
import app.music.android.playback.deviceStatus
import app.music.android.playback.deviceStatusText
import app.music.android.protocol.DeviceKind
import app.music.android.protocol.MAX_PLAYLIST_TITLE_LENGTH
import app.music.android.protocol.Placement
import app.music.android.protocol.SleepTimerChoice
import app.music.android.protocol.Song
import app.music.android.protocol.bestUrl
import app.music.android.ui.components.CoverArt
import app.music.android.ui.navigation.ActiveSheet
import app.music.android.ui.navigation.Destination
import app.music.android.ui.theme.JoshifyColors

@Composable
fun ActionSheetHost(
    sheet: ActiveSheet?,
    container: AppContainer,
    playback: PlaybackModel,
    onDismiss: () -> Unit,
    onOpenSheet: (ActiveSheet) -> Unit,
    onNavigate: (Destination) -> Unit,
) {
    if (sheet == null) return
    val sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)

    ModalBottomSheet(
        onDismissRequest = onDismiss,
        sheetState = sheetState,
        containerColor = JoshifyColors.Surface,
        contentColor = JoshifyColors.TextPrimary,
    ) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .navigationBarsPadding()
                .padding(bottom = 16.dp),
        ) {
            when (sheet) {
                is ActiveSheet.SongActions -> SongActionsContent(
                    song = sheet.song,
                    container = container,
                    playback = playback,
                    onDismiss = onDismiss,
                    onAddToPlaylist = { onOpenSheet(ActiveSheet.AddToPlaylist(listOf(sheet.song), sheet.song.title)) },
                    onNavigate = { dest ->
                        onDismiss()
                        onNavigate(dest)
                    },
                )
                is ActiveSheet.Devices -> DevicesSheetContent(
                    container = container,
                    playback = playback,
                    onDismiss = onDismiss,
                )
                is ActiveSheet.SleepTimer -> SleepTimerContent(
                    container = container,
                    playback = playback,
                    onDismiss = onDismiss,
                )
                is ActiveSheet.AddToPlaylist -> AddToPlaylistContent(
                    songs = sheet.songs,
                    container = container,
                    onDismiss = onDismiss,
                    onNewPlaylist = { onOpenSheet(ActiveSheet.NewPlaylist(sheet.songs)) },
                )
                is ActiveSheet.NewPlaylist -> NewPlaylistContent(
                    initialSongs = sheet.initialSongs,
                    container = container,
                    onDismiss = onDismiss,
                )
            }
        }
    }
}

@Composable
private fun SongActionsContent(
    song: Song,
    container: AppContainer,
    playback: PlaybackModel,
    onDismiss: () -> Unit,
    onAddToPlaylist: () -> Unit,
    onNavigate: (Destination) -> Unit,
) {
    val libraryState by container.libraryState.collectAsState()
    val isLiked = song.videoId in libraryState.library.likedVideoIds
    val soundCheck = playback.session?.state?.soundCheck ?: true

    Row(
        modifier = Modifier
            .fillMaxWidth()
            .padding(horizontal = 20.dp, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        CoverArt(
            url = song.artwork.bestUrl(180),
            imageLoader = container.imageLoader,
            modifier = Modifier.size(50.dp),
            shape = RoundedCornerShape(8.dp),
        )
        Spacer(Modifier.width(12.dp))
        Column(modifier = Modifier.weight(1f)) {
            Text(song.title, style = MaterialTheme.typography.titleMedium, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(song.artistText, style = MaterialTheme.typography.bodyMedium, color = JoshifyColors.TextSecondary, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
    }
    HorizontalDivider(color = JoshifyColors.Border, modifier = Modifier.padding(vertical = 8.dp))

    SheetRow(
        icon = if (isLiked) Icons.Rounded.Favorite else Icons.Rounded.FavoriteBorder,
        tint = if (isLiked) JoshifyColors.Heart else JoshifyColors.TextPrimary,
        label = if (isLiked) "Remove from Liked Songs" else "Add to Liked Songs",
    ) {
        container.toggleLike(song)
        onDismiss()
    }
    SheetRow(icon = Icons.Rounded.QueuePlayNext, label = "Play Next") {
        container.playbackController.enqueueSongs(listOf(song), Placement.Next)
        onDismiss()
    }
    SheetRow(icon = Icons.AutoMirrored.Rounded.QueueMusic, label = "Add to Queue") {
        container.playbackController.enqueueSongs(listOf(song), Placement.Last)
        onDismiss()
    }
    SheetRow(icon = Icons.Rounded.Radio, label = "Start Radio") {
        container.playbackController.startRadio(song)
        onDismiss()
    }
    SheetRow(icon = Icons.AutoMirrored.Rounded.PlaylistAdd, label = "Add to a Playlist") {
        onAddToPlaylist()
    }
    song.maybeAlbum.value?.takeIf { it.id.isNotBlank() }?.let { album ->
        SheetRow(icon = Icons.Rounded.Album, label = "Go to Album") {
            onNavigate(Destination.Album(album.id))
        }
    }
    song.artists.firstOrNull { it.maybeId.value != null }?.maybeId?.value?.let { artistId ->
        SheetRow(icon = Icons.Rounded.Person, label = "Go to Artist") {
            onNavigate(Destination.Artist(artistId))
        }
    }

    HorizontalDivider(color = JoshifyColors.Border, modifier = Modifier.padding(vertical = 6.dp))
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .padding(horizontal = 20.dp, vertical = 6.dp),
        horizontalArrangement = Arrangement.SpaceBetween,
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column {
            Text("Sound Check", style = MaterialTheme.typography.bodyLarge)
            Text("Level volume across songs", style = MaterialTheme.typography.labelMedium, color = JoshifyColors.TextSecondary)
        }
        Switch(
            checked = soundCheck,
            onCheckedChange = { container.playbackController.setSoundCheck(it) },
            colors = SwitchDefaults.colors(checkedTrackColor = JoshifyColors.Primary),
        )
    }
}

@Composable
private fun DevicesSheetContent(
    container: AppContainer,
    playback: PlaybackModel,
    onDismiss: () -> Unit,
) {
    val state = playback.session?.state
    val devices = state?.devices.orEmpty()
    val myId = playback.myDeviceId

    Text(
        text = "Play On",
        style = MaterialTheme.typography.headlineSmall,
        modifier = Modifier.padding(horizontal = 20.dp, vertical = 8.dp),
    )

    if (devices.isEmpty()) {
        Text(
            text = "Connecting to session…",
            color = JoshifyColors.TextSecondary,
            modifier = Modifier.padding(horizontal = 20.dp, vertical = 16.dp),
        )
        return
    }

    devices.forEach { device ->
        val status = state!!.deviceStatus(device)
        val isActive = state.activeDeviceId == device.id
        val isThisPhone = device.id == myId

        Column(
            modifier = Modifier
                .fillMaxWidth()
                .clickable {
                    container.playbackController.transferToDevice(device.id)
                    onDismiss()
                }
                .padding(horizontal = 20.dp, vertical = 12.dp),
        ) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Icon(
                    imageVector = if (device.kind == DeviceKind.Tv) Icons.Rounded.Tv else Icons.Rounded.Smartphone,
                    contentDescription = null,
                    tint = if (isActive) JoshifyColors.Primary else JoshifyColors.TextPrimary,
                    modifier = Modifier.size(26.dp),
                )
                Spacer(Modifier.width(14.dp))
                Column(modifier = Modifier.weight(1f)) {
                    Text(
                        text = if (isThisPhone) "${device.name} (This phone)" else device.name,
                        style = MaterialTheme.typography.titleMedium,
                        color = if (isActive) JoshifyColors.Primary else JoshifyColors.TextPrimary,
                    )
                    Text(
                        text = deviceStatusText(device, status),
                        style = MaterialTheme.typography.bodyMedium,
                        color = JoshifyColors.TextSecondary,
                    )
                }
                if (device.kind == DeviceKind.Tv && (status == DeviceStatus.Off || status == DeviceStatus.Closed)) {
                    TextButton(onClick = { container.playbackController.wakeDevice(device.id) }) {
                        Icon(Icons.Rounded.PowerSettingsNew, contentDescription = null, tint = JoshifyColors.Primary, modifier = Modifier.size(18.dp))
                        Spacer(Modifier.width(4.dp))
                        Text("Wake", color = JoshifyColors.Primary)
                    }
                } else if (isActive) {
                    Icon(Icons.Rounded.Check, contentDescription = "Active", tint = JoshifyColors.Primary)
                }
            }

            // Remote volume slider for TV
            if (device.volume != null && !isThisPhone) {
                var sliderVol by remember(device.volume) { mutableFloatStateOf(device.volume.toFloat()) }
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(top = 8.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Icon(
                        Icons.AutoMirrored.Rounded.VolumeUp,
                        contentDescription = "Volume",
                        tint = JoshifyColors.TextSecondary,
                        modifier = Modifier.size(20.dp),
                    )
                    Spacer(Modifier.width(10.dp))
                    Slider(
                        value = sliderVol,
                        onValueChange = { sliderVol = it },
                        onValueChangeFinished = {
                            container.playbackController.setDeviceVolume(device.id, sliderVol.toDouble())
                        },
                        colors = SliderDefaults.colors(
                            thumbColor = JoshifyColors.Primary,
                            activeTrackColor = JoshifyColors.Primary,
                        ),
                        modifier = Modifier.weight(1f),
                    )
                }
            }
        }
    }
}

@Composable
private fun SleepTimerContent(
    container: AppContainer,
    playback: PlaybackModel,
    onDismiss: () -> Unit,
) {
    val active = playback.session?.state?.sleepTimer != null
    Text(
        text = "Sleep Timer",
        style = MaterialTheme.typography.headlineSmall,
        modifier = Modifier.padding(horizontal = 20.dp, vertical = 8.dp),
    )

    SLEEP_TIMER_MINUTES.forEach { mins ->
        val label = if (mins == 60) "1 hour" else "$mins minutes"
        SheetRow(icon = Icons.Rounded.Bedtime, label = label) {
            container.playbackController.setSleepTimer(SleepTimerChoice.Minutes(mins))
            onDismiss()
        }
    }
    SheetRow(icon = Icons.Rounded.Bedtime, label = "End of song") {
        container.playbackController.setSleepTimer(SleepTimerChoice.EndOfSong)
        onDismiss()
    }
    if (active) {
        HorizontalDivider(color = JoshifyColors.Border, modifier = Modifier.padding(vertical = 6.dp))
        SheetRow(icon = Icons.Rounded.Bedtime, tint = JoshifyColors.Destructive, label = "Turn off timer") {
            container.playbackController.setSleepTimer(null)
            onDismiss()
        }
    }
}

@Composable
private fun AddToPlaylistContent(
    songs: List<Song>,
    container: AppContainer,
    onDismiss: () -> Unit,
    onNewPlaylist: () -> Unit,
) {
    val libraryState by container.libraryState.collectAsState()
    val editable = libraryState.library.playlists.filterNot { it.isLiked }

    Text(
        text = "Add to a Playlist",
        style = MaterialTheme.typography.headlineSmall,
        modifier = Modifier.padding(horizontal = 20.dp, vertical = 8.dp),
    )
    SheetRow(icon = Icons.Rounded.Add, tint = JoshifyColors.Primary, label = "New Playlist…") {
        onNewPlaylist()
    }
    HorizontalDivider(color = JoshifyColors.Border, modifier = Modifier.padding(vertical = 4.dp))
    editable.forEach { playlist ->
        SheetRow(icon = Icons.AutoMirrored.Rounded.PlaylistAdd, label = playlist.title) {
            container.addSongsToPlaylist(playlist.id, playlist.title, songs)
            onDismiss()
        }
    }
}

@Composable
private fun NewPlaylistContent(
    initialSongs: List<Song>,
    container: AppContainer,
    onDismiss: () -> Unit,
) {
    var name by remember { mutableStateOf("") }
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .padding(horizontal = 20.dp, vertical = 8.dp),
        verticalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        Text("New Playlist", style = MaterialTheme.typography.headlineSmall)
        OutlinedTextField(
            value = name,
            onValueChange = { if (it.length <= MAX_PLAYLIST_TITLE_LENGTH) name = it },
            placeholder = { Text("Playlist name") },
            singleLine = true,
            shape = RoundedCornerShape(12.dp),
            modifier = Modifier.fillMaxWidth(),
        )
        Row(horizontalArrangement = Arrangement.spacedBy(10.dp), modifier = Modifier.fillMaxWidth()) {
            OutlinedButton(
                onClick = onDismiss,
                shape = RoundedCornerShape(12.dp),
                modifier = Modifier.weight(1f),
            ) {
                Text("Cancel")
            }
            Button(
                onClick = {
                    if (name.isNotBlank()) {
                        container.createPlaylist(name, initialSongs)
                        onDismiss()
                    }
                },
                enabled = name.isNotBlank(),
                colors = ButtonDefaults.buttonColors(
                    containerColor = JoshifyColors.Primary,
                    contentColor = JoshifyColors.OnPrimary,
                ),
                shape = RoundedCornerShape(12.dp),
                modifier = Modifier.weight(1f),
            ) {
                Text("Create", fontWeight = FontWeight.Bold)
            }
        }
    }
}

@Composable
private fun SheetRow(
    icon: ImageVector,
    label: String,
    tint: Color = JoshifyColors.TextPrimary,
    onClick: () -> Unit,
) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .clickable(onClick = onClick)
            .padding(horizontal = 20.dp, vertical = 14.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(icon, contentDescription = null, tint = tint, modifier = Modifier.size(22.dp))
        Spacer(Modifier.width(16.dp))
        Text(label, style = MaterialTheme.typography.bodyLarge, color = tint)
    }
}
