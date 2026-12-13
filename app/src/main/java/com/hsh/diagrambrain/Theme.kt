package com.hsh.diagrambrain

import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Typography
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.sp

private val scheme = lightColorScheme(
    primary = Color(0xFF1E4FD8),
    onPrimary = Color.White,
    primaryContainer = Color(0xFFE2EAFE),
    onPrimaryContainer = Color(0xFF10275C),
    secondary = Color(0xFF0E8A6A),
    secondaryContainer = Color(0xFFDDF4EC),
    onSecondaryContainer = Color(0xFF06392C),
    tertiary = Color(0xFFC45C18),
    background = Color(0xFFF6F7FA),
    surface = Color.White,
    surfaceVariant = Color(0xFFEDF0F6),
    onSurface = Color(0xFF171B24),
    onSurfaceVariant = Color(0xFF5A6377),
    outline = Color(0xFFC9CFDC),
)

private val typography = Typography(
    titleLarge = TextStyle(fontSize = 20.sp, fontWeight = FontWeight.SemiBold),
    titleMedium = TextStyle(fontSize = 16.sp, fontWeight = FontWeight.SemiBold),
    bodyMedium = TextStyle(fontSize = 14.sp),
    bodySmall = TextStyle(fontSize = 12.sp),
    labelSmall = TextStyle(fontSize = 11.sp, fontWeight = FontWeight.Medium),
)

@Composable
fun DiagramTheme(content: @Composable () -> Unit) {
    MaterialTheme(colorScheme = scheme, typography = typography, content = content)
}
