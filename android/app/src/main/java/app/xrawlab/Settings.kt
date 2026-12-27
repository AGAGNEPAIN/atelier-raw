package app.xrawlab

import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.SegmentedButton
import androidx.compose.material3.SegmentedButtonDefaults
import androidx.compose.material3.SingleChoiceSegmentedButtonRow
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
private fun Section(title: String) =
    Text(title, Modifier.padding(start = 16.dp, top = 20.dp, bottom = 4.dp), style = MaterialTheme.typography.titleSmall, color = MaterialTheme.colorScheme.primary)

/** Une ligne de réglage : un titre, ce qu'il vaut dessous, et parfois une commande à droite. */
@Composable
private fun Line(title: String, detail: String?, modifier: Modifier = Modifier, control: @Composable () -> Unit = {}) {
    Row(modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 12.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(16.dp)) {
        Column(Modifier.weight(1f)) {
            Text(title, style = MaterialTheme.typography.bodyLarge)
            if (detail != null) Text(detail, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
        control()
    }
}

@Composable
private fun Folder(model: Model, title: String, path: String, count: Int, choose: () -> Unit, standard: () -> Unit) {
    var open by remember { mutableStateOf(false) }
    Box {
        Line(title, "$path · " + model.tr("$count file(s)", "$count fichier(s)"), Modifier.clickable { open = true })
        DropdownMenu(open, { open = false }) {
            DropdownMenuItem({ Text(model.tr("Change folder…", "Changer de dossier…")) }, { open = false; choose() })
            DropdownMenuItem({ Text(model.tr("Default folder", "Dossier par défaut")) }, { open = false; standard() })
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

    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(bottom = 16.dp)) {
        Section(model.tr("Folders", "Dossiers"))
        Folder(model, model.tr("RAW files copied from the camera", "RAF copiés depuis l'appareil"), model.rawFolder, model.raws.size, { picking = Kind.RAW; picker.launch(null) }) { ask(Kind.RAW, null) }
        Folder(model, model.tr("Developed JPEG", "JPEG développés"), model.jpegFolder, model.jpegs.size, { picking = Kind.JPEG; picker.launch(null) }) { ask(Kind.JPEG, null) }
        Text(
            model.tr("These folders are visible in the Files app of the phone; the default ones also show in the gallery.", "Ces dossiers sont visibles dans l'application Fichiers du téléphone ; ceux par défaut apparaissent aussi dans la galerie."),
            Modifier.padding(horizontal = 16.dp),
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        Section("JPEG")
        Line(model.tr("JPEG format", "Format des JPEG"), null)
        Box(Modifier.padding(start = 4.dp)) { FormatButton(model, model.raws.firstOrNull(), JSONObject().put("name", ""), 1) }
        Line(
            model.tr("Recipe name in the file name", "Nom de la recette dans le fichier"),
            model.tr("For example DSCF0001 - My recipe.jpg", "Par exemple DSCF0001 - Ma recette.jpg"),
            Modifier.clickable { model.chooseNameWithRecipe(!model.nameWithRecipe) },
        ) { Switch(model.nameWithRecipe, { model.chooseNameWithRecipe(it) }) }
        Section(model.tr("Language", "Langue"))
        SingleChoiceSegmentedButtonRow(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp)) {
            SegmentedButton(!model.french, { model.chooseFrench(false) }, SegmentedButtonDefaults.itemShape(0, 2)) { Text("English") }
            SegmentedButton(model.french, { model.chooseFrench(true) }, SegmentedButtonDefaults.itemShape(1, 2)) { Text("Français") }
        }
    }
}
