package app.xrawlab

import java.io.DataInputStream
import java.io.File
import java.nio.ByteBuffer
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject

// Les images à l'écran : aperçus, recadrages, estimations de poids.

fun Model.crop(photo: Photo) = crops[photo.uri.toString()]

fun Model.chooseCrop(photo: Photo, crop: Crop) {
    if (crop.untouched) crops.remove(photo.uri.toString()) else crops[photo.uri.toString()] = crop
    val saved = JSONObject()
    crops.forEach { (uri, value) -> saved.put(uri, value.json()) }
    settings.edit().putString("crops", saved.toString()).apply()
}

/** `picture` recadrée, pour l'affichage ; le même calcul que pour le JPEG enregistré. */
suspend fun Model.cut(picture: File, crop: Crop): File? = withContext(thumbnails) {
    val out = File(context.cacheDir, "cut-${"${picture.absolutePath}|${picture.lastModified()}|$crop".hashCode()}.jpg")
    if (!out.exists()) {
        runCatching {
            val part = File.createTempFile("part", ".jpg", context.cacheDir)
            try {
                Core.ask("crop") {
                    put("picture", picture.absolutePath)
                    put("edit", crop.json())
                    put("out", part.absolutePath)
                }
                part.renameTo(out)
            } finally {
                part.delete()
            }
        }
    }
    out.takeIf { it.exists() }
}

/** À partir de l'aperçu développé s'il existe, sinon de l'image de prise de vue. */
suspend fun Model.estimate(photo: Photo, recipe: JSONObject, formats: List<JSONObject>): List<Weight>? {
    val developed = previews[key(photo, recipe)]
    val crop = crop(photo)
    return withContext(thumbnails) {
        runCatching {
            val head = File.createTempFile("head", ".raf", context.cacheDir)
            try {
                val sample = developed ?: head.also { copyEmbedded(photo, it) }
                val found = Core.ask("estimate") {
                    put("sample", sample.absolutePath)
                    put("width", fullWidth)
                    put("height", fullHeight)
                    put("formats", JSONArray(formats))
                    crop?.let { put("edit", it.json()) }
                } as JSONArray
                found.objects().map { Weight(it.getLong("bytes"), it.getInt("width"), it.getInt("height")) }
            } finally {
                head.delete()
            }
        }.getOrNull()
    }
}

/** La photo telle que prise, réduite à `edge` pixels. */
suspend fun Model.picture(photo: Photo, edge: Int): File? = withContext(thumbnails) {
    val out = File(context.cacheDir, "shot-${photo.uri.toString().hashCode()}-${photo.size}-$edge.jpg")
    if (!out.exists()) {
        runCatching {
            // Seul le début du RAF est lu : c'est là qu'est l'image intégrée.
            val head = File.createTempFile("head", ".raf", context.cacheDir)
            val part = File.createTempFile("shot", ".jpg", context.cacheDir)
            try {
                copyEmbedded(photo, head)
                Core.ask("preview") {
                    put("raf", head.absolutePath)
                    put("edge", edge)
                    put("out", part.absolutePath)
                }
                part.renameTo(out)
            } finally {
                head.delete()
                part.delete()
            }
        }
    }
    out.takeIf { it.exists() }
}

suspend fun Model.shot(photo: Photo): Shot? = withContext(thumbnails) {
    runCatching {
        val head = File.createTempFile("head", ".raf", context.cacheDir)
        try {
            copyEmbedded(photo, head)
            val found = Core.ask("shot") { put("raf", head.absolutePath) } as JSONObject
            val match = found.optJSONObject("match")
            val differences = match?.getJSONArray("differences")
            Shot(
                found.optString("exposure"),
                found.optString("date"),
                found.getJSONObject("recipe"),
                found.optString("summary"),
                match?.getString("name"),
                match?.getString("source").orEmpty(),
                differences?.let { list -> (0 until list.length()).joinToString { list.getString(it) } }.orEmpty(),
            )
        } finally {
            head.delete()
        }
    }.getOrNull()
}

internal fun Model.copyEmbedded(photo: Photo, into: File) {
    storage.open(photo.uri).use { stream ->
        val input = DataInputStream(stream)
        val head = ByteArray(92)
        input.readFully(head)
        val fields = ByteBuffer.wrap(head)
        val end = (fields.getInt(84).toLong() and 0xFFFFFFFF) + (fields.getInt(88).toLong() and 0xFFFFFFFF)
        require(end in 92L..(128L shl 20))
        into.outputStream().use { out ->
            out.write(head)
            val buffer = ByteArray(64 * 1024)
            var left = end - head.size
            while (left > 0) {
                val got = input.read(buffer, 0, minOf(left, buffer.size.toLong()).toInt())
                if (got < 0) break
                out.write(buffer, 0, got)
                left -= got
            }
        }
    }
}
