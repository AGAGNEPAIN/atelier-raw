package app.xrawlab

import android.content.ActivityNotFoundException
import android.content.Intent
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Snackbar
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.unit.dp
import org.json.JSONObject

private val colors = darkColorScheme(
    primary = Color(0xFFDBA661),
    onPrimary = Color(0xFF181818),
    secondaryContainer = Color(0xFF3A3026),
    background = Color(0xFF101010),
    surface = Color(0xFF101010),
    surfaceContainer = Color(0xFF181818),
    surfaceContainerHighest = Color(0xFF242424),
)

/**
 * La recette en cours d'édition : de l'appareil (`slot`), de « Mes recettes »
 * (`index`), ou nouvelle. `apply` : ajustement d'une photo en développement.
 */
data class Editing(
    val recipe: JSONObject,
    val slot: Int = 0,
    val index: Int = -1,
    val apply: ((JSONObject) -> Unit)? = null,
    /** Les réglages de la photo, montrés pour ce que la recette ne change pas. */
    val shot: JSONObject? = null,
)

/** Les photos en cours de développement, gardées pendant qu'on ajuste la recette. */
class Developing(val photos: List<Photo>) {
    var shown by mutableIntStateOf(0)
    var recipe by mutableStateOf(JSONObject().put("name", ""))
    var cropping by mutableStateOf(false)
}

/** Comment brancher l'appareil, pour chaque usage. */
@Composable
private fun CameraHelp(model: Model, close: () -> Unit) {
    AlertDialog(
        onDismissRequest = close,
        title = { Text(model.tr("Connecting the camera", "Brancher l'appareil")) },
        text = {
            Text(
                model.tr(
                    "On the camera: MENU > wrench > CONNECTION SETTING.\n\n• CONNECTION MODE\n  – USB CARD READER to copy photos\n  – USB RAW CONV./BACKUP RESTORE to develop and manage recipes\n\n• USB POWER SUPPLY SETTING: OFF\n\nThen plug it in with a USB data cable. After changing the mode, unplug and plug again.",
                    "Sur l'appareil : MENU > clé à molette > CONNECTION SETTING.\n\n• CONNECTION MODE\n  – USB CARD READER pour copier les photos\n  – USB RAW CONV./BACKUP RESTORE pour développer et gérer les recettes\n\n• USB POWER SUPPLY SETTING : OFF\n\nBranchez ensuite avec un câble USB de données. Après un changement de mode, débranchez puis rebranchez.",
                ),
            )
        },
        confirmButton = { TextButton(onClick = { model.connect(); close() }) { Text(model.tr("Connect", "Connecter")) } },
        dismissButton = { TextButton(onClick = close) { Text(model.tr("Close", "Fermer")) } },
    )
}

@Composable
private fun CameraStatus(model: Model, onClick: () -> Unit) {
    val camera = model.camera
    val (color, text) = when {
        camera == null -> Color(0xFF777777) to model.tr("Camera not connected", "Appareil non branché")
        camera.convert -> Color(0xFF6CC070) to "${camera.model} · " + model.tr("ready to develop", "prêt à développer")
        else -> Color(0xFF64A8E0) to "${camera.model} · " + model.tr("card mode: ready to copy", "mode carte : prêt à copier")
    }
    Row(
        Modifier.fillMaxWidth().clickable(onClick = onClick).background(MaterialTheme.colorScheme.surfaceContainer).padding(horizontal = 16.dp, vertical = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Box(Modifier.size(9.dp).background(color, CircleShape))
        Text(text, Modifier.weight(1f), style = MaterialTheme.typography.bodyMedium)
        Icon(painterResource(R.drawable.help), model.tr("Help", "Aide"), Modifier.size(18.dp))
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun XRawLab(model: Model) {
    MaterialTheme(colorScheme = colors) {
        var tab by remember { mutableIntStateOf(0) }
        var editing by remember { mutableStateOf<Editing?>(null) }
        var developing by remember { mutableStateOf<Developing?>(null) }
        var importing by remember { mutableStateOf(false) }
        var help by remember { mutableStateOf(false) }
        val context = LocalContext.current

        fun back() {
            when {
                editing != null -> editing = null
                developing?.cropping == true -> developing?.cropping = false
                developing != null -> developing = null
                else -> importing = false
            }
        }
        val deeper = editing != null || developing != null || importing
        BackHandler(deeper) { back() }
        if (help) CameraHelp(model) { help = false }

        Scaffold(
            topBar = {
                TopAppBar(
                    title = {
                        Text(
                            when {
                                editing != null -> model.tr("Recipe settings", "Réglages de la recette")
                                developing != null -> model.tr("Develop", "Développer")
                                importing -> model.tr("Copy from the camera", "Copier depuis l'appareil")
                                tab == 1 -> model.tr("Recipes", "Recettes")
                                tab == 2 -> model.tr("Settings", "Réglages")
                                else -> "X Raw Lab"
                            },
                        )
                    },
                    navigationIcon = {
                        if (deeper) IconButton(onClick = { back() }) { Icon(painterResource(R.drawable.back), model.tr("Back", "Retour")) }
                    },
                )
            },
            bottomBar = {
                if (!deeper) {
                    NavigationBar {
                        NavigationBarItem(tab == 0, { tab = 0 }, { Icon(painterResource(R.drawable.photos), null) }, label = { Text("Photos") })
                        NavigationBarItem(tab == 1, { tab = 1 }, { Icon(painterResource(R.drawable.recipes), null) }, label = { Text(model.tr("Recipes", "Recettes")) })
                        NavigationBarItem(tab == 2, { tab = 2 }, { Icon(painterResource(R.drawable.settings), null) }, label = { Text(model.tr("Settings", "Réglages")) })
                    }
                }
            },
            snackbarHost = {
                model.notice?.let { notice ->
                    Snackbar(
                        Modifier.padding(12.dp),
                        action = {
                            Row {
                                notice.view?.let { uri ->
                                    TextButton(onClick = {
                                        val view = Intent(Intent.ACTION_VIEW).setDataAndType(uri, "image/jpeg").addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
                                        try {
                                            context.startActivity(view)
                                        } catch (_: ActivityNotFoundException) {
                                        }
                                        model.notice = null
                                    }) { Text(model.tr("View", "Voir")) }
                                }
                                TextButton(onClick = { model.notice = null }) { Text("OK") }
                            }
                        },
                    ) { Text(notice.text) }
                }
            },
        ) { padding ->
            Column(Modifier.fillMaxSize().padding(padding)) {
                if (editing == null && (developing == null || model.camera?.convert != true)) CameraStatus(model) { help = true }
                model.busy?.let {
                    LinearProgressIndicator(Modifier.fillMaxWidth())
                    Text(it, Modifier.padding(horizontal = 16.dp, vertical = 4.dp), style = MaterialTheme.typography.bodySmall)
                }
                val open = editing
                val photos = developing
                when {
                    open != null -> Editor(model, open) { editing = null }
                    photos != null -> Develop(model, photos) { editing = it }
                    importing -> Import(model) { importing = false }
                    tab == 0 -> Library(model, develop = { developing = Developing(it) }, import = { importing = true }, folders = { tab = 2 })
                    tab == 1 -> Recipes(model) { editing = it }
                    else -> Settings(model)
                }
            }
        }
    }
}
