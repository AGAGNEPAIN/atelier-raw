package app.xrawlab

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.drag
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.material3.Button
import androidx.compose.material3.FilterChip
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Slider
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.graphics.drawscope.withTransform
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.positionChange
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import java.io.File
import kotlin.math.abs
import kotlin.math.cos
import kotlin.math.min
import kotlin.math.roundToInt
import kotlin.math.sin
import org.json.JSONObject

/**
 * Un recadrage, au format du Mac : quarts de tour horaires, redressement en
 * degrés, puis un cadre en fractions de l'image redressée.
 */
data class Crop(
    val quarters: Int = 0,
    val angle: Float = 0f,
    val x: Float = 0f,
    val y: Float = 0f,
    val w: Float = 1f,
    val h: Float = 1f,
) {
    val untouched get() = this == Crop()

    fun json(): JSONObject = JSONObject().put("quarters", quarters).put("angle", angle.toDouble())
        .put("frame", JSONObject().put("x", x.toDouble()).put("y", y.toDouble()).put("w", w.toDouble()).put("h", h.toDouble()))

    fun whole() = copy(x = 0f, y = 0f, w = 1f, h = 1f)

    companion object {
        fun from(json: JSONObject): Crop {
            val frame = json.getJSONObject("frame")
            fun number(o: JSONObject, key: String) = o.getDouble(key).toFloat()
            return Crop(json.getInt("quarters"), number(json, "angle"), number(frame, "x"), number(frame, "y"), number(frame, "w"), number(frame, "h"))
        }
    }
}

/** Plus petit cadre autorisé, en fraction de l'image. */
private const val MIN_FRAME = 0.05f

private val RATIOS = listOf("3:2" to 1.5f, "4:3" to 4f / 3f, "1:1" to 1f, "5:4" to 1.25f, "7:5" to 1.4f, "16:9" to 16f / 9f, "65:24" to 65f / 24f)

/** La part de l'image tournée de `angle` degrés qui n'a pas de coin vide. */
private fun inscribed(w: Float, h: Float, angle: Float): Float {
    val a = Math.toRadians(abs(angle).toDouble())
    val s = sin(a).toFloat()
    val c = cos(a).toFloat()
    return min(w / (w * c + h * s), h / (w * s + h * c))
}

/** Dimensions après quarts de tour et redressement. */
private fun oriented(width: Float, height: Float, crop: Crop): Size {
    val w = if (crop.quarters % 2 == 1) height else width
    val h = if (crop.quarters % 2 == 1) width else height
    val k = inscribed(w, h, crop.angle)
    return Size(w * k, h * k)
}

/** Le plus grand cadre centré au rapport demandé. `image` = largeur / hauteur. */
private fun framed(crop: Crop, ratio: Float, image: Float): Crop {
    val w = if (ratio > image) 1f else ratio / image
    val h = if (ratio > image) image / ratio else 1f
    return crop.copy(x = (1 - w) / 2, y = (1 - h) / 2, w = w, h = h)
}

/** Le cadre quand on tire `handle` de (dx, dy). 0 = déplacer ; bits : 1 gauche, 2 droite, 4 haut, 8 bas. */
private fun resized(start: Crop, handle: Int, dx: Float, dy: Float, ratio: Float?, image: Float): Crop {
    if (handle == 0) {
        return start.copy(x = (start.x + dx).coerceIn(0f, maxOf(1 - start.w, 0f)), y = (start.y + dy).coerceIn(0f, maxOf(1 - start.h, 0f)))
    }
    var l = start.x
    var t = start.y
    var r = start.x + start.w
    var b = start.y + start.h
    if (handle and 1 != 0) l = (l + dx).coerceIn(0f, maxOf(r - MIN_FRAME, 0f))
    if (handle and 2 != 0) r = (r + dx).coerceIn(minOf(l + MIN_FRAME, 1f), 1f)
    if (handle and 4 != 0) t = (t + dy).coerceIn(0f, maxOf(b - MIN_FRAME, 0f))
    if (handle and 8 != 0) b = (b + dy).coerceIn(minOf(t + MIN_FRAME, 1f), 1f)
    if (ratio != null) {
        // Largeur et hauteur en fractions vérifient w = h * k ; l'ancre ne bouge pas.
        val k = ratio / image
        val anchorX = if (handle and 1 != 0) r else l
        val anchorY = if (handle and 4 != 0) b else t
        val maxW = if (handle and 1 != 0) anchorX else 1 - anchorX
        val maxH = if (handle and 4 != 0) anchorY else 1 - anchorY
        val wanted = if (handle and 3 != 0) r - l else (b - t) * k
        val w = maxOf(minOf(wanted, maxW, maxH * k), MIN_FRAME)
        val h = w / k
        if (handle and 1 != 0) l = anchorX - w else r = anchorX + w
        if (handle and 4 != 0) t = anchorY - h else b = anchorY + h
    }
    return start.copy(x = l, y = t, w = r - l, h = b - t)
}

