package dev.colibri.mobile

import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color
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

val ColibriTypography = Typography(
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

private val ColibriDarkColorScheme = darkColorScheme(
    primary = Color(0xFF5865F2),
    onPrimary = Color.White,
    secondaryContainer = Color(0xFF3F4248),
    onSecondaryContainer = Color(0xFFF2F3F5),
    surfaceContainerHigh = Color(0xFF2B2D31),
    surfaceVariant = Color(0xFF383A40),
    onSurfaceVariant = Color(0xFFB5BAC1),
    surface = Color(0xFF313338),
    onSurface = Color(0xFFF2F3F5),
    outlineVariant = Color(0xFF43464E),
)

private val ColibriLightColorScheme = lightColorScheme(
    primary = Color(0xFF5865F2),
    onPrimary = Color.White,
    surfaceContainerHigh = Color(0xFFFFFFFF),
    surfaceVariant = Color(0xFFE3E5E8),
    onSurfaceVariant = Color(0xFF4E5058),
    surface = Color(0xFFF2F3F5),
    onSurface = Color(0xFF060607),
    outlineVariant = Color(0xFFD4D7DC),
)

@Composable
fun ColibriTheme(
    isDark: Boolean,
    content: @Composable () -> Unit,
) {
    MaterialTheme(
        colorScheme = if (isDark) ColibriDarkColorScheme else ColibriLightColorScheme,
        typography = ColibriTypography,
        content = content,
    )
}
