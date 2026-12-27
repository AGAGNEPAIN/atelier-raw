package app.xrawlab

import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import java.io.File

/** Les RAF du téléphone : on en touche un pour le développer. */
@Composable
fun Library(model: Model, develop: (List<Photo>) -> Unit, import: () -> Unit, folders: () -> Unit) {
    var selection by remember { mutableStateOf(setOf<Photo>()) }
    var deleting by remember { mutableStateOf(false) }
    val picker = rememberLauncherForActivityResult(ActivityResultContracts.OpenMultipleDocuments()) { if (it.isNotEmpty()) model.add(it) }
    val chosen = model.raws.filter { it in selection }
    fun toggle(photo: Photo) {
        selection = if (photo in selection) selection - photo else selection + photo
    }
    BackHandler(chosen.isNotEmpty()) { selection = emptySet() }

    if (deleting) {
        AlertDialog(
            onDismissRequest = { deleting = false },
            title = { Text(model.tr("Delete ${chosen.size} RAW file(s)?", "Supprimer ${chosen.size} fichier(s) RAF ?")) },
            text = { Text(model.tr("They are removed from the phone for good. The camera card is not touched.", "Ils sont définitivement retirés du téléphone. La carte de l'appareil n'est pas touchée.")) },
            confirmButton = { TextButton(onClick = { model.remove(chosen); selection = emptySet(); deleting = false }) { Text(model.tr("Delete", "Supprimer")) } },
            dismissButton = { TextButton(onClick = { deleting = false }) { Text(model.tr("Cancel", "Annuler")) } },
        )
    }

    Column(Modifier.fillMaxSize().padding(horizontal = 12.dp)) {
        if (chosen.isEmpty()) {
            Row(Modifier.padding(top = 8.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Button(onClick = import, Modifier.weight(1f)) { Text(model.tr("Copy from the camera", "Copier depuis l'appareil")) }
                OutlinedButton(onClick = { picker.launch(arrayOf("image/x-fuji-raf")) }) { Text(model.tr("Add files", "Ajouter")) }
            }
            Text(
                model.tr("Folder: ${model.rawFolder} ›", "Dossier : ${model.rawFolder} ›"),
                Modifier.fillMaxWidth().clickable(onClick = folders).padding(vertical = 10.dp),
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.primary,
            )
        } else {
            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                Text(model.tr("${chosen.size} selected", "${chosen.size} choisie(s)"), Modifier.weight(1f))
                TextButton(onClick = { selection = model.raws.toSet() }) { Text(model.tr("All", "Tout")) }
                TextButton(onClick = { deleting = true }) { Text(model.tr("Delete", "Supprimer")) }
                TextButton(onClick = { selection = emptySet() }) { Text(model.tr("Cancel", "Annuler")) }
            }
        }
        if (model.raws.isEmpty()) {
            Explain(
                model.tr("No photo yet", "Pas encore de photo"),
                model.tr(
                    "1. Set the camera to USB CARD READER and plug it in.\n2. Tap “Copy from the camera”.\n3. Set the camera to USB RAW CONV. to develop.",
                    "1. Mettez l'appareil en USB CARD READER et branchez-le.\n2. Touchez « Copier depuis l'appareil ».\n3. Passez l'appareil en USB RAW CONV. pour développer.",
                ),
            )
        }
        LazyVerticalGrid(GridCells.Adaptive(150.dp), Modifier.weight(1f)) {
            items(model.raws, key = { it.uri.toString() }) { photo ->
                val picture by produceState<File?>(null, photo) { value = model.picture(photo, 480) }
                Tile(
                    photo.name,
                    picture,
                    selected = photo in selection,
                    tag = if (model.developed(photo)) model.tr("JPEG done", "JPEG fait") else null,
                    onLongClick = { toggle(photo) },
                ) { if (chosen.isEmpty()) develop(listOf(photo)) else toggle(photo) }
            }
        }
        if (chosen.isNotEmpty()) {
            Button(onClick = { develop(chosen); selection = emptySet() }, Modifier.fillMaxWidth().padding(vertical = 8.dp)) {
                Text(model.tr("Develop ${chosen.size} photo(s)", "Développer ${chosen.size} photo(s)"))
            }
        } else if (model.raws.isNotEmpty()) {
            Text(
                model.tr("Tap a photo to develop it · hold to select several", "Touchez une photo pour la développer · appui long pour en choisir plusieurs"),
                Modifier.padding(vertical = 6.dp),
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
    }
}

/** La carte de l'appareil : choisir, copier. */
@Composable
fun Import(model: Model, done: () -> Unit) {
    var selection by remember { mutableStateOf(setOf<Long>()) }
    var jpegs by remember { mutableStateOf(false) }
    val camera = model.camera
    LaunchedEffect(camera) {
        selection = emptySet()
        if (camera?.convert == false) model.listCard()
    }
    if (camera == null || camera.convert) {
        Explain(
            model.tr("Set the camera to card mode", "Passez l'appareil en mode carte"),
            model.tr(
                "On the camera, CONNECTION SETTING > CONNECTION MODE > USB CARD READER, then unplug and plug the cable again.",
                "Sur l'appareil, CONNECTION SETTING > CONNECTION MODE > USB CARD READER, puis débranchez et rebranchez le câble.",
            ),
        )
        return
    }
    val shown = model.card.filter { jpegs || it.isRaw }
    val chosen = shown.filter { it.id in selection }
    Column(Modifier.fillMaxSize().padding(horizontal = 12.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            TextButton(onClick = { selection = shown.filter { !model.copied(it) }.map { it.id }.toSet() }, contentPadding = PaddingValues(0.dp)) {
                Text(model.tr("Select the new ones", "Choisir les nouvelles"))
            }
            Text(model.tr("Show JPEG", "Voir les JPEG"), Modifier.weight(1f).padding(end = 8.dp), textAlign = TextAlign.End)
            Switch(jpegs, { jpegs = it })
        }
        LazyVerticalGrid(GridCells.Adaptive(110.dp), Modifier.weight(1f)) {
            items(shown, key = { it.id }) { photo ->
                val picture by produceState<File?>(null, photo.id) { value = model.thumbnail(photo) }
                Tile(photo.name, picture, selected = photo.id in selection, tag = if (model.copied(photo)) model.tr("Copied", "Copiée") else null) {
                    selection = if (photo.id in selection) selection - photo.id else selection + photo.id
                }
            }
        }
        Text(model.tr("Copies go to ${model.rawFolder}", "Les copies vont dans ${model.rawFolder}"), Modifier.padding(top = 6.dp), style = MaterialTheme.typography.bodySmall)
        Button(onClick = { model.import(chosen, done) }, Modifier.fillMaxWidth().padding(vertical = 8.dp), enabled = chosen.isNotEmpty() && model.busy == null) {
            Text(model.tr("Copy ${chosen.size} photo(s)", "Copier ${chosen.size} photo(s)"))
        }
    }
}
