package app.xrawlab

import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Card
import androidx.compose.material3.FilterChip
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import org.json.JSONObject

/** Un changement de dossier en attente : `tree` nul pour le dossier d'origine. */
private data class Change(val kind: Kind, val tree: Uri?)

@Composable
private fun Folder(model: Model, title: String, path: String, count: Int, choose: () -> Unit, standard: () -> Unit) {
    Card(Modifier.fillMaxWidth()) {
        Column(Modifier.padding(14.dp)) {
            Text(title, style = MaterialTheme.typography.titleSmall)
            Text(path, color = MaterialTheme.colorScheme.primary)
            Text(model.tr("$count file(s)", "$count fichier(s)"), style = MaterialTheme.typography.bodySmall)
            Row {
                TextButton(onClick = choose) { Text(model.tr("Change folder…", "Changer de dossier…")) }
                TextButton(onClick = standard) { Text(model.tr("Default", "Par défaut")) }
            }
        }
    }
}

@Composable
fun Settings(model: Model) {
    var picking by remember { mutableStateOf(Kind.RAW) }
    var change by remember { mutableStateOf<Change?>(null) }
    fun ask(kind: Kind, tree: Uri?) {
        val count = if (kind == Kind.RAW) model.raws.size else model.jpegs.size
        if (count == 0) model.chooseFolder(kind, tree, false) else change = Change(kind, tree)
    }
    val picker = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocumentTree()) { if (it != null) ask(picking, it) }

    change?.let { pending ->
        AlertDialog(
            onDismissRequest = { change = null },
            title = { Text(model.tr("Move the files too?", "Déplacer aussi les fichiers ?")) },
            text = { Text(model.tr("Move the files already there to the new folder, or leave them where they are.", "Déplacer les fichiers déjà présents vers le nouveau dossier, ou les laisser où ils sont.")) },
            confirmButton = { TextButton(onClick = { model.chooseFolder(pending.kind, pending.tree, true); change = null }) { Text(model.tr("Move them", "Déplacer")) } },
            dismissButton = { TextButton(onClick = { model.chooseFolder(pending.kind, pending.tree, false); change = null }) { Text(model.tr("Leave them", "Laisser")) } },
        )
    }

    Column(Modifier.verticalScroll(rememberScrollState()).padding(16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
        Folder(model, model.tr("RAW files copied from the camera", "RAF copiés depuis l'appareil"), model.rawFolder, model.raws.size, { picking = Kind.RAW; picker.launch(null) }) { ask(Kind.RAW, null) }
        Folder(model, model.tr("Developed JPEG", "JPEG développés"), model.jpegFolder, model.jpegs.size, { picking = Kind.JPEG; picker.launch(null) }) { ask(Kind.JPEG, null) }
        Text(
            model.tr("These folders are visible in the Files app of the phone; the default ones also show in the gallery.", "Ces dossiers sont visibles dans l'application Fichiers du téléphone ; ceux par défaut apparaissent aussi dans la galerie."),
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        Card(Modifier.fillMaxWidth()) {
            Column(Modifier.padding(14.dp)) {
                Text(model.tr("JPEG format", "Format des JPEG"), style = MaterialTheme.typography.titleSmall)
                FormatButton(model, model.raws.firstOrNull(), JSONObject().put("name", ""), 1)
            }
        }
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            Text(model.tr("Recipe name in the JPEG file name", "Nom de la recette dans le nom du JPEG"), Modifier.weight(1f))
            Switch(model.nameWithRecipe, { model.chooseNameWithRecipe(it) })
        }
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            FilterChip(!model.french, { model.chooseFrench(false) }, { Text("English") })
            FilterChip(model.french, { model.chooseFrench(true) }, { Text("Français") })
        }
    }
}
