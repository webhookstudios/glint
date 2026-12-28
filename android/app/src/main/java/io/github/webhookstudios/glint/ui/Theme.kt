package io.github.webhookstudios.glint.ui

import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Shapes
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.remember
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.compositeOver
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontVariation
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import io.github.webhookstudios.glint.R
import io.github.webhookstudios.glint.core.Glint
import io.github.webhookstudios.glint.core.Native
import io.github.webhookstudios.glint.core.Settings
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.decodeFromJsonElement
import kotlinx.serialization.json.jsonObject

@Serializable
data class ThemeDef(
    val label: String,
    val dark: Boolean? = null,
    val colors: Map<String, String>? = null,
    val light_colors: Map<String, String>? = null,
    val dark_colors: Map<String, String>? = null,
)

@Serializable
data class Accent(val color: String, val label: String)

@Serializable
private data class ThemesFile(val themes: Map<String, ThemeDef>, val accents: List<Accent>)

/** The Sedge themes, straight from the same list the desktop apps use. */
object Themes {
    private val file: ThemesFile by lazy {
        Glint.json.decodeFromJsonElement(Glint.json.parseToJsonElement(Native.call("themes", "{}")).jsonObject.getValue("ok"))
    }
    val all: Map<String, ThemeDef> get() = file.themes
    val accents: List<Accent> get() = file.accents
}

@Immutable
data class Palette(
    val dark: Boolean,
    val accentBg: Color,
    val accentFg: Color,
    /** The accent for words and small marks on the page. */
    val accent: Color,
    val page: Color,
    val ink: Color,
    val bar: Color,
    val card: Color,
    val popover: Color,
    val muted: Color,
    val line: Color,
) {
    /** A soft fill for buttons, chips and the unfilled part of a bar. */
    val soft get() = lerp(page, ink, if (dark) 0.10f else 0.065f)
    val tint get() = lerp(page, accentBg, if (dark) 0.34f else 0.16f)
}

private fun hex(s: String): Color? = s.trim().removePrefix("#").takeIf { it.length == 6 }?.toLongOrNull(16)?.let { Color(0xFF000000 or it) }

private fun color(s: String?, over: Color): Color? {
    if (s == null) return null
    hex(s)?.let { return it }
    // rgb(r g b / a%), a see-through tint laid over the page.
    val n = Regex("[0-9.]+").findAll(s).map { it.value.toFloat() }.toList()
    if (n.size < 3) return null
    return Color(n[0] / 255, n[1] / 255, n[2] / 255, (n.getOrNull(3) ?: 100f) / 100).compositeOver(over)
}

fun palette(theme: String, scheme: String, accent: String, systemDark: Boolean): Palette {
    val def = Themes.all[theme] ?: Themes.all.getValue("sedge")
    val dark = def.dark ?: when (scheme) {
        "dark" -> true
        "light" -> false
        else -> systemDark
    }
    val c = def.colors ?: (if (dark) def.dark_colors else def.light_colors).orEmpty()
    val page = color(c["window_bg"], Color.Black) ?: Color.Black
    fun pick(k: String, other: Color) = color(c[k], page) ?: other
    val ink = pick("window_fg", Color.White)
    var bg = pick("accent_bg", Color(0xFF247268))
    var words = pick("accent", bg)
    var fg = pick("accent_fg", Color.White)
    hex(accent)?.let {
        bg = it
        words = if (dark) lerp(it, Color.White, 0.45f) else lerp(it, Color.Black, 0.12f)
        fg = if (it.luminance() > 0.35f) Color(0xFF1A1206) else Color.White
    }
    return Palette(
        dark, bg, fg, words, page, ink,
        bar = pick("headerbar_bg", page),
        card = pick("card_bg", page),
        popover = pick("popover_bg", page),
        muted = pick("muted", lerp(ink, page, 0.4f)),
        line = pick("line", lerp(ink, page, 0.8f)),
    )
}

val LocalPalette = staticCompositionLocalOf<Palette> { error("No theme") }
val sedge: Palette @Composable get() = LocalPalette.current

val YoungSerif = FontFamily(Font(R.font.young_serif))
val PublicSans = FontFamily(
    listOf(400, 500, 600, 700).map { Font(R.font.public_sans, FontWeight(it), variationSettings = FontVariation.Settings(FontVariation.weight(it))) },
)

private fun serif(size: Int, line: Int) = TextStyle(fontFamily = YoungSerif, fontSize = size.sp, lineHeight = line.sp)
private fun sans(size: Float, line: Int, weight: Int = 400) = TextStyle(fontFamily = PublicSans, fontWeight = FontWeight(weight), fontSize = size.sp, lineHeight = line.sp)

private val type = Typography(
    displaySmall = serif(32, 38),
    headlineMedium = serif(26, 32),
    headlineSmall = serif(23, 29),
    titleLarge = serif(20, 26),
    titleMedium = sans(16f, 22, 600),
    titleSmall = sans(14.5f, 20, 600),
    bodyLarge = sans(16f, 25),
    bodyMedium = sans(14.5f, 21),
    bodySmall = sans(13f, 18),
    labelLarge = sans(14.5f, 20, 600),
    labelMedium = sans(13f, 17, 600),
    labelSmall = sans(12f, 16, 500),
)

/** For numbers that change in place, such as the time left. */
val TextStyle.steady get() = copy(fontFeatureSettings = "tnum")

@Composable
fun GlintTheme(settings: Settings, content: @Composable () -> Unit) {
    val systemDark = isSystemInDarkTheme()
    val p = remember(settings.theme, settings.scheme, settings.accent, systemDark) { palette(settings.theme, settings.scheme, settings.accent, systemDark) }
    val base = if (p.dark) darkColorScheme() else lightColorScheme()
    val scheme = base.copy(
        primary = p.accentBg, onPrimary = p.accentFg,
        primaryContainer = p.tint, onPrimaryContainer = p.ink,
        secondary = p.accent, onSecondary = p.page,
        secondaryContainer = p.tint, onSecondaryContainer = p.ink,
        background = p.page, onBackground = p.ink,
        surface = p.page, onSurface = p.ink,
        surfaceVariant = p.soft, onSurfaceVariant = p.muted,
        surfaceContainerLowest = p.page, surfaceContainerLow = p.popover, surfaceContainer = p.popover,
        surfaceContainerHigh = p.popover, surfaceContainerHighest = p.soft,
        surfaceTint = Color.Transparent,
        inverseSurface = p.ink, inverseOnSurface = p.page, inversePrimary = lerp(p.accentBg, p.page, 0.45f),
        outline = p.muted, outlineVariant = p.line,
    )
    CompositionLocalProvider(LocalPalette provides p, LocalContentColor provides p.ink) {
        MaterialTheme(
            colorScheme = scheme,
            typography = type,
            shapes = Shapes(small = RoundedCornerShape(10.dp), medium = RoundedCornerShape(14.dp), large = RoundedCornerShape(20.dp), extraLarge = RoundedCornerShape(26.dp)),
            content = content,
        )
    }
}
