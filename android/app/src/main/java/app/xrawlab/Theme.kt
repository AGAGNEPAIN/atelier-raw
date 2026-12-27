package app.xrawlab

import android.os.Build
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.ColorScheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.dynamicDarkColorScheme
import androidx.compose.material3.dynamicLightColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext

/**
 * Les couleurs du téléphone (Material You), comme Google Photos ; avant
 * Android 12, l'ambre de l'application Mac. `dark` : toujours sombre pour juger
 * une photo.
 */
@Composable
fun colors(dark: Boolean = isSystemInDarkTheme()): ColorScheme {
    val context = LocalContext.current
    return when {
        Build.VERSION.SDK_INT >= 31 -> if (dark) dynamicDarkColorScheme(context) else dynamicLightColorScheme(context)
        dark -> darkColorScheme(primary = Color(0xFFDBA661), onPrimary = Color(0xFF181818))
        else -> lightColorScheme(primary = Color(0xFF825513))
    }
}
