package app.xrawlab

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Matrix
import android.media.ExifInterface
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import java.io.File

/** Le JPEG développé par l'appareil note son sens sans tourner ses pixels. */
private fun upright(file: File): ImageBitmap? {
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

@Composable
fun Picture(file: File?, modifier: Modifier, scale: ContentScale) {
    val bitmap = remember(file) { file?.let(::upright) }
    Box(modifier.background(MaterialTheme.colorScheme.surfaceContainer)) {
        bitmap?.let { Image(it, null, Modifier.fillMaxSize(), contentScale = scale) }
    }
}

/** Une étiquette posée sur une image. */
@Composable
fun Tag(text: String, modifier: Modifier = Modifier) {
    Text(
        text,
        modifier.padding(6.dp).clip(RoundedCornerShape(6.dp)).background(Color(0xCC000000)).padding(horizontal = 6.dp, vertical = 2.dp),
        style = MaterialTheme.typography.labelSmall,
        color = Color.White,
    )
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
fun Tile(name: String, picture: File?, selected: Boolean, tag: String?, onLongClick: (() -> Unit)? = null, onClick: () -> Unit) {
    val shape = RoundedCornerShape(10.dp)
    val outline = if (selected) MaterialTheme.colorScheme.primary else Color.Transparent
    Column(Modifier.clip(shape).border(2.dp, outline, shape).combinedClickable(onClick = onClick, onLongClick = onLongClick).padding(3.dp)) {
        Box {
            Picture(picture, Modifier.fillMaxWidth().aspectRatio(1.5f).clip(RoundedCornerShape(8.dp)), ContentScale.Crop)
            tag?.let { Tag(it, Modifier.align(Alignment.BottomStart)) }
            if (selected) Tag("✓", Modifier.align(Alignment.TopEnd))
        }
        Text(name, style = MaterialTheme.typography.labelSmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
}

/** Ce qu'il y a à faire quand une page est vide ou bloquée. */
@Composable
fun Explain(title: String, text: String, modifier: Modifier = Modifier) {
    Column(modifier.fillMaxWidth().padding(24.dp), horizontalAlignment = Alignment.CenterHorizontally) {
        Text(title, style = MaterialTheme.typography.titleMedium)
        Text(text, Modifier.padding(top = 8.dp), style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
    }
}