/** Recadrer et redresser, au doigt. L'original n'est jamais modifié. */
@Composable
fun CropScreen(model: Model, source: File?, initial: Crop, done: (Crop?) -> Unit) {
    val bitmap = remember(source) { source?.let(::upright) }
    var crop by remember { mutableStateOf(initial) }
    var ratio by remember { mutableStateOf<Float?>(null) }
    var vertical by remember { mutableStateOf(false) }
    var canvas by remember { mutableStateOf(IntSize.Zero) }

    fun natural() = bitmap?.let { oriented(it.width.toFloat(), it.height.toFloat(), crop) } ?: Size(3f, 2f)
    fun aspect() = natural().let { it.width / it.height }

    /** La place de l'image dans le dessin, avec de la marge pour les poignées. */
    fun placed(margin: Float): Rect {
        val size = natural()
        val k = min((canvas.width - 2 * margin) / size.width, (canvas.height - 2 * margin) / size.height)
        val w = size.width * k
        val h = size.height * k
        val left = (canvas.width - w) / 2
        val top = (canvas.height - h) / 2
        return Rect(left, top, left + w, top + h)
    }

    fun choose(value: Float) {
        ratio = value
        crop = framed(crop, value, aspect())
    }

    fun turn(by: Int) {
        ratio = null
        crop = crop.whole().copy(quarters = (crop.quarters + by) % 4)
    }

    Column(Modifier.fillMaxSize()) {
        Canvas(
            Modifier.fillMaxWidth().weight(1f).onSizeChanged { canvas = it }.pointerInput(bitmap) {
                awaitEachGesture {
                    val down = awaitFirstDown()
                    val shown = placed(20.dp.toPx())
                    val start = crop
                    val left = shown.left + start.x * shown.width
                    val top = shown.top + start.y * shown.height
                    val right = left + start.w * shown.width
                    val bottom = top + start.h * shown.height
                    val handles = listOf(
                        5 to Offset(left, top), 6 to Offset(right, top), 10 to Offset(right, bottom), 9 to Offset(left, bottom),
                        4 to Offset((left + right) / 2, top), 2 to Offset(right, (top + bottom) / 2),
                        8 to Offset((left + right) / 2, bottom), 1 to Offset(left, (top + bottom) / 2),
                    )
                    val near = handles.minBy { (it.second - down.position).getDistance() }
                    val handle = when {
                        (near.second - down.position).getDistance() < 32.dp.toPx() -> near.first
                        Rect(left, top, right, bottom).contains(down.position) -> 0
                        else -> return@awaitEachGesture
                    }
                    down.consume()
                    var moved = Offset.Zero
                    drag(down.id) { change ->
                        moved += change.positionChange()
                        change.consume()
                        crop = resized(start, handle, moved.x / shown.width, moved.y / shown.height, ratio, aspect())
                    }
                }
            },
        ) {
            val picture = bitmap ?: return@Canvas
            val shown = placed(20.dp.toPx())
            val turned = crop.quarters % 2 == 1
            // L'image entière tournée, puis redressée : seul son centre sans coin vide est montré.
            val full = if (turned) Size(picture.height.toFloat(), picture.width.toFloat()) else Size(picture.width.toFloat(), picture.height.toFloat())
            val scale = shown.width / (full.width * inscribed(full.width, full.height, crop.angle))
            val w = (picture.width * scale).roundToInt()
            val h = (picture.height * scale).roundToInt()
            clipRect(shown.left, shown.top, shown.right, shown.bottom) {
                withTransform({
                    translate(shown.center.x, shown.center.y)
                    rotate(crop.angle + 90f * crop.quarters, Offset.Zero)
                }) {
                    drawImage(picture, dstOffset = IntOffset(-w / 2, -h / 2), dstSize = IntSize(w, h))
                }
            }

            val left = shown.left + crop.x * shown.width
            val top = shown.top + crop.y * shown.height
            val width = crop.w * shown.width
            val height = crop.h * shown.height
            val right = left + width
            val bottom = top + height
            val shade = Color(0xA0000000)
            drawRect(shade, shown.topLeft, Size(shown.width, top - shown.top))
            drawRect(shade, Offset(shown.left, bottom), Size(shown.width, shown.bottom - bottom))
            drawRect(shade, Offset(shown.left, top), Size(left - shown.left, height))
            drawRect(shade, Offset(right, top), Size(shown.right - right, height))
            drawRect(Color.White, Offset(left, top), Size(width, height), style = Stroke(1.5.dp.toPx()))
            for (i in 1..2) {
                val thin = Color(0x60FFFFFF)
                drawLine(thin, Offset(left + width * i / 3, top), Offset(left + width * i / 3, bottom))
                drawLine(thin, Offset(left, top + height * i / 3), Offset(right, top + height * i / 3))
            }
            val arm = min(22.dp.toPx(), min(width, height) / 3)
            val thick = 4.dp.toPx()
            for ((corner, dx, dy) in listOf(Triple(Offset(left, top), 1, 1), Triple(Offset(right, top), -1, 1), Triple(Offset(left, bottom), 1, -1), Triple(Offset(right, bottom), -1, -1))) {
                drawLine(Color.White, corner, corner + Offset(arm * dx, 0f), thick, StrokeCap.Round)
                drawLine(Color.White, corner, corner + Offset(0f, arm * dy), thick, StrokeCap.Round)
            }
        }

        Row(Modifier.horizontalScroll(rememberScrollState()).padding(horizontal = 12.dp), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            FilterChip(ratio == null, { ratio = null }, { Text(model.tr("Free", "Libre")) })
            FilterChip(ratio?.let { abs(it - aspect()) < 0.001f } == true, { choose(aspect()) }, { Text(model.tr("Original", "Original")) })
            RATIOS.forEach { (name, value) ->
                val chosen = ratio?.let { abs(it - value) < 0.001f || abs(it - 1 / value) < 0.001f } == true
                FilterChip(chosen, { choose(if (vertical) 1 / value else value) }, { Text(name) })
            }
        }
        Row(Modifier.horizontalScroll(rememberScrollState()).padding(horizontal = 12.dp), horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically) {
            FilterChip(vertical, {
                vertical = !vertical
                ratio?.let { choose(1 / it) }
            }, { Text("Vertical") })
            IconButton(onClick = { turn(3) }) { Icon(painterResource(R.drawable.rotate), model.tr("Turn left", "Tourner à gauche"), Modifier.graphicsLayer(scaleX = -1f)) }
            IconButton(onClick = { turn(1) }) { Icon(painterResource(R.drawable.rotate), model.tr("Turn right", "Tourner à droite")) }
            TextButton(onClick = { crop = Crop(); ratio = null }) { Text(model.tr("Reset", "Réinitialiser")) }
        }
        Column(Modifier.padding(horizontal = 16.dp)) {
            val result = natural().let {
                // Ramené à la taille des images de l'appareil.
                val scale = model.fullWidth / maxOf(bitmap?.width ?: 1, bitmap?.height ?: 1).toFloat()
                (it.width * crop.w * scale).roundToInt() to (it.height * crop.h * scale).roundToInt()
            }
            val warning = if (min(result.first, result.second) < 1000) model.tr(" · small picture", " · petite image") else ""
            Text(
                model.tr("Straighten", "Redresser") + " %.1f° · %d × %d pixels".format(crop.angle, result.first, result.second) + warning,
                style = MaterialTheme.typography.bodySmall,
            )
            Slider(crop.angle, { angle ->
                crop = crop.copy(angle = (angle * 10).roundToInt() / 10f)
                ratio?.let { choose(it) }
            }, valueRange = -45f..45f)
        }
        Row(Modifier.fillMaxWidth().padding(start = 12.dp, end = 12.dp, bottom = 8.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            TextButton(onClick = { done(null) }, Modifier.weight(1f)) { Text(model.tr("Cancel", "Annuler")) }
            Button(onClick = { done(crop) }, Modifier.weight(1f), enabled = bitmap != null) { Text(model.tr("Apply", "Valider")) }
        }
    }
}
