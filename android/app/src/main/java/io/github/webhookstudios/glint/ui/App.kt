package io.github.webhookstudios.glint.ui

import android.content.Intent
import android.net.Uri
import android.provider.OpenableColumns
import android.provider.Settings as AndroidSettings
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.NavigationBarItemDefaults
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.systemBars
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import io.github.webhookstudios.glint.R
import io.github.webhookstudios.glint.core.Access
import io.github.webhookstudios.glint.core.Library
import io.github.webhookstudios.glint.core.Photo
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

@Composable
fun App(s: AppState) {
    BackHandler(enabled = s.stack.isNotEmpty()) { s.back() }
    Box(Modifier.fillMaxSize().background(sedge.page)) {
        // Keyed by what a screen is, so one refreshed with new photos isn't rebuilt (or faded).
        AnimatedContent(
            s.stack.lastOrNull(),
            transitionSpec = { fadeIn() togetherWith fadeOut() },
            contentKey = { top ->
                when (top) {
                    null -> "home"
                    is Screen.Viewer -> "viewer"
                    is Screen.Editor -> "editor:${top.photo.id}:${top.photo.uri}"
                    is Screen.InAlbum -> "album:${top.album.id}"
                    else -> top
                }
            },
            label = "screen",
        ) { top ->
            when (top) {
                null -> Home(s)
                is Screen.InAlbum -> AlbumPage(s, top.album)
                is Screen.Viewer -> ViewerPage(s, top.photos, top.start)
                is Screen.Editor -> EditorPage(s, top.photo)
                is Screen.Outside -> OutsidePage(s, top)
                Screen.Edited -> EditedPage(s)
                is Screen.Collage -> CollagePage(s, top.photos)
                Screen.Settings -> SettingsPage(s)
                Screen.NotYet -> NotYetPage(s)
            }
        }
        s.toast?.let { msg ->
            Surface(
                shape = RoundedCornerShape(14.dp),
                color = sedge.ink,
                contentColor = sedge.page,
                modifier = Modifier.align(Alignment.BottomCenter).navigationBarsPadding().padding(bottom = 96.dp, start = 24.dp, end = 24.dp)
                    .semantics { liveRegion = LiveRegionMode.Polite },
            ) { Text(msg, style = MaterialTheme.typography.bodyMedium, modifier = Modifier.padding(horizontal = 18.dp, vertical = 12.dp)) }
        }
    }
}

@Composable
private fun Home(s: AppState) {
    val p = sedge
    val items = buildList {
        add(Triple(Tab.Photos, R.drawable.ph_images, R.drawable.ph_images_fill))
        add(Triple(Tab.Albums, R.drawable.ph_folders, R.drawable.ph_folders_fill))
        if (Library.favoritesWork) add(Triple(Tab.Favorites, R.drawable.ph_heart, R.drawable.ph_heart_fill))
    }
    val showNav = s.access != Access.None
    val content: @Composable () -> Unit = {
        when {
            s.access == Access.None -> Welcome(s)
            s.loading -> Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) { CircularProgressIndicator(color = p.accentBg) }
            else -> when (s.tab) {
                Tab.Photos -> PhotosPage(s, s.photos, title = "Photos", empty = "No photos yet. Pictures you take or save show up here.")
                Tab.Albums -> AlbumsPage(s)
                Tab.Favorites -> PhotosPage(s, s.favorites, title = "Favorites", empty = "No favorites yet. Tap the heart on a photo to keep it here.")
            }
        }
    }
    androidx.compose.foundation.layout.BoxWithConstraints(Modifier.fillMaxSize().background(p.page)) {
        if (maxWidth > maxHeight && maxWidth >= 560.dp) {
            // Sideways and on tablets the tabs move to a rail on the left, so photos get the full height.
            Row(Modifier.fillMaxSize()) {
                if (showNav) androidx.compose.material3.NavigationRail(
                    containerColor = p.bar,
                    modifier = Modifier.fillMaxHeight(),
                    windowInsets = androidx.compose.foundation.layout.WindowInsets.systemBars.only(androidx.compose.foundation.layout.WindowInsetsSides.Vertical + androidx.compose.foundation.layout.WindowInsetsSides.Start),
                ) {
                    Spacer(Modifier.weight(1f))
                    for ((tab, off, on) in items) {
                        androidx.compose.material3.NavigationRailItem(
                            selected = s.tab == tab,
                            onClick = { s.tab = tab },
                            icon = { Ico(if (s.tab == tab) on else off, null) },
                            label = { Text(tab.label) },
                            colors = androidx.compose.material3.NavigationRailItemDefaults.colors(indicatorColor = p.tint, selectedIconColor = p.ink, selectedTextColor = p.ink, unselectedIconColor = p.muted, unselectedTextColor = p.muted),
                        )
                    }
                    Spacer(Modifier.weight(1f))
                }
                Box(Modifier.weight(1f).fillMaxHeight()) { content() }
            }
        } else {
            Scaffold(
                containerColor = p.page,
                bottomBar = {
                    if (showNav) NavigationBar(containerColor = p.bar) {
                        for ((tab, off, on) in items) {
                            NavigationBarItem(
                                selected = s.tab == tab,
                                onClick = { s.tab = tab },
                                icon = { Ico(if (s.tab == tab) on else off, null) },
                                label = { Text(tab.label) },
                                colors = NavigationBarItemDefaults.colors(indicatorColor = p.tint, selectedIconColor = p.ink, selectedTextColor = p.ink, unselectedIconColor = p.muted, unselectedTextColor = p.muted),
                            )
                        }
                    }
                },
            ) { pad ->
                Box(Modifier.fillMaxSize().padding(bottom = pad.calculateBottomPadding())) { content() }
            }
        }
    }
}

