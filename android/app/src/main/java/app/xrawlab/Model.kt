package app.xrawlab

import android.app.Application
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.hardware.usb.UsbManager
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.core.content.ContextCompat
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import java.io.File
import java.util.concurrent.Executors
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.asCoroutineDispatcher
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject

internal const val PERMISSION = "app.xrawlab.USB"

/** Place laissée aux images gardées d'un lancement à l'autre. */
private const val PICTURES_KEPT = 200L shl 20

private val WORK = setOf("export.jpg", "move", "add", "import", "work")

/** Débuts des noms de fichiers : images qu'on garde, et restes à effacer. */
private val PICTURES = listOf("shot-", "cut-", "card-", "layers-")
private val LEFTOVERS = listOf("developed-", "head", "part", "subject-", "compose")

class Model(app: Application) : AndroidViewModel(app) {
    internal val context: Context get() = getApplication()
    internal val usb = context.getSystemService(UsbManager::class.java)
    internal val settings = context.getSharedPreferences("settings", Context.MODE_PRIVATE)
    internal val storage = Storage(context)

    /** Un seul fil : l'appareil ne sait faire qu'une chose à la fois. */
    internal val worker = Executors.newSingleThreadExecutor().asCoroutineDispatcher()
    internal val thumbnails = Dispatchers.IO.limitedParallelism(2)
    internal var pipe: UsbPipe? = null
    internal var asked = false
    private var running = 0

    /** Le dernier aperçu demandé : les précédents encore en attente sont abandonnés. */
    @Volatile
    internal var wanted = ""

    var french by mutableStateOf(settings.getBoolean("french", false))
        internal set
    var choices by mutableStateOf(JSONObject())
        internal set
    var camera by mutableStateOf<Camera?>(null)
        internal set
    var busy by mutableStateOf<String?>(null)
        internal set
    var notice by mutableStateOf<Notice?>(null)
    var nameWithRecipe by mutableStateOf(settings.getBoolean("nameWithRecipe", true))
        internal set
    var rawFolder by mutableStateOf(storage.label(Kind.RAW))
        internal set
    var jpegFolder by mutableStateOf(storage.label(Kind.JPEG))
        internal set
    var output by mutableStateOf(settings.getString("output", null)?.let(::JSONObject))
        internal set
    val slots = mutableStateListOf<Saved>()
    val library = mutableStateListOf<Saved>()
    val card = mutableStateListOf<CardPhoto>()
    val raws = mutableStateListOf<Photo>()
    val jpegs = mutableStateListOf<Photo>()
    val previews = mutableStateMapOf<String, File>()

    /** Pour chaque photo, son dernier rendu et la recette qui l'a donné. */
    val latest = mutableStateMapOf<String, Pair<File, JSONObject>>()

    /** Les calques, par photo. */
    internal val layered = mutableStateMapOf<String, List<Layer>>().apply {
        runCatching {
            val saved = JSONObject(settings.getString("layers", "{}")!!)
            saved.keys().forEach { uri -> put(uri, saved.getJSONArray(uri).objects().map(Layer::from)) }
        }
    }

    /** Les sujets trouvés depuis le lancement, par photo ; une détection à la fois. */
    internal val subjects = mutableStateMapOf<String, Found>()
    internal val detecting = Mutex()

    /** Les recadrages, par photo ; gardés d'un lancement à l'autre. */
    internal val crops = mutableStateMapOf<String, Crop>().apply {
        runCatching {
            val saved = JSONObject(settings.getString("crops", "{}")!!)
            saved.keys().forEach { put(it, Crop.from(saved.getJSONObject(it))) }
        }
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
        clearCache()
        start()
        adoptPrivateCopies()
        connect()
    }

    override fun onCleared() {
        context.unregisterReceiver(receiver)
        pipe?.close()
        worker.close()
    }

    /**
     * Les fichiers de travail d'un lancement précédent sont effacés ; les images
     * à afficher (vignettes, aperçus, recadrages) ne gardent que les plus récentes.
     * Toutes se refont au besoin.
     */
    private fun clearCache() {
        val (pictures, leftovers) = context.cacheDir.listFiles().orEmpty().partition { file ->
            PICTURES.any(file.name::startsWith)
        }
        leftovers.filter { file -> LEFTOVERS.any(file.name::startsWith) || file.name in WORK }.forEach { it.deleteRecursively() }
        var kept = 0L
        pictures.sortedByDescending { it.lastModified() }.forEach {
            kept += it.length()
            if (kept > PICTURES_KEPT) it.delete()
        }
    }

    private fun start() {
        choices = Core.ask("init") {
            put("dir", context.filesDir.absolutePath)
            put("french", french)
        } as JSONObject
        fill(library, Core.ask("library") as JSONArray)
        fill(slots, Core.ask("known_slots") as JSONArray)
    }

    internal fun fill(list: MutableList<Saved>, values: JSONArray) {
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

    /** Une tâche longue, annoncée à l'écran ; une erreur devient un message. */
    internal fun task(label: String, work: suspend () -> Unit) {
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

    internal suspend fun <T> background(work: () -> T): T = withContext(worker) { work() }

    internal suspend fun <T> files(work: () -> T): T = withContext(Dispatchers.IO) { work() }

}
