package ru.vnutrset.android.ui

import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color

val BrandBlue = Color(0xFF3B82F6)
val BrandGreen = Color(0xFF10B981)
val DangerRed = Color(0xFFEF4444)

private val PaletteBgDark = Color(0xFF0F172A)
private val PaletteSurfaceDark = Color(0xFF1E293B)
private val PaletteSurfaceAltDark = Color(0xFF283548)
private val PaletteTextPrimaryDark = Color(0xFFF1F5F9)
private val PaletteTextSecondaryDark = Color(0xFF94A3B8)

private val PaletteBgLight = Color(0xFFF8FAFC)
private val PaletteSurfaceLight = Color(0xFFFFFFFF)
private val PaletteSurfaceAltLight = Color(0xFFE2E8F0)
private val PaletteTextPrimaryLight = Color(0xFF0F172A)
private val PaletteTextSecondaryLight = Color(0xFF475569)

val BgDark: Color
    @Composable get() = MaterialTheme.colorScheme.background

val SurfaceDark: Color
    @Composable get() = MaterialTheme.colorScheme.surface

val SurfaceAlt: Color
    @Composable get() = MaterialTheme.colorScheme.surfaceVariant

val TextPrimary: Color
    @Composable get() = MaterialTheme.colorScheme.onSurface

val TextSecondary: Color
    @Composable get() = MaterialTheme.colorScheme.onSurfaceVariant

private val DarkScheme = darkColorScheme(
    primary = BrandBlue,
    onPrimary = Color.White,
    secondary = BrandGreen,
    background = PaletteBgDark,
    onBackground = PaletteTextPrimaryDark,
    surface = PaletteSurfaceDark,
    onSurface = PaletteTextPrimaryDark,
    surfaceVariant = PaletteSurfaceAltDark,
    onSurfaceVariant = PaletteTextSecondaryDark,
    error = DangerRed,
)

private val LightScheme = lightColorScheme(
    primary = BrandBlue,
    onPrimary = Color.White,
    secondary = BrandGreen,
    background = PaletteBgLight,
    onBackground = PaletteTextPrimaryLight,
    surface = PaletteSurfaceLight,
    onSurface = PaletteTextPrimaryLight,
    surfaceVariant = PaletteSurfaceAltLight,
    onSurfaceVariant = PaletteTextSecondaryLight,
    error = DangerRed,
)

@Composable
fun VnutrSetTheme(
    themeMode: String = "dark",
    content: @Composable () -> Unit,
) {
    val useDark = when (themeMode) {
        "light" -> false
        "system" -> isSystemInDarkTheme()
        else -> true
    }
    MaterialTheme(
        colorScheme = if (useDark) DarkScheme else LightScheme,
        content = content,
    )
}
