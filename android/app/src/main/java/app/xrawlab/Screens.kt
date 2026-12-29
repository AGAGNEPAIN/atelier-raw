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
import android.app.Activity
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.animateContentSize
import androidx.compose.animation.core.tween
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.scaleOut
import androidx.compose.animation.shrinkVertically
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.lazy.grid.LazyGridState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.ExtendedFloatingActionButton
import androidx.compose.material3.Surface
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.runtime.SideEffect
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalView
import androidx.core.view.WindowCompat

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
    var layering by mutableStateOf(false)
    var adjusting by mutableStateOf(false)
        private set
    /** La recette à l'ouverture des réglages, rendue par « Annuler ». */
    private var before = recipe
    /** Un curseur est tenu : l'appareil attend qu'on le lâche. */
    var sliding by mutableStateOf(false)

    fun adjust() {
        if (!adjusting) before = recipe
        adjusting = true
    }

    fun endAdjust(keep: Boolean) {
        if (!keep) recipe = before
        sliding = false
        adjusting = false
    }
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
        camera == null -> Color(0xFF8A8A8A) to model.tr("Camera not connected", "Appareil non branché")
        camera.convert -> Color(0xFF34A853) to "${camera.model} · " + model.tr("ready to develop", "prêt à développer")
        else -> Color(0xFF4285F4) to "${camera.model} · " + model.tr("card mode: ready to copy", "mode carte : prêt à copier")
    }
    val dot by animateColorAsState(color, label = "camera")
    Row(
        Modifier.padding(horizontal = 12.dp, vertical = 4.dp).fillMaxWidth().clip(RoundedCornerShape(50))
            .background(MaterialTheme.colorScheme.surfaceContainerHigh).clickable(onClick = onClick)
            .padding(horizontal = 16.dp, vertical = 10.dp).animateContentSize(),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Box(Modifier.size(8.dp).background(dot, CircleShape))
        Text(text, Modifier.weight(1f), style = MaterialTheme.typography.bodyMedium)
        Icon(painterResource(R.drawable.help), model.tr("Help", "Aide"), Modifier.size(18.dp), tint = MaterialTheme.colorScheme.onSurfaceVariant)
    }
}

/** Les écrans, du moins au plus profond. */
private enum class Place(val depth: Int) { PHOTOS(0), RECIPES(0), SETTINGS(0), IMPORT(1), DEVELOP(1), EDITOR(2) }

/** Un écran et ce qu'il montre : le sortant reste entier le temps du fondu. */
private data class Page(val place: Place, val editing: Editing?, val developing: Developing?)

/** Ce que la page des photos garde quand on en sort. */
class Gallery {
    var selection by mutableStateOf(setOf<Photo>())
    var deleting by mutableStateOf(false)
    val grid = LazyGridState()
}

