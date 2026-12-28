package app.xrawlab

import android.net.Uri
import android.provider.OpenableColumns
import java.io.File
import org.json.JSONArray
import org.json.JSONObject

// Les dossiers du téléphone et « Mes recettes ».

/** `index` : la recette remplacée, ou -1 pour en ajouter une. */
fun Model.keep(recipe: JSONObject, index: Int) = saveLibrary(
    library.map { it.recipe }.toMutableList().also { if (index in it.indices) it[index] = recipe else it.add(recipe) },
)

fun Model.delete(index: Int) = saveLibrary(library.map { it.recipe }.filterIndexed { i, _ -> i != index })

internal fun Model.saveLibrary(recipes: List<JSONObject>) {
    try {
        fill(library, Core.ask("save_library") { put("recipes", JSONArray(recipes)) } as JSONArray)
        notice = Notice(tr("My recipes saved", "Mes recettes enregistrées"))
    } catch (e: Exception) {
        notice = Notice(e.message.orEmpty())
    }
}

suspend fun Model.refresh() {
    try {
        val (raw, jpeg) = files { storage.list(Kind.RAW) to storage.list(Kind.JPEG) }
        raws.clear()
        raws.addAll(raw)
        jpegs.clear()
        jpegs.addAll(jpeg)
    } catch (e: Exception) {
        notice = Notice(tr("A folder can't be read. Choose it again in Settings.", "Un dossier est illisible. Choisissez-le à nouveau dans Réglages."))
    }
}

fun Model.developed(photo: Photo) = jpegs.any { it.stem == photo.stem || it.stem.startsWith("${photo.stem} ") }

/** La première version gardait les RAF dans un espace invisible : ils en sortent. */
internal fun Model.adoptPrivateCopies() {
    val old = File(context.filesDir, "raws").listFiles().orEmpty().filter { it.isFile && it.name.endsWith(".raf", true) }
    task(tr("Reading your photos…", "Lecture des photos…")) {
        refresh()
        if (old.isEmpty()) return@task
        for (file in old) {
            files {
                // La copie privée n'est retirée qu'une fois l'autre entière.
                val there = storage.list(Kind.RAW).any { it.name == file.name && it.size == file.length() }
                if (there || storage.size(storage.save(Kind.RAW, file, file.name)) == file.length()) file.delete()
            }
        }
        refresh()
        notice = Notice(tr("Your RAW files are now in $rawFolder", "Vos RAF sont maintenant dans $rawFolder"))
    }
}

fun Model.chooseFolder(kind: Kind, tree: Uri?, move: Boolean) = task(tr("Changing folder…", "Changement de dossier…")) {
    var left = 0
    files {
        val before = storage.list(kind)
        val old = storage.tree(kind)
        storage.use(kind, tree)
        if (move && old != tree) {
            val temporary = File(context.cacheDir, "move")
            for (photo in before) {
                storage.open(photo.uri).use { input -> temporary.outputStream().use { input.copyTo(it) } }
                // L'original n'est retiré qu'une fois la copie entière.
                if (storage.size(storage.save(kind, temporary, photo.name)) == photo.size) storage.delete(photo.uri) else left++
            }
            temporary.delete()
        }
    }
    rawFolder = storage.label(Kind.RAW)
    jpegFolder = storage.label(Kind.JPEG)
    refresh()
    if (left > 0) notice = Notice(tr("$left file(s) stayed in the old folder", "$left fichier(s) sont restés dans l'ancien dossier"))
}

/** Des RAF déjà présents sur le téléphone, copiés dans le dossier. */
fun Model.add(chosen: List<Uri>) = task(tr("Adding photos…", "Ajout des photos…")) {
    var added = 0
    files {
        val temporary = File(context.cacheDir, "add")
        for (uri in chosen) {
            val name = context.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use {
                if (it.moveToFirst()) it.getString(0) else null
            } ?: continue
            if (!name.endsWith(".raf", ignoreCase = true)) continue
            storage.open(uri).use { input -> temporary.outputStream().use { input.copyTo(it) } }
            storage.save(Kind.RAW, temporary, name)
            added++
        }
        temporary.delete()
    }
    refresh()
    notice = Notice(
        if (added == 0) tr("No RAF file among those chosen", "Aucun fichier RAF parmi ceux choisis")
        else tr("$added photo(s) added to $rawFolder", "$added photo(s) ajoutée(s) dans $rawFolder"),
    )
}

fun Model.remove(photos: List<Photo>) = task(tr("Deleting…", "Suppression…")) {
    files { photos.forEach { storage.delete(it.uri) } }
    refresh()
}
