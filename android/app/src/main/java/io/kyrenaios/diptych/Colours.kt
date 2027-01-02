package io.kyrenaios.diptych

import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.ColorScheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color

/** The colours of the vases, which are the same by day and by night. */
object Vase {
    val clay = Color(0xffc9713d)
    val glaze = Color(0xff1b120c)
    /** The glaze as a ground, a little lighter than the page at night. */
    val ground = Color(0xff33231a)
    val cream = Color(0xfff7ead6)
}

/** By day the cream of the white-ground vases, with clay for what can be touched and ochre for what was noted. */
val Day: ColorScheme = lightColorScheme(
    primary = Color(0xff97461a), onPrimary = Color(0xffffffff),
    primaryContainer = Color(0xffffd9c0), onPrimaryContainer = Color(0xff4a1d03),
    inversePrimary = Color(0xfff0a073),
    secondary = Color(0xff765338), onSecondary = Color(0xffffffff),
    secondaryContainer = Color(0xfff5d9c3), onSecondaryContainer = Color(0xff3d2412),
    tertiary = Color(0xff7a5900), onTertiary = Color(0xffffffff),
    tertiaryContainer = Color(0xfff6dc98), onTertiaryContainer = Color(0xff3a2900),
    error = Color(0xffa80f34), onError = Color(0xffffffff),
    errorContainer = Color(0xffffd9dd), onErrorContainer = Color(0xff400010),
    background = Color(0xfffcf4e8), onBackground = Color(0xff20160f),
    surface = Color(0xfffcf4e8), onSurface = Color(0xff20160f),
    surfaceVariant = Color(0xfff0e0cd), onSurfaceVariant = Color(0xff615041),
    surfaceTint = Color(0xff97461a),
    inverseSurface = Color(0xff33231a), inverseOnSurface = Color(0xfff7ead6),
    outline = Color(0xff8a7462), outlineVariant = Color(0xffdcc7b1),
    surfaceBright = Color(0xfffcf4e8), surfaceDim = Color(0xffe2d5c4),
    surfaceContainerLowest = Color(0xfffffaf3), surfaceContainerLow = Color(0xfff8eddd),
    surfaceContainer = Color(0xfff4e7d5), surfaceContainerHigh = Color(0xfff0e0cb), surfaceContainerHighest = Color(0xffead8c1),
)

/** By night the black glaze. */
val Night: ColorScheme = darkColorScheme(
    primary = Color(0xfff0a073), onPrimary = Color(0xff3e1700),
    primaryContainer = Color(0xff6e3413), onPrimaryContainer = Color(0xffffdcc7),
    inversePrimary = Color(0xff97461a),
    secondary = Color(0xffdcbb9f), onSecondary = Color(0xff3c2614),
    secondaryContainer = Color(0xff553520), onSecondaryContainer = Color(0xfffadec8),
    tertiary = Color(0xffe6c26a), onTertiary = Color(0xff3d2e00),
    tertiaryContainer = Color(0xff57430a), onTertiaryContainer = Color(0xfffbe2a5),
    error = Color(0xffffb2ba), onError = Color(0xff67001c),
    errorContainer = Color(0xff8a0f2c), onErrorContainer = Color(0xffffd9dd),
    background = Color(0xff14100c), onBackground = Color(0xfff0e3d2),
    surface = Color(0xff14100c), onSurface = Color(0xfff0e3d2),
    surfaceVariant = Color(0xff4b3d32), onSurfaceVariant = Color(0xffcdb9a6),
    surfaceTint = Color(0xfff0a073),
    inverseSurface = Color(0xfff0e3d2), inverseOnSurface = Color(0xff33231a),
    outline = Color(0xff97836f), outlineVariant = Color(0xff4b3d32),
    surfaceBright = Color(0xff3d332b), surfaceDim = Color(0xff14100c),
    surfaceContainerLowest = Color(0xff0e0a07), surfaceContainerLow = Color(0xff1c1611),
    surfaceContainer = Color(0xff211a14), surfaceContainerHigh = Color(0xff2c231c), surfaceContainerHighest = Color(0xff382d25),
)

@Composable
fun Theme(content: @Composable () -> Unit) = MaterialTheme(if (isSystemInDarkTheme()) Night else Day, typography = Letters, content = content)