@Composable
fun XRawLab(model: Model) {
    MaterialTheme(colorScheme = colors()) { App(model) }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun App(model: Model) {
    var tab by remember { mutableIntStateOf(0) }
    var editing by remember { mutableStateOf<Editing?>(null) }
    var developing by remember { mutableStateOf<Developing?>(null) }
    var importing by remember { mutableStateOf(false) }
    var help by remember { mutableStateOf(false) }
    val gallery = remember { Gallery() }
    val context = LocalContext.current
    val picker = rememberLauncherForActivityResult(ActivityResultContracts.OpenMultipleDocuments()) { if (it.isNotEmpty()) model.add(it) }

    fun back() {
        when {
            editing != null -> editing = null
            developing?.cropping == true -> developing?.cropping = false
            developing?.layering == true -> developing?.layering = false
            developing?.adjusting == true -> developing?.endAdjust(false)
            developing != null -> developing = null
            else -> importing = false
        }
    }
    val deeper = editing != null || developing != null || importing
    BackHandler(deeper) { back() }
    if (help) CameraHelp(model) { help = false }

    val place = when {
        editing != null -> Place.EDITOR
        developing != null -> Place.DEVELOP
        importing -> Place.IMPORT
        tab == 1 -> Place.RECIPES
        tab == 2 -> Place.SETTINGS
        else -> Place.PHOTOS
    }
    val chosen = model.raws.filter { it in gallery.selection }
    val selecting = place == Place.PHOTOS && chosen.isNotEmpty()
    BackHandler(selecting) { gallery.selection = emptySet() }

    // La photo se juge sur fond noir, quel que soit le thème.
    val dark = isSystemInDarkTheme() || place == Place.DEVELOP
    val view = LocalView.current
    SideEffect {
        val bars = WindowCompat.getInsetsController((view.context as Activity).window, view)
        bars.isAppearanceLightStatusBars = !dark
        bars.isAppearanceLightNavigationBars = !dark
    }
    val background by animateColorAsState(if (place == Place.DEVELOP) Color.Black else MaterialTheme.colorScheme.surface, label = "background")

    Scaffold(
        containerColor = background,
        topBar = {
            // Le développement a sa propre barre.
            if (place != Place.DEVELOP) {
                TopAppBar(
                    title = {
                        Text(
                            when {
                                selecting -> "${chosen.size}"
                                place == Place.EDITOR -> model.tr("Recipe settings", "Réglages de la recette")
                                place == Place.IMPORT -> model.tr("Copy from the camera", "Copier depuis l'appareil")
                                place == Place.RECIPES -> model.tr("Recipes", "Recettes")
                                place == Place.SETTINGS -> model.tr("Settings", "Réglages")
                                else -> "X Raw Lab"
                            },
                        )
                    },
                    colors = TopAppBarDefaults.topAppBarColors(containerColor = if (selecting) MaterialTheme.colorScheme.surfaceContainerHigh else Color.Transparent),
                    navigationIcon = {
                        if (selecting) {
                            IconButton(onClick = { gallery.selection = emptySet() }) { Icon(painterResource(R.drawable.close), model.tr("Cancel", "Annuler")) }
                        } else if (deeper) {
                            IconButton(onClick = { back() }) { Icon(painterResource(R.drawable.back), model.tr("Back", "Retour")) }
                        }
                    },
                    actions = {
                        if (selecting) {
                            TextButton(onClick = { gallery.selection = model.raws.toSet() }) { Text(model.tr("All", "Tout")) }
                            IconButton(onClick = { gallery.deleting = true }) { Icon(painterResource(R.drawable.delete), model.tr("Delete", "Supprimer")) }
                        } else if (place == Place.PHOTOS) {
                            IconButton(onClick = { picker.launch(arrayOf("image/x-fuji-raf")) }) { Icon(painterResource(R.drawable.add), model.tr("Add files", "Ajouter des fichiers")) }
                        }
                    },
                )
            }
        },
        bottomBar = {
            AnimatedVisibility(!deeper && !selecting, enter = slideInVertically { it } + expandVertically(), exit = slideOutVertically { it } + shrinkVertically()) {
                NavigationBar {
                    NavigationBarItem(tab == 0, { tab = 0 }, { Icon(painterResource(R.drawable.photos), null) }, label = { Text("Photos") })
                    NavigationBarItem(tab == 1, { tab = 1 }, { Icon(painterResource(R.drawable.recipes), null) }, label = { Text(model.tr("Recipes", "Recettes")) })
                    NavigationBarItem(tab == 2, { tab = 2 }, { Icon(painterResource(R.drawable.settings), null) }, label = { Text(model.tr("Settings", "Réglages")) })
                }
            }
        },
        floatingActionButton = {
            AnimatedVisibility(place == Place.PHOTOS || place == Place.RECIPES, enter = scaleIn() + fadeIn(), exit = scaleOut() + fadeOut()) {
                if (place == Place.RECIPES) {
                    ExtendedFloatingActionButton(
                        text = { Text(model.tr("New recipe", "Nouvelle recette")) },
                        icon = { Icon(painterResource(R.drawable.add), model.tr("New recipe", "Nouvelle recette")) },
                        onClick = { editing = Editing(JSONObject().put("name", "").put("film", 1)) },
                    )
                } else {
                    // Réduit à son icône dès qu'on fait défiler les photos.
                    ExtendedFloatingActionButton(
                        text = {
                            Text(
                                if (selecting) model.tr("Develop ${chosen.size}", "Développer ${chosen.size}")
                                else model.tr("Copy from the camera", "Copier depuis l'appareil"),
                            )
                        },
                        icon = { Icon(painterResource(if (selecting) R.drawable.tune else R.drawable.download), if (selecting) model.tr("Develop", "Développer") else model.tr("Copy from the camera", "Copier depuis l'appareil")) },
                        expanded = selecting || gallery.grid.firstVisibleItemIndex == 0,
                        onClick = {
                            if (selecting) {
                                developing = Developing(chosen)
                                gallery.selection = emptySet()
                            } else {
                                importing = true
                            }
                        },
                    )
                }
            }
        },
        snackbarHost = {
            // La dernière annonce reste lisible pendant qu'elle s'en va.
            var last by remember { mutableStateOf(model.notice) }
            model.notice?.let { last = it }
            AnimatedVisibility(model.notice != null, enter = slideInVertically { it } + fadeIn(), exit = slideOutVertically { it } + fadeOut()) {
                last?.let { notice ->
                    Snackbar(
                        Modifier.padding(12.dp),
                        action = {
                            Row {
                                notice.view?.let { uri ->
                                    TextButton(onClick = {
                                        val show = Intent(Intent.ACTION_VIEW).setDataAndType(uri, "image/jpeg").addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
                                        try {
                                            context.startActivity(show)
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
            }
        },
    ) { padding ->
        Column(Modifier.fillMaxSize().padding(padding)) {
            if (place == Place.PHOTOS || place == Place.RECIPES || place == Place.IMPORT) CameraStatus(model) { help = true }
            AnimatedVisibility(model.busy != null && place != Place.DEVELOP) {
                Column {
                    LinearProgressIndicator(Modifier.fillMaxWidth())
                    Text(model.busy.orEmpty(), Modifier.padding(horizontal = 16.dp, vertical = 4.dp), style = MaterialTheme.typography.bodySmall, color = if (dark) Color.LightGray else MaterialTheme.colorScheme.onSurfaceVariant)
                }
            }
            AnimatedContent(
                targetState = Page(place, editing, developing),
                modifier = Modifier.fillMaxSize(),
                contentKey = { it.place },
                transitionSpec = {
                    val arriving = fadeIn(tween(220, delayMillis = 60))
                    val leaving = fadeOut(tween(90))
                    when {
                        targetState.place.depth > initialState.place.depth -> (arriving + scaleIn(tween(280), initialScale = 0.94f)) togetherWith leaving
                        targetState.place.depth < initialState.place.depth -> arriving togetherWith (leaving + scaleOut(tween(200), targetScale = 0.94f))
                        else -> arriving togetherWith leaving
                    }
                },
                label = "page",
            ) { page ->
                when (page.place) {
                    Place.EDITOR -> page.editing?.let { open -> Editor(model, open) { editing = null } }
                    Place.DEVELOP -> page.developing?.let { photos ->
                        MaterialTheme(colorScheme = colors(dark = true)) {
                            Surface(color = Color.Black) { Develop(model, photos, back = { back() }) { editing = it } }
                        }
                    }
                    Place.IMPORT -> Import(model) { importing = false }
                    Place.PHOTOS -> Library(model, gallery, develop = { developing = Developing(it) }, folders = { tab = 2 })
                    Place.RECIPES -> Recipes(model) { editing = it }
                    Place.SETTINGS -> Settings(model)
                }
            }
        }
    }
}
