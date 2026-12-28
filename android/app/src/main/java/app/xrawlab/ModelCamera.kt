package app.xrawlab

import android.app.PendingIntent
import android.content.Intent
import androidx.lifecycle.viewModelScope
import java.io.File
import kotlinx.coroutines.launch
import org.json.JSONArray
import org.json.JSONObject

// La connexion à l'appareil, ses réglages C1–C7 et sa carte.

fun Model.connect() {
    val device = UsbPipe.camera(usb) ?: return disconnect()
    if (!usb.hasPermission(device)) {
        // Une seule demande par branchement : un refus ne la relance pas en boucle.
        if (!asked) {
            asked = true
            val answer = PendingIntent.getBroadcast(context, 0, Intent(PERMISSION).setPackage(context.packageName), PendingIntent.FLAG_MUTABLE)
            usb.requestPermission(device, answer)
        }
        return
    }
    task(tr("Connecting…", "Connexion…")) {
        fun attempt(): JSONObject {
            pipe?.close()
            pipe = UsbPipe.open(usb, device) ?: throw RuntimeException(tr("The camera can't be opened", "Impossible d'ouvrir l'appareil"))
            return Core.ask("connect", pipe) as JSONObject
        }
        val found = background {
            try {
                attempt()
            } catch (e: RuntimeException) {
                // L'appareil peut rater le premier échange juste après un branchement.
                Thread.sleep(700)
                attempt()
            }
        }
        camera = Camera(found.optString("model", "Fujifilm"), found.getBoolean("convert"))
        card.clear()
        previews.clear()
        notice = null
        if (camera?.convert == true) readSlots()
    }
}

internal fun Model.disconnect() {
    if (UsbPipe.camera(usb) != null) return
    asked = false
    viewModelScope.launch {
        background {
            pipe?.close()
            pipe = null
        }
        camera = null
        card.clear()
    }
}

internal suspend fun Model.readSlots() {
    fill(slots, background { Core.ask("slots", pipe) as JSONArray })
}

fun Model.refreshSlots() = task(tr("Reading recipes…", "Lecture des recettes…")) { readSlots() }

fun Model.send(slot: Int, recipe: JSONObject) = task(tr("Writing to C$slot…", "Écriture dans C$slot…")) {
    val answer = background {
        Core.ask("write_slot", pipe) {
            put("slot", slot)
            put("recipe", recipe)
        } as JSONObject
    }
    readSlots()
    val missing = answer.getJSONArray("missing")
    val without = (0 until missing.length()).joinToString { missing.getString(it) }
    notice = Notice(tr("Written to C$slot", "Écrite dans C$slot") + if (without.isEmpty()) "" else tr(", without: $without", ", sans : $without"))
}

/** La recette à la position `from` prend la place `to`, les autres se décalent. */
fun Model.moveSlot(from: Int, to: Int) {
    if (busy != null || from == to) return
    val before = slots.toList()
    val order = before.toMutableList().apply { add(to, removeAt(from)) }
    task(tr("Moving the recipes…", "Déplacement des recettes…")) {
        // Affiché tout de suite ; l'appareil est relu après l'écriture.
        slots.clear()
        slots.addAll(order.mapIndexed { i, saved -> saved.copy(slot = i + 1) })
        try {
            background { Core.ask("reorder_slots", pipe) { put("order", JSONArray(order.map { it.slot })) } }
            notice = Notice(tr("Camera recipes reordered", "Recettes de l'appareil reclassées"))
        } finally {
            readSlots()
        }
    }
}

fun Model.restore(slot: Int) = task(tr("Restoring C$slot…", "Rétablissement de C$slot…")) {
    background { Core.ask("restore_slot", pipe) { put("slot", slot) } }
    readSlots()
    notice = Notice(tr("Previous C$slot setting restored", "Ancien réglage de C$slot rétabli"))
}

fun Model.listCard() = task(tr("Reading the card…", "Lecture de la carte…")) {
    val found = background { Core.ask("list_card", pipe) as JSONArray }
    card.clear()
    card.addAll(found.objects().map { CardPhoto(it.getLong("id"), it.getString("name"), it.getLong("size"), it.getInt("width"), it.getInt("height")) })
    if (card.isEmpty()) notice = Notice(tr("No photo on the card", "Aucune photo sur la carte"))
}

fun Model.copied(photo: CardPhoto) = (if (photo.isRaw) raws else jpegs).any { it.name == photo.name && it.size == photo.size }

private fun JSONObject.describe(photo: CardPhoto) {
    put("id", photo.id)
    put("name", photo.name)
    put("size", photo.size)
    put("width", photo.width)
    put("height", photo.height)
}

suspend fun Model.thumbnail(photo: CardPhoto): File? {
    val out = File(context.cacheDir, "card-${photo.id}-${photo.size}.jpg")
    return background {
        if (!out.exists()) {
            runCatching {
                Core.ask("thumbnail", pipe) {
                    describe(photo)
                    put("out", out.absolutePath)
                }
            }
        }
        out.takeIf { it.exists() }
    }
}

fun Model.import(chosen: List<CardPhoto>, done: () -> Unit) = task(tr("Copying…", "Copie…")) {
    chosen.forEachIndexed { i, photo ->
        busy = tr("Copying ${i + 1} of ${chosen.size}…", "Copie ${i + 1} sur ${chosen.size}…")
        background {
            val folder = File(context.cacheDir, "import")
            folder.deleteRecursively()
            val answer = Core.ask("import", pipe) {
                describe(photo)
                put("folder", folder.absolutePath)
            } as JSONObject
            val file = File(answer.getString("path"))
            storage.save(if (photo.isRaw) Kind.RAW else Kind.JPEG, file, photo.name)
            file.delete()
        }
        refresh()
    }
    notice = Notice(tr("${chosen.size} photo(s) copied to $rawFolder", "${chosen.size} photo(s) copiée(s) dans $rawFolder"))
    done()
}
