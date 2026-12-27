package app.xrawlab

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Matrix
import android.media.ExifInterface
import androidx.compose.animation.Crossfade
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import java.io.File

/** Le JPEG développé par l'appareil note son sens sans tourner ses pixels. */
fun upright(file: File): ImageBitmap? {
    val bitmap = BitmapFactory.decodeFile(file.absolutePath) ?: return null
    val turn = when (ExifInterface(file.absolutePath).getAttributeInt(ExifInterface.TAG_ORIENTATION, 1)) {
        ExifInterface.ORIENTATION_ROTATE_180 -> 180f
        ExifInterface.ORIENTATION_ROTATE_90 -> 90f
        ExifInterface.ORIENTATION_ROTATE_270 -> 270f
        else -> return bitmap.asImageBitmap()
    }
    val matrix = Matrix().apply { postRotate(turn) }
    return Bitmap.createBitmap(bitmap, 0, 0, bitmap.width, bitmap.height, matrix, true).asImageBitmap()
}

/** Une image qui apparaît en fondu, et passe en fondu à la suivante. */
@Composable
fun Picture(file: File?, modifier: Modifier, scale: ContentScale, backdrop: Color = MaterialTheme.colorScheme.surfaceContainer) {
    val bitmap = remember(file) { file?.let(::upright) }
    Box(modifier.background(backdrop)) {
        Crossfade(bitmap, animationSpec = tween(220), label = "picture") { shown ->
            shown?.let { Image(it, null, Modifier.fillMaxSize(), contentScale = scale) }
        }
    }
}

/** Une étiquette posée sur une image. */
@Composable
fun Tag(text: String, modifier: Modifier = Modifier) {
    Text(
        text,
        modifier.padding(6.dp).clip(RoundedCornerShape(8.dp)).background(Color(0xAA000000)).padding(horizontal = 8.dp, vertical = 3.dp),
        style = MaterialTheme.typography.labelSmall,
        color = Color.White,
    )
}

/**
 * Une vignette carrée, bord à bord. Choisie, la photo se retire dans son cadre,
 * comme dans Google Photos.
 */
@OptIn(ExperimentalFoundationApi::class)
@Composable
fun Tile(
    name: String,
    picture: File?,
    selected: Boolean,
    selecting: Boolean,
    tag: String?,
    modifier: Modifier = Modifier,
    onLongClick: (() -> Unit)? = null,
    onClick: () -> Unit,
) {
    val inset by animateDpAsState(if (selected) 10.dp else 0.dp, label = "inset")
    val corner by animateDpAsState(if (selected) 16.dp else 0.dp, label = "corner")
    Box(
        modifier.aspectRatio(1f)
            .background(if (selected) MaterialTheme.colorScheme.primaryContainer else Color.Transparent)
            .combinedClickable(onClick = onClick, onLongClick = onLongClick)
            .semantics { contentDescription = name },
    ) {
        Picture(picture, Modifier.fillMaxSize().padding(inset).clip(RoundedCornerShape(corner)), ContentScale.Crop)
        tag?.let { Tag(it, Modifier.align(Alignment.BottomEnd).padding(inset)) }
        if (selecting) {
            val mark = Modifier.padding(6.dp).size(22.dp).clip(CircleShape)
            if (selected) {
                Box(mark.background(MaterialTheme.colorScheme.primary), contentAlignment = Alignment.Center) {
                    Icon(painterResource(R.drawable.check), null, Modifier.size(16.dp), tint = MaterialTheme.colorScheme.onPrimary)
                }
            } else {
                Box(mark.background(Color(0x55000000)).border(2.dp, Color.White, CircleShape))
            }
        }
    }
}

/** Ce qu'il y a à faire quand une page est vide ou bloquée. */
@Composable
fun Explain(title: String, text: String, modifier: Modifier = Modifier) {
    Column(modifier.fillMaxWidth().padding(32.dp), horizontalAlignment = Alignment.CenterHorizontally) {
        Text(title, style = MaterialTheme.typography.titleLarge, textAlign = TextAlign.Center)
        Text(text, Modifier.padding(top = 12.dp), style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
    }
}

/** Un outil de la barre du bas : une icône, son nom dessous. */
@Composable
fun ToolItem(icon: Int, label: String, active: Boolean = false, enabled: Boolean = true, onClick: () -> Unit) {
    val scheme = MaterialTheme.colorScheme
    val color = when {
        !enabled -> scheme.onSurface.copy(alpha = 0.38f)
        active -> scheme.primary
        else -> scheme.onSurface
    }
    Column(
        Modifier.clip(RoundedCornerShape(16.dp)).clickable(enabled = enabled, onClick = onClick).padding(horizontal = 16.dp, vertical = 8.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Icon(painterResource(icon), null, Modifier.size(24.dp), tint = color)
        Text(label, Modifier.padding(top = 4.dp), style = MaterialTheme.typography.labelMedium, color = color, maxLines = 1)
    }
}
