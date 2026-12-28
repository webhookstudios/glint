package io.github.webhookstudios.glint.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import io.github.webhookstudios.glint.BuildConfig
import io.github.webhookstudios.glint.R
import io.github.webhookstudios.glint.core.SAVE_FOLDER

@Composable
private fun Page(title: String, onBack: () -> Unit, content: @Composable () -> Unit) {
    Column(Modifier.fillMaxSize().background(sedge.page)) {
        Row(Modifier.fillMaxWidth().statusBarsPadding().height(60.dp).padding(horizontal = 6.dp), verticalAlignment = Alignment.CenterVertically) {
            IconAction(R.drawable.ph_arrow_left, "Back", onClick = onBack)
            Text(title, style = MaterialTheme.typography.headlineSmall, modifier = Modifier.padding(start = 4.dp))
        }
        Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).navigationBarsPadding().padding(bottom = 24.dp)) { content() }
    }
}

@Composable
fun SettingsPage(s: AppState) {
    val p = sedge
    val set = s.settings
    Page("Settings", onBack = { s.back() }) {
        Heading("Theme")
        Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()).padding(horizontal = 16.dp), horizontalArrangement = Arrangement.spacedBy(14.dp)) {
            for ((id, def) in Themes.all) {
                val look = palette(id, set.scheme, "", p.dark)
                val on = set.theme == id
                Column(
                    Modifier.width(64.dp).clip(MaterialTheme.shapes.medium).semantics(mergeDescendants = true) { role = Role.RadioButton; selected = on; contentDescription = def.label }
                        .clickable { s.change(set.copy(theme = id)) }.padding(vertical = 6.dp),
                    horizontalAlignment = Alignment.CenterHorizontally,
                ) {
                    Box(
                        Modifier.size(44.dp).clip(CircleShape).background(look.page).border(if (on) 3.dp else 1.dp, if (on) p.accentBg else p.line, CircleShape),
                        contentAlignment = Alignment.Center,
                    ) { Box(Modifier.size(20.dp).clip(CircleShape).background(look.accentBg)) }
                    Text(def.label, style = MaterialTheme.typography.labelSmall, maxLines = 1, modifier = Modifier.padding(top = 6.dp))
                }
            }
        }
        Spacer(Modifier.height(8.dp))
        Row(Modifier.padding(horizontal = 16.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            for ((k, label) in listOf("system" to "Match phone", "light" to "Light", "dark" to "Dark")) {
                Choice(label, on = set.scheme == k) { s.change(set.copy(scheme = k)) }
            }
        }
        Heading("Saving", Modifier.padding(top = 12.dp))
        Row2("Edited copies go to", SAVE_FOLDER.trimEnd('/') + ". Originals are never changed.", icon = R.drawable.ph_folder_simple)
        EditSlider("JPEG quality", set.quality.toFloat(), 60f..100f, resetTo = 92f, shown = { it.toInt().toString() }) { s.change(set.copy(quality = it.toInt())) }
        Heading("About", Modifier.padding(top = 12.dp))
        Row2("What's not on the phone yet", "Desktop features still to come", icon = R.drawable.ph_info, onClick = { s.open(Screen.NotYet) }) { Ico(R.drawable.ph_caret_right, null, tint = p.muted) }
        Row2("Glint for Android ${BuildConfig.VERSION_NAME}", "By Webhook Studios. Photos stay on your phone; Glint doesn't send them anywhere.", icon = R.drawable.ph_image_square)
    }
}

/** Said plainly, so nobody looks for something that isn't there. */
@Composable
fun NotYetPage(s: AppState) {
    val p = sedge
    Page("Not on the phone yet", onBack = { s.back() }) {
        Text(
            "Glint for Android has most of the editor: light and the tone curve, color (with single colors and grading), effects, looks, brush and gradient masks, spot removal, crop, and pasting one edit onto many photos. These desktop features aren't on the phone yet:",
            style = MaterialTheme.typography.bodyLarge, color = p.muted, modifier = Modifier.padding(horizontal = 20.dp, vertical = 8.dp),
        )
        val items = listOf(
            "Automatic masks" to "Sky, subject, brightness and color masks that find their area for you. The phone has brush, line and circle masks.",
            "Perspective and lens fixes" to "Straightening converging lines, distortion and color fringing.",
            "Assistant" to "Asking for changes in your own words.",
            "Library tools" to "Stars, color labels, stacks, people, the map, compare and survey.",
            "Export choices" to "Other formats, sizes, color spaces and batch export. The phone saves full-size JPEG copies.",
            "Saving over the original" to "The phone always saves a new copy.",
        )
        for ((t, d) in items) Row2(t, d)
    }
}
