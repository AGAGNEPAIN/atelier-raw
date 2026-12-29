package app.xrawlab

import androidx.compose.ui.graphics.asAndroidBitmap
import java.io.File
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject

// Les calques de chaque photo, les sujets trouvés et les images composées.

fun Model.layers(photo: Photo): List<Layer> = layered[photo.uri.toString()].orEmpty()

/** Gardés d'un lancement à l'autre, comme les recadrages. */
fun Model.chooseLayers(photo: Photo, layers: List<Layer>) {
    if (layers.isEmpty()) layered.remove(photo.uri.toString()) else layered[photo.uri.toString()] = layers
    val saved = JSONObject()
    layered.forEach { (uri, value) -> saved.put(uri, value.json()) }
    settings.edit().putString("layers", saved.toString()).apply()
}

/** Les sujets de la photo, cherchés une fois sur l'image de prise de vue. */
suspend fun Model.findSubjects(photo: Photo): Found = detecting.withLock {
    val key = photo.uri.toString()
    subjects[key]?.takeIf { found -> found.error == null && found.masks.all { it.file.exists() } }?.let { return it }
    val found = try {
        val shot = picture(photo, 1600)
        val bitmap = withContext(Dispatchers.Default) { shot?.let(::upright)?.asAndroidBitmap() }
            ?: throw RuntimeException(tr("The photo can't be read", "La photo est illisible"))
        val masks = segment(context, bitmap).mapIndexed { i, bytes ->
            val file = File(context.cacheDir, "subject-${key.hashCode()}-${photo.size}-$i.gray")
            withContext(Dispatchers.IO) { file.writeBytes(bytes) }
            Mask(file, bitmap.width, bitmap.height)
        }
        Found(masks)
    } catch (e: Exception) {
        Found(emptyList(), e.message ?: e.javaClass.simpleName)
    }
    subjects[key] = found
    found
}

/** `picture` avec ses calques, écrite dans `out`. `red` : le calque montré en rouge. */
internal fun compose(picture: File, out: File, edge: Int, look: Look?, layers: List<Layer>, masks: List<Mask>, red: Int = -1) {
    Core.ask("layers") {
        put("picture", picture.absolutePath)
        put("out", out.absolutePath)
        put("edge", edge)
        look?.let {
            put("shot", it.shot)
            put("from", it.from)
            put("to", it.to)
        }
        put("layers", layers.json())
        put("subjects", JSONArray(masks.map { it.json() }))
        put("red", red)
    }
}

/** La même, gardée pour l'affichage tant que rien ne change. */
suspend fun Model.dressed(picture: File, look: Look?, layers: List<Layer>, masks: List<Mask>): File? = withContext(thumbnails) {
    val what = "${picture.absolutePath}|${picture.lastModified()}|${look?.from}|${look?.to}|${layers.json()}|$masks"
    val out = File(context.cacheDir, "layers-${what.hashCode()}.jpg")
    if (!out.exists()) {
        runCatching {
            val part = File.createTempFile("part", ".jpg", context.cacheDir)
            try {
                compose(picture, part, 1920, look, layers, masks)
                part.renameTo(out)
            } finally {
                part.delete()
            }
        }
    }
    out.takeIf { it.exists() }
}
