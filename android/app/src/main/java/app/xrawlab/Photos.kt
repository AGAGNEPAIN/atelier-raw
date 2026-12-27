package app.xrawlab

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.GridItemSpan
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.FilterChip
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
import androidx.compose.ui.unit.dp
import java.io.File

/** Les RAF du téléphone, en grille : on en touche un pour le développer. */
@Composable
fun Library(model: Model, gallery: Gallery, develop: (List<Photo>) -> Unit, folders: () -> Unit) {
    val chosen = model.raws.filter { it in gallery.selection }
    fun toggle(photo: Photo) {
        gallery.selection = if (photo in gallery.selection) gallery.selection - photo else gallery.selection + photo
    }

    if (gallery.deleting) {
        AlertDialog(
            onDismissRequest = { gallery.deleting = false },
            title = { Text(model.tr("Delete ${chosen.size} RAW file(s)?", "Supprimer ${chosen.size} fichier(s) RAF ?")) },
            text = { Text(model.tr("They are removed from the phone for good. The camera card is not touched.", "Ils sont définitivement retirés du téléphone. La carte de l'appareil n'est pas touchée.")) },
            confirmButton = { TextButton(onClick = { model.remove(chosen); gallery.selection = emptySet(); gallery.deleting = false }) { Text(model.tr("Delete", "Supprimer")) } },
            dismissButton = { TextButton(onClick = { gallery.deleting = false }) { Text(model.tr("Cancel", "Annuler")) } },
        )
    }

    if (model.raws.isEmpty()) {
        Explain(
            model.tr("No photo yet", "Pas encore de photo"),
            model.tr(
                "1. Set the camera to USB CARD READER and plug it in.\n2. Tap “Copy from the camera”.\n3. Set the camera to USB RAW CONV. to develop.",
                "1. Mettez l'appareil en USB CARD READER et branchez-le.\n2. Touchez « Copier depuis l'appareil ».\n3. Passez l'appareil en USB RAW CONV. pour développer.",
            ),
        )
        return
    }
    LazyVerticalGrid(
        GridCells.Adaptive(120.dp),
        Modifier.fillMaxSize(),
        state = gallery.grid,
        // De la place sous le bouton flottant.
        contentPadding = PaddingValues(bottom = 96.dp),
        horizontalArrangement = Arrangement.spacedBy(2.dp),
        verticalArrangement = Arrangement.spacedBy(2.dp),
    ) {
        item(span = { GridItemSpan(maxLineSpan) }) {
            Text(
                "${model.raws.size} photo(s) · ${model.rawFolder} ›",
                Modifier.fillMaxWidth().clickable(onClick = folders).padding(horizontal = 16.dp, vertical = 12.dp),
                style = MaterialTheme.typography.labelLarge,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
        items(model.raws, key = { it.uri.toString() }) { photo ->
            val picture by produceState<File?>(null, photo) { value = model.picture(photo, 480) }
            Tile(
                photo.name,
                picture,
                selected = photo in gallery.selection,
                selecting = chosen.isNotEmpty(),
                tag = if (model.developed(photo)) "JPEG ✓" else null,
                modifier = Modifier.animateItem(),
                onLongClick = { toggle(photo) },
            ) { if (chosen.isEmpty()) develop(listOf(photo)) else toggle(photo) }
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
    Column(Modifier.fillMaxSize()) {
        Row(Modifier.padding(horizontal = 12.dp), verticalAlignment = Alignment.CenterVertically) {
            TextButton(onClick = { selection = shown.filter { !model.copied(it) }.map { it.id }.toSet() }) {
                Text(model.tr("Select the new ones", "Choisir les nouvelles"))
            }
            Spacer(Modifier.weight(1f))
            FilterChip(jpegs, { jpegs = !jpegs }, { Text(model.tr("Show JPEG", "Voir les JPEG")) })
        }
        LazyVerticalGrid(GridCells.Adaptive(120.dp), Modifier.weight(1f), horizontalArrangement = Arrangement.spacedBy(2.dp), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            items(shown, key = { it.id }) { photo ->
                val picture by produceState<File?>(null, photo.id) { value = model.thumbnail(photo) }
                Tile(photo.name, picture, selected = photo.id in selection, selecting = true, tag = if (model.copied(photo)) model.tr("Copied", "Copiée") else null, modifier = Modifier.animateItem()) {
                    selection = if (photo.id in selection) selection - photo.id else selection + photo.id
                }
            }
        }
        Text(model.tr("Copies go to ${model.rawFolder}", "Les copies vont dans ${model.rawFolder}"), Modifier.padding(start = 16.dp, top = 8.dp), style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
        Button(onClick = { model.import(chosen, done) }, Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp), enabled = chosen.isNotEmpty() && model.busy == null) {
            Text(model.tr("Copy ${chosen.size} photo(s)", "Copier ${chosen.size} photo(s)"))
        }
    }
}
