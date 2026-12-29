package app.xrawlab

import android.net.Uri
import java.io.File
import org.json.JSONArray
import org.json.JSONObject

// Le développement par l'appareil : aperçus et JPEG.

/** Le RAF entier, recopié à part pour le code Rust. Sur le fil de l'appareil. */
internal fun Model.whole(photo: Photo): File {
    val folder = File(context.cacheDir, "work/${photo.uri.toString().hashCode()}-${photo.size}")
    val file = File(folder, File(photo.name).name)
    if (file.length() != photo.size) {
        File(context.cacheDir, "work").deleteRecursively()
        folder.mkdirs()
        storage.open(photo.uri).use { input -> file.outputStream().use { input.copyTo(it) } }
    }
    return file
}

internal fun Model.develop(photo: Photo, recipe: JSONObject, full: Boolean, out: File, format: JSONObject? = null, masks: List<Mask> = emptyList()) {
    val size = Core.ask("develop", pipe) {
        put("raf", whole(photo).absolutePath)
        put("recipe", recipe)
        put("full", full)
        // Recadrage et calques ne concernent que le JPEG enregistré : l'écran les
        // pose lui-même sur l'aperçu.
        format?.let {
            put("output", it)
            crop(photo)?.let { crop -> put("edit", crop.json()) }
            put("layers", layers(photo).json())
            put("subjects", JSONArray(masks.map { mask -> mask.json() }))
        }
        put("out", out.absolutePath)
    } as? JSONObject
    if (full && size != null) {
        val (a, b) = size.getInt("width") to size.getInt("height")
        settings.edit().putInt("fullWidth", maxOf(a, b)).putInt("fullHeight", minOf(a, b)).apply()
    }
}

fun Model.key(photo: Photo, recipe: JSONObject) = "${photo.uri}|$recipe"

/** Le rendu de l'appareil en petit, pour juger d'une recette ; gardé dans `previews`. */
fun Model.tryOn(photo: Photo, recipe: JSONObject) {
    val key = key(photo, recipe)
    wanted = key
    previews[key]?.let {
        latest[photo.uri.toString()] = it to recipe
        return
    }
    task(tr("The camera is developing…", "L'appareil développe…")) {
        val out = File(context.cacheDir, "developed-${System.nanoTime()}.jpg")
        val done = background {
            if (wanted != key) return@background false
            develop(photo, recipe, false, out)
            true
        }
        if (done) {
            previews[key] = out
            latest[photo.uri.toString()] = out to recipe
        }
    }
}

internal fun Model.jpegName(photo: Photo, recipe: JSONObject): String {
    val name = recipe.optString("name").replace(Regex("[\\\\/:*?\"<>|]"), " ").trim()
    return if (nameWithRecipe && name.isNotEmpty()) "${photo.stem} - $name.jpg" else "${photo.stem}.jpg"
}

/** Développe en pleine qualité et range les JPEG dans leur dossier. */
fun Model.export(chosen: List<Photo>, recipe: JSONObject) = task(tr("Developing…", "Développement…")) {
    var last: Uri? = null
    var bytes = 0L
    val format = format()
    chosen.forEachIndexed { i, photo ->
        busy = tr("Developing ${i + 1} of ${chosen.size}…", "Développement ${i + 1} sur ${chosen.size}…")
        // Les sujets sont cherchés avant de développer : sans eux, pas de fichier.
        val found = if (layers(photo).wantsSubjects()) findSubjects(photo) else Found(emptyList())
        found.error?.let { throw RuntimeException(it) }
        last = background {
            val out = File(context.cacheDir, "export.jpg")
            develop(photo, recipe, true, out, format, found.masks)
            bytes += out.length()
            storage.save(Kind.JPEG, out, jpegName(photo, recipe)).also { out.delete() }
        }
        refresh()
    }
    val weight = "%.1f".format(bytes / 1_000_000.0)
    notice = Notice(tr("${chosen.size} JPEG ($weight MB) saved in $jpegFolder", "${chosen.size} JPEG ($weight Mo) enregistré(s) dans $jpegFolder"), last)
}
