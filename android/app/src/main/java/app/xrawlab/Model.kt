package app.xrawlab

import android.app.Application
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.hardware.usb.UsbManager
import android.net.Uri
import android.provider.OpenableColumns
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.core.content.ContextCompat
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import java.io.DataInputStream
import java.io.File
import java.nio.ByteBuffer
import java.util.concurrent.Executors
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.asCoroutineDispatcher
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject

private const val PERMISSION = "app.xrawlab.USB"

data class Saved(val slot: Int, val summary: String, val recipe: JSONObject)

data class CardPhoto(val id: Long, val name: String, val size: Long, val width: Int, val height: Int) {
    val isRaw get() = name.endsWith(".raf", ignoreCase = true)
}

/** `convert` : mode « conversion RAW » ; sinon l'appareil est un lecteur de carte. */
data class Camera(val model: String, val convert: Boolean)

/** La prise de vue d'un RAF ; `name` : la recette connue la plus proche. */
data class Shot(
    val exposure: String,
    val date: String,
    val recipe: JSONObject,
    val summary: String,
    val name: String?,
    val source: String,
    val differences: String,
) {
    val exact get() = name != null && differences.isEmpty()
}

/** Ce que pèsera et mesurera un JPEG, à peu près. */
data class Weight(val bytes: Long, val width: Int, val height: Int)

/** Un message en bas de l'écran ; `view` : l'image à ouvrir. */
data class Notice(val text: String, val view: Uri? = null)

fun JSONArray?.objects(): List<JSONObject> = if (this == null) emptyList() else (0 until length()).map { getJSONObject(it) }

class Model(app: Application) : AndroidViewModel(app) {
    private val context: Context get() = getApplication()
    private val usb = context.getSystemService(UsbManager::class.java)
    private val settings = context.getSharedPreferences("settings", Context.MODE_PRIVATE)
    private val storage = Storage(context)

    /** Un seul fil : l'appareil ne sait faire qu'une chose à la fois. */
    private val worker = Executors.newSingleThreadExecutor().asCoroutineDispatcher()
    private val thumbnails = Dispatchers.IO.limitedParallelism(2)
    private var pipe: UsbPipe? = null
    private var asked = false
    private var running = 0

    /** Le dernier aperçu demandé : les précédents encore en attente sont abandonnés. */
    @Volatile
    private var wanted = ""

    var french by mutableStateOf(settings.getBoolean("french", false))
        private set
    var choices by mutableStateOf(JSONObject())
        private set
    var camera by mutableStateOf<Camera?>(null)
        private set
    var busy by mutableStateOf<String?>(null)
        private set
    var notice by mutableStateOf<Notice?>(null)
    var nameWithRecipe by mutableStateOf(settings.getBoolean("nameWithRecipe", true))
        private set
    var rawFolder by mutableStateOf(storage.label(Kind.RAW))
        private set
    var jpegFolder by mutableStateOf(storage.label(Kind.JPEG))
        private set
    var output by mutableStateOf(settings.getString("output", null)?.let(::JSONObject))
        private set
    val slots = mutableStateListOf<Saved>()
    val library = mutableStateListOf<Saved>()
    val card = mutableStateListOf<CardPhoto>()
    val raws = mutableStateListOf<Photo>()
    val jpegs = mutableStateListOf<Photo>()
    val previews = mutableStateMapOf<String, File>()

    /** Les recadrages, par photo ; gardés d'un lancement à l'autre. */
    private val crops = mutableStateMapOf<String, Crop>().apply {
        runCatching {
            val saved = JSONObject(settings.getString("crops", "{}")!!)
            saved.keys().forEach { put(it, Crop.from(saved.getJSONObject(it))) }
        }
    }

    fun crop(photo: Photo) = crops[photo.uri.toString()]

    fun chooseCrop(photo: Photo, crop: Crop) {
        if (crop.untouched) crops.remove(photo.uri.toString()) else crops[photo.uri.toString()] = crop
        val saved = JSONObject()
        crops.forEach { (uri, value) -> saved.put(uri, value.json()) }
        settings.edit().putString("crops", saved.toString()).apply()
    }

