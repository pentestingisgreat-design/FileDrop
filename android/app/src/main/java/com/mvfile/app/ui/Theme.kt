package com.mvfile.app.ui

import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.sp
import com.mvfile.app.data.ThemeMode

val BrandBlue = Color(0xFF4C9AFF)
val BrandSky = Color(0xFF8CC2FF)
val BrandAmber = Color(0xFFFFC266)
val BrandInk = Color(0xFF060A12)
val BrandSurfaceDark = Color(0xFF101A28)
val BrandSurfaceHighDark = Color(0xFF162334)

private val DarkColors = darkColorScheme(
    primary = BrandBlue,
    onPrimary = Color(0xFF001A33),
    primaryContainer = Color(0xFF123A66),
    onPrimaryContainer = Color(0xFFCFE3FF),
    secondary = BrandSky,
    onSecondary = Color(0xFF001A33),
    secondaryContainer = Color(0xFF17324D),
    onSecondaryContainer = Color(0xFFD3E7FF),
    tertiary = BrandAmber,
    background = BrandInk,
    onBackground = Color(0xFFE7EEF7),
    surface = BrandInk,
    onSurface = Color(0xFFE7EEF7),
    surfaceVariant = BrandSurfaceDark,
    onSurfaceVariant = Color(0xFFA9BAC5),
    surfaceContainer = BrandSurfaceDark,
    surfaceContainerHigh = BrandSurfaceHighDark,
    outline = Color(0xFF33465C),
    outlineVariant = Color(0xFF1E2C3D),
    error = Color(0xFFFF8A80),
    onError = Color(0xFF330000),
)

private val LightColors = lightColorScheme(
    primary = Color(0xFF1D5FC4),
    onPrimary = Color.White,
    primaryContainer = Color(0xFFD6E6FF),
    onPrimaryContainer = Color(0xFF001A33),
    secondary = Color(0xFF35608F),
    onSecondary = Color.White,
    secondaryContainer = Color(0xFFD0E6FA),
    onSecondaryContainer = Color(0xFF001E33),
    tertiary = Color(0xFF8A5A00),
    background = Color(0xFFF5F8F8),
    onBackground = Color(0xFF121A1E),
    surface = Color(0xFFF5F8F8),
    onSurface = Color(0xFF121A1E),
    surfaceVariant = Color(0xFFE3ECEE),
    onSurfaceVariant = Color(0xFF45555E),
    surfaceContainer = Color(0xFFEAF1F2),
    surfaceContainerHigh = Color(0xFFE0EAEC),
    outline = Color(0xFF71828A),
    outlineVariant = Color(0xFFC9D6D9),
    error = Color(0xFFB3261E),
)

private val BrandTypography = Typography(
    displaySmall = TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontWeight = FontWeight.SemiBold,
        fontSize = 34.sp,
        lineHeight = 40.sp,
        letterSpacing = (-0.5).sp,
    ),
    headlineMedium = TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontWeight = FontWeight.SemiBold,
        fontSize = 26.sp,
        lineHeight = 32.sp,
    ),
    titleLarge = TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontWeight = FontWeight.SemiBold,
        fontSize = 21.sp,
        lineHeight = 27.sp,
    ),
    titleMedium = TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontWeight = FontWeight.Medium,
        fontSize = 16.sp,
        lineHeight = 22.sp,
    ),
    bodyLarge = TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontSize = 16.sp,
        lineHeight = 24.sp,
    ),
    bodyMedium = TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontSize = 14.sp,
        lineHeight = 21.sp,
    ),
    labelLarge = TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontWeight = FontWeight.Medium,
        fontSize = 14.sp,
        letterSpacing = 0.2.sp,
    ),
    labelSmall = TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontWeight = FontWeight.Medium,
        fontSize = 11.sp,
        letterSpacing = 0.5.sp,
    ),
)

@Composable
fun MvFileTheme(mode: ThemeMode, content: @Composable () -> Unit) {
    val dark = when (mode) {
        ThemeMode.SYSTEM -> isSystemInDarkTheme()
        ThemeMode.LIGHT -> false
        ThemeMode.DARK -> true
    }
    MaterialTheme(
        colorScheme = if (dark) DarkColors else LightColors,
        typography = BrandTypography,
        content = content,
    )
}
