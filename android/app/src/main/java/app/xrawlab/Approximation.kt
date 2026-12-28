package app.xrawlab

import android.graphics.Bitmap
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.graphics.asImageBitmap
import java.io.File
import kotlin.math.roundToInt
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.conflate
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject

/** Courbes rouge, verte et bleue puis saturation : le calcul vient du cœur Rust. */
class Curves(val red: IntArray, val green: IntArray, val blue: IntArray, val saturation: Float)

/** L'image à montrer en attendant l'appareil : `base` nul pour la prise de vue. */
class Approximation(val base: File?, val curves: Curves?)

private fun JSONArray.ints() = IntArray(length()) { getInt(it) }

private fun ask(shot: JSONObject, from: JSONObject, to: JSONObject) = Core.ask("look") {
    put("shot", shot)
    put("from", from)
    put("to", to)
} as JSONObject

/**
 * Part du dernier rendu de la photo s'il a la même simulation, sinon de l'image
 * de prise de vue.
 */
fun approximation(last: Pair<File, JSONObject>?, shot: JSONObject?, to: JSONObject): Approximation? = runCatching {
    val camera = shot ?: JSONObject()
    var base: File? = null
    var answer = last?.let { ask(camera, it.second, to) }
    if (answer?.getBoolean("same_film") == true) base = last?.first else answer = ask(camera, JSONObject().put("name", ""), to)
    val curves = answer?.optJSONObject("look")?.let {
        Curves(it.getJSONArray("r").ints(), it.getJSONArray("g").ints(), it.getJSONArray("b").ints(), it.getDouble("saturation").toFloat())
    }
    Approximation(base, curves)
}.getOrNull()

private fun Bitmap.retouched(curves: Curves): Bitmap {
    val pixels = IntArray(width * height)
    getPixels(pixels, 0, width, 0, 0, width, height)
    val saturation = curves.saturation
    for (i in pixels.indices) {
        val p = pixels[i]
        var r = curves.red[p shr 16 and 0xFF]
        var g = curves.green[p shr 8 and 0xFF]
        var b = curves.blue[p and 0xFF]
        if (saturation != 1f) {
            val grey = 0.299f * r + 0.587f * g + 0.114f * b
            r = (grey + (r - grey) * saturation).roundToInt().coerceIn(0, 255)
            g = (grey + (g - grey) * saturation).roundToInt().coerceIn(0, 255)
            b = (grey + (b - grey) * saturation).roundToInt().coerceIn(0, 255)
        }
        pixels[i] = -0x1000000 or (r shl 16) or (g shl 8) or b
    }
    return Bitmap.createBitmap(pixels, width, height, Bitmap.Config.ARGB_8888)
}

/** `picture` retouchée au fil du curseur, en petit pour suivre le doigt. */
@Composable
fun retouched(picture: File?, curves: Curves?): ImageBitmap? {
    val small by produceState<Bitmap?>(null, picture) {
        value = withContext(Dispatchers.Default) {
            picture?.let(::upright)?.asAndroidBitmap()?.let {
                val k = minOf(1f, 1200f / maxOf(it.width, it.height))
                Bitmap.createScaledBitmap(it, (it.width * k).roundToInt(), (it.height * k).roundToInt(), true)
            }
        }
    }
    var result by remember { mutableStateOf<ImageBitmap?>(null) }
    val wanted by rememberUpdatedState(curves)
    LaunchedEffect(small) {
        // Seul le dernier réglage compte : ceux dépassés pendant un calcul sont sautés.
        snapshotFlow { wanted }.conflate().collect { next ->
            result = small?.let { image -> next?.let { withContext(Dispatchers.Default) { image.retouched(it).asImageBitmap() } } }
        }
    }
    return result.takeIf { curves != null }
}