    /** `picture` recadrée, pour l'affichage ; le même calcul que pour le JPEG enregistré. */
    suspend fun cut(picture: File, crop: Crop): File? = withContext(thumbnails) {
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

    fun tr(en: String, fr: String) = if (french) fr else en

    private val receiver = object : BroadcastReceiver() {
        override fun onReceive(c: Context, intent: Intent) {
            if (intent.action == UsbManager.ACTION_USB_DEVICE_DETACHED) disconnect() else connect()
        }
    }

    init {
        val filter = IntentFilter(PERMISSION).apply { addAction(UsbManager.ACTION_USB_DEVICE_DETACHED) }
        ContextCompat.registerReceiver(context, receiver, filter, ContextCompat.RECEIVER_NOT_EXPORTED)
        context.cacheDir.listFiles()?.forEach { if (it.name.startsWith("developed-")) it.delete() }
        start()
        adoptPrivateCopies()
        connect()
    }

    override fun onCleared() {
        context.unregisterReceiver(receiver)
        pipe?.close()
        worker.close()
    }

    private fun start() {
        choices = Core.ask("init") {
            put("dir", context.filesDir.absolutePath)
            put("french", french)
        } as JSONObject
        fill(library, Core.ask("library") as JSONArray)
        fill(slots, Core.ask("known_slots") as JSONArray)
    }

    private fun fill(list: MutableList<Saved>, values: JSONArray) {
        list.clear()
        list.addAll(values.objects().map { Saved(it.optInt("slot"), it.getString("summary"), it.getJSONObject("recipe")) })
    }

    fun chooseFrench(value: Boolean) {
        french = value
        settings.edit().putBoolean("french", value).apply()
        notice = null
        start()
    }

    fun chooseNameWithRecipe(value: Boolean) {
        nameWithRecipe = value
        settings.edit().putBoolean("nameWithRecipe", value).apply()
    }

    /** Les formats proposés : nom et réglages ; le premier garde le fichier de l'appareil. */
    fun presets(): List<Pair<String, JSONObject>> {
        val list = choices.getJSONArray("presets")
        return (0 until list.length()).map { list.getJSONArray(it).getString(0) to list.getJSONArray(it).getJSONObject(1) }
    }

    fun format(): JSONObject = output ?: presets().first().second

    fun chooseOutput(value: JSONObject) {
        output = value
        settings.edit().putString("output", value.toString()).apply()
    }

    /** La taille des images de l'appareil : celle du dernier développement, sinon 26 Mpx. */
    val fullWidth get() = settings.getInt("fullWidth", 6240)
    val fullHeight get() = settings.getInt("fullHeight", 4160)

    /** À partir de l'aperçu développé s'il existe, sinon de l'image de prise de vue. */
    suspend fun estimate(photo: Photo, recipe: JSONObject, formats: List<JSONObject>): List<Weight>? {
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

    /** Une tâche longue, annoncée à l'écran ; une erreur devient un message. */
    private fun task(label: String, work: suspend () -> Unit) {
        viewModelScope.launch {
            running++
            busy = label
            try {
                work()
            } catch (e: Exception) {
                notice = Notice(e.message ?: e.javaClass.simpleName)
            } finally {
                if (--running == 0) busy = null
            }
        }
    }

    private suspend fun <T> background(work: () -> T): T = withContext(worker) { work() }

    private suspend fun <T> files(work: () -> T): T = withContext(Dispatchers.IO) { work() }

    // — L'appareil —

    fun connect() {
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

    private fun disconnect() {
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

    private suspend fun readSlots() {
        fill(slots, background { Core.ask("slots", pipe) as JSONArray })
    }

    fun refreshSlots() = task(tr("Reading recipes…", "Lecture des recettes…")) { readSlots() }

    // — Les recettes —

    fun send(slot: Int, recipe: JSONObject) = task(tr("Writing to C$slot…", "Écriture dans C$slot…")) {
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
    fun moveSlot(from: Int, to: Int) {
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

    fun restore(slot: Int) = task(tr("Restoring C$slot…", "Rétablissement de C$slot…")) {
        background { Core.ask("restore_slot", pipe) { put("slot", slot) } }
        readSlots()
        notice = Notice(tr("Previous C$slot setting restored", "Ancien réglage de C$slot rétabli"))
    }

    /** `index` : la recette remplacée, ou -1 pour en ajouter une. */
    fun keep(recipe: JSONObject, index: Int) = saveLibrary(
        library.map { it.recipe }.toMutableList().also { if (index in it.indices) it[index] = recipe else it.add(recipe) },
    )

    fun delete(index: Int) = saveLibrary(library.map { it.recipe }.filterIndexed { i, _ -> i != index })

    private fun saveLibrary(recipes: List<JSONObject>) {
        try {
            fill(library, Core.ask("save_library") { put("recipes", JSONArray(recipes)) } as JSONArray)
            notice = Notice(tr("My recipes saved", "Mes recettes enregistrées"))
        } catch (e: Exception) {
            notice = Notice(e.message.orEmpty())
        }
    }

    // — Les dossiers —

    suspend fun refresh() {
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

    fun developed(photo: Photo) = jpegs.any { it.stem == photo.stem || it.stem.startsWith("${photo.stem} ") }

    /** La première version gardait les RAF dans un espace invisible : ils en sortent. */
    private fun adoptPrivateCopies() {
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

    fun chooseFolder(kind: Kind, tree: Uri?, move: Boolean) = task(tr("Changing folder…", "Changement de dossier…")) {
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
    fun add(chosen: List<Uri>) = task(tr("Adding photos…", "Ajout des photos…")) {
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

    fun remove(photos: List<Photo>) = task(tr("Deleting…", "Suppression…")) {
        files { photos.forEach { storage.delete(it.uri) } }
        refresh()
    }

    // — La carte —

    fun listCard() = task(tr("Reading the card…", "Lecture de la carte…")) {
        val found = background { Core.ask("list_card", pipe) as JSONArray }
        card.clear()
        card.addAll(found.objects().map { CardPhoto(it.getLong("id"), it.getString("name"), it.getLong("size"), it.getInt("width"), it.getInt("height")) })
        if (card.isEmpty()) notice = Notice(tr("No photo on the card", "Aucune photo sur la carte"))
    }

    fun copied(photo: CardPhoto) = (if (photo.isRaw) raws else jpegs).any { it.name == photo.name && it.size == photo.size }

    private fun JSONObject.describe(photo: CardPhoto) {
        put("id", photo.id)
        put("name", photo.name)
        put("size", photo.size)
        put("width", photo.width)
        put("height", photo.height)
    }

    suspend fun thumbnail(photo: CardPhoto): File? {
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

    fun import(chosen: List<CardPhoto>, done: () -> Unit) = task(tr("Copying…", "Copie…")) {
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

    // — Les images —

    /** La photo telle que prise, réduite à `edge` pixels. */
    suspend fun picture(photo: Photo, edge: Int): File? = withContext(thumbnails) {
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

    suspend fun shot(photo: Photo): Shot? = withContext(thumbnails) {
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

    private fun copyEmbedded(photo: Photo, into: File) {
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

    /** Le RAF entier, recopié à part pour le code Rust. Sur le fil de l'appareil. */
    private fun whole(photo: Photo): File {
        val folder = File(context.cacheDir, "work/${photo.uri.toString().hashCode()}-${photo.size}")
        val file = File(folder, File(photo.name).name)
        if (file.length() != photo.size) {
            File(context.cacheDir, "work").deleteRecursively()
            folder.mkdirs()
            storage.open(photo.uri).use { input -> file.outputStream().use { input.copyTo(it) } }
        }
        return file
    }

    private fun develop(photo: Photo, recipe: JSONObject, full: Boolean, out: File, format: JSONObject? = null) {
        val size = Core.ask("develop", pipe) {
            put("raf", whole(photo).absolutePath)
            put("recipe", recipe)
            put("full", full)
            // Le recadrage ne concerne que le JPEG enregistré : l'aperçu reste entier.
            format?.let {
                put("output", it)
                crop(photo)?.let { crop -> put("edit", crop.json()) }
            }
            put("out", out.absolutePath)
        } as? JSONObject
        if (full && size != null) {
            val (a, b) = size.getInt("width") to size.getInt("height")
            settings.edit().putInt("fullWidth", maxOf(a, b)).putInt("fullHeight", minOf(a, b)).apply()
        }
    }

    fun key(photo: Photo, recipe: JSONObject) = "${photo.uri}|$recipe"

    /** Le rendu de l'appareil en petit, pour juger d'une recette ; gardé dans `previews`. */
    fun tryOn(photo: Photo, recipe: JSONObject) {
        val key = key(photo, recipe)
        wanted = key
        if (previews.containsKey(key)) return
        task(tr("The camera is developing…", "L'appareil développe…")) {
            val out = File(context.cacheDir, "developed-${System.nanoTime()}.jpg")
            val done = background {
                if (wanted != key) return@background false
                develop(photo, recipe, false, out)
                true
            }
            if (done) previews[key] = out
        }
    }

    private fun jpegName(photo: Photo, recipe: JSONObject): String {
        val name = recipe.optString("name").replace(Regex("[\\\\/:*?\"<>|]"), " ").trim()
        return if (nameWithRecipe && name.isNotEmpty()) "${photo.stem} - $name.jpg" else "${photo.stem}.jpg"
    }

    /** Développe en pleine qualité et range les JPEG dans leur dossier. */
    fun export(chosen: List<Photo>, recipe: JSONObject) = task(tr("Developing…", "Développement…")) {
        var last: Uri? = null
        var bytes = 0L
        val format = format()
        chosen.forEachIndexed { i, photo ->
            busy = tr("Developing ${i + 1} of ${chosen.size}…", "Développement ${i + 1} sur ${chosen.size}…")
            last = background {
                val out = File(context.cacheDir, "export.jpg")
                develop(photo, recipe, true, out, format)
                bytes += out.length()
                storage.save(Kind.JPEG, out, jpegName(photo, recipe)).also { out.delete() }
            }
            refresh()
        }
        val weight = "%.1f".format(bytes / 1_000_000.0)
        notice = Notice(tr("${chosen.size} JPEG ($weight MB) saved in $jpegFolder", "${chosen.size} JPEG ($weight Mo) enregistré(s) dans $jpegFolder"), last)
    }
}
