package dev.cola.mobile

import android.os.Build
import androidx.compose.material3.ColorScheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.dynamicDarkColorScheme
import androidx.compose.material3.dynamicLightColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight

val LineSeedSansFamily = FontFamily(
    Font(R.font.line_seed_sans_th, FontWeight.Thin),
    Font(R.font.line_seed_sans_th, FontWeight.ExtraLight),
    Font(R.font.line_seed_sans_th, FontWeight.Light),
    Font(R.font.line_seed_sans_rg, FontWeight.Normal),
    Font(R.font.line_seed_sans_rg, FontWeight.Medium),
    Font(R.font.line_seed_sans_bd, FontWeight.SemiBold),
    Font(R.font.line_seed_sans_bd, FontWeight.Bold),
    Font(R.font.line_seed_sans_xbd, FontWeight.ExtraBold),
    Font(R.font.line_seed_sans_he, FontWeight.Black),
)

private val BaseTypography = Typography()

val ColaTypography = Typography(
    displayLarge = BaseTypography.displayLarge.copy(fontFamily = LineSeedSansFamily),
    displayMedium = BaseTypography.displayMedium.copy(fontFamily = LineSeedSansFamily),
    displaySmall = BaseTypography.displaySmall.copy(fontFamily = LineSeedSansFamily),
    headlineLarge = BaseTypography.headlineLarge.copy(fontFamily = LineSeedSansFamily),
    headlineMedium = BaseTypography.headlineMedium.copy(fontFamily = LineSeedSansFamily),
    headlineSmall = BaseTypography.headlineSmall.copy(fontFamily = LineSeedSansFamily),
    titleLarge = BaseTypography.titleLarge.copy(fontFamily = LineSeedSansFamily),
    titleMedium = BaseTypography.titleMedium.copy(fontFamily = LineSeedSansFamily),
    titleSmall = BaseTypography.titleSmall.copy(fontFamily = LineSeedSansFamily),
    bodyLarge = BaseTypography.bodyLarge.copy(fontFamily = LineSeedSansFamily),
    bodyMedium = BaseTypography.bodyMedium.copy(fontFamily = LineSeedSansFamily),
    bodySmall = BaseTypography.bodySmall.copy(fontFamily = LineSeedSansFamily),
    labelLarge = BaseTypography.labelLarge.copy(fontFamily = LineSeedSansFamily),
    labelMedium = BaseTypography.labelMedium.copy(fontFamily = LineSeedSansFamily),
    labelSmall = BaseTypography.labelSmall.copy(fontFamily = LineSeedSansFamily),
)

private val ColaDarkColorScheme = darkColorScheme(
    primary = Color(0xFFD97736),
    onPrimary = Color.White,
    primaryContainer = Color(0xFF4A2A14),
    onPrimaryContainer = Color(0xFFFFDCC5),
    secondaryContainer = Color(0xFF27272A),
    onSecondaryContainer = Color(0xFFF4F4F5),
    tertiary = Color(0xFF38BDF8),
    background = Color(0xFF141416),
    surfaceContainerLowest = Color(0xFF0E0E10),
    surfaceContainerLow = Color(0xFF1C1C1F),
    surfaceContainer = Color(0xFF1C1C1F),
    surfaceContainerHigh = Color(0xFF27272A),
    surfaceVariant = Color(0xFF27272A),
    onSurfaceVariant = Color(0xFF8E8E93),
    surface = Color(0xFF141416),
    onSurface = Color(0xFFF4F4F5),
    outlineVariant = Color(0xFF323238),
)

private val ColaLightColorScheme = lightColorScheme(
    primary = Color(0xFFC46121),
    onPrimary = Color.White,
    primaryContainer = Color(0xFFFCE4D2),
    onPrimaryContainer = Color(0xFF3B1A06),
    secondaryContainer = Color(0xFFE7E5E0),
    onSecondaryContainer = Color(0xFF141416),
    tertiary = Color(0xFF0284C7),
    background = Color(0xFFFAF9F7),
    surfaceContainerLowest = Color(0xFFEAE7E1),
    surfaceContainerLow = Color(0xFFF1EFEA),
    surfaceContainer = Color(0xFFF1EFEA),
    surfaceContainerHigh = Color(0xFFE7E5E0),
    surfaceVariant = Color(0xFFE7E5E0),
    onSurfaceVariant = Color(0xFF71717A),
    surface = Color(0xFFFAF9F7),
    onSurface = Color(0xFF141416),
    outlineVariant = Color(0xFFD8D5CE),
)

private fun Color.toRgb24(): Int = toArgb() and 0x00FFFFFF

fun ColorScheme.toDynamicPaletteModel(): DynamicPaletteModel = DynamicPaletteModel(
    canvasBg = surface.toRgb24(),
    embedBg = surfaceContainerLow.toRgb24(),
    chipBg = surfaceContainerHigh.toRgb24(),
    textPrimary = onSurface.toRgb24(),
    textSecondary = lerp(surface, onSurface, 0.88f).toRgb24(),
    textMuted = onSurfaceVariant.toRgb24(),
    accent = primary.toRgb24(),
    link = tertiary.toRgb24(),
    mentionText = primary.toRgb24(),
)

@Composable
fun ColaTheme(
    isDark: Boolean,
    dynamicColor: Boolean = true,
    content: @Composable () -> Unit,
) {
    val context = LocalContext.current
    val colorScheme = when {
        dynamicColor && Build.VERSION.SDK_INT >= Build.VERSION_CODES.S -> {
            if (isDark) dynamicDarkColorScheme(context) else dynamicLightColorScheme(context)
        }
        isDark -> ColaDarkColorScheme
        else -> ColaLightColorScheme
    }
    MaterialTheme(
        colorScheme = colorScheme,
        typography = ColaTypography,
        content = content,
    )
}