/** First run: what Glint is, and asking to see the photos. */
@Composable
private fun Welcome(s: AppState) {
    val p = sedge
    val context = LocalContext.current
    var asked by remember { mutableStateOf(false) }
    val ask = rememberLauncherForActivityResult(ActivityResultContracts.RequestMultiplePermissions()) {
        asked = true
        s.reload()
    }
    // Scrolls when it can't fit (sideways, or with large text), and stays centered when it can.
    androidx.compose.foundation.layout.BoxWithConstraints(Modifier.fillMaxSize().statusBarsPadding().navigationBarsPadding(), contentAlignment = Alignment.Center) {
    Column(
        Modifier.verticalScroll(androidx.compose.foundation.rememberScrollState()).heightIn(min = maxHeight).widthIn(max = 560.dp).padding(28.dp),
        verticalArrangement = Arrangement.Center,
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        androidx.compose.foundation.Image(
            androidx.compose.ui.res.painterResource(R.mipmap.ic_launcher_foreground), contentDescription = null,
            modifier = Modifier.size(120.dp),
        )
        Spacer(Modifier.height(24.dp))
        Text("Glint", style = MaterialTheme.typography.displaySmall)
        Spacer(Modifier.height(8.dp))
        Text(
            "Browse and edit the photos on your phone. Edits are saved as new copies, so your originals stay as they are.",
            style = MaterialTheme.typography.bodyLarge, color = p.muted, textAlign = TextAlign.Center, modifier = Modifier.widthIn(max = 420.dp),
        )
        Spacer(Modifier.height(28.dp))
        Pill("Show my photos", filled = true) { ask.launch(Library.permissions) }
        if (asked) {
            Spacer(Modifier.height(16.dp))
            Text("Android didn't give Glint access. You can allow it in Glint's app settings.", style = MaterialTheme.typography.bodySmall, color = p.muted, textAlign = TextAlign.Center)
            Spacer(Modifier.height(8.dp))
            Pill("Open app settings") {
                context.startActivity(Intent(AndroidSettings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", context.packageName, null)))
            }
        }
    }
    }
}

/** A picture another app handed over: shown in the viewer, or straight in the editor. */
@Composable
private fun OutsidePage(s: AppState, o: Screen.Outside) {
    val context = LocalContext.current
    var photo by remember(o) { mutableStateOf<Photo?>(null) }
    LaunchedEffect(o) {
        photo = withContext(Dispatchers.IO) {
            val known = s.photos.firstOrNull { it.uri == o.uri }
            known ?: run {
                var name = "Photo.jpg"
                var size = 0L
                runCatching {
                    context.contentResolver.query(o.uri, arrayOf(OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE), null, null, null)?.use { c ->
                        if (c.moveToFirst()) {
                            name = c.getString(0) ?: name
                            size = c.getLong(1)
                        }
                    }
                }
                Photo(-o.uri.hashCode().toLong().let { if (it > 0) -it else it }, o.uri, name, o.mime ?: context.contentResolver.getType(o.uri), System.currentTimeMillis(), 0, 0, size, "", "", false, "")
            }
        }
    }
    val ph = photo
    if (ph == null) {
        Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) { CircularProgressIndicator(color = sedge.accentBg) }
    } else if (o.edit) {
        EditorPage(s, ph)
    } else {
        ViewerPage(s, listOf(ph), 0)
    }
}

val Color.Companion.Scrim get() = Color(0x99000000)

@Composable
fun FullWidthCenter(content: @Composable () -> Unit) = Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.Center) { content() }
