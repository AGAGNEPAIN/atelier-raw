package app.xrawlab

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilterChip
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Slider
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import kotlin.math.roundToInt
import kotlinx.coroutines.delay
import org.json.JSONObject

private val KEYS = listOf("recompress", "quality", "long_edge", "max_mb", "chroma", "progressive", "metadata")

private fun same(a: JSONObject, b: JSONObject) = KEYS.all { a.opt(it).toString() == b.opt(it).toString() }

private fun JSONObject.with(key: String, value: Any?) = JSONObject(toString()).put(key, value ?: JSONObject.NULL)

private fun size(model: Model, bytes: Long) =
    if (bytes < 950_000) "${(bytes / 10_000.0).roundToInt() * 10} " + model.tr("KB", "Ko")
    else "%.1f ".format(bytes / 1_000_000.0) + model.tr("MB", "Mo")

private fun about(model: Model, weight: Weight?) = weight?.let { "≈ " + size(model, it.bytes) } ?: "…"

private fun name(model: Model, format: JSONObject) =
    model.presets().firstOrNull { same(it.second, format) }?.first ?: model.tr("Custom", "Personnalisé")

/** Le poids de chaque format, recalculé quand la photo, la recette ou un réglage change. */
@Composable
private fun weights(model: Model, photo: Photo?, recipe: JSONObject, formats: List<JSONObject>): List<Weight>? {
    val developed = photo?.let { model.previews[model.key(it, recipe)] }
    val crop = photo?.let { model.crop(it) }
    val found by produceState<List<Weight>?>(null, photo, recipe.toString(), formats.toString(), developed, crop) {
        // Laisse le curseur se poser avant de calculer.
        delay(200)
        value = photo?.let { model.estimate(it, recipe, formats) }
    }
    return found
}

/** Le format choisi et son poids ; touché, il ouvre le panneau de réglage. */
@Composable
fun FormatButton(model: Model, photo: Photo?, recipe: JSONObject, count: Int) {
    var open by remember { mutableStateOf(false) }
    val format = model.format()
    val weight = weights(model, photo, recipe, listOf(format))?.firstOrNull()
    TextButton(onClick = { open = true }) {
        val estimate = if (photo == null) "" else " · " + about(model, weight) + if (count > 1) model.tr(" each", " chacune") else ""
        Text(model.tr("Size: ", "Taille : ") + name(model, format) + estimate + " ▾")
    }
    if (open) FormatSheet(model, photo, recipe, count) { open = false }
}

/** Le même réglage, en outil de la barre du bas : le poids sous l'icône. */
@Composable
fun FormatTool(model: Model, photo: Photo, recipe: JSONObject, count: Int) {
    var open by remember { mutableStateOf(false) }
    val weight = weights(model, photo, recipe, listOf(model.format()))?.firstOrNull()
    ToolItem(R.drawable.compress, name(model, model.format()) + " · " + about(model, weight)) { open = true }
    if (open) FormatSheet(model, photo, recipe, count) { open = false }
}

@Composable
private fun Offer(title: String, detail: String, weight: String, selected: Boolean, choose: () -> Unit) {
    Card(
        Modifier.fillMaxWidth().clickable(onClick = choose),
        border = if (selected) BorderStroke(2.dp, MaterialTheme.colorScheme.primary) else null,
    ) {
        Row(Modifier.padding(end = 14.dp, top = 10.dp, bottom = 10.dp), verticalAlignment = Alignment.CenterVertically) {
            RadioButton(selected, choose)
            Column(Modifier.weight(1f)) {
                Text(title, style = MaterialTheme.typography.titleSmall)
                Text(detail, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
            }
            Text(weight, Modifier.padding(start = 8.dp), style = MaterialTheme.typography.titleSmall, color = MaterialTheme.colorScheme.primary)
        }
    }
}

@Composable
private fun Question(title: String, hint: String) {
    Column(Modifier.padding(top = 8.dp)) {
        Text(title, style = MaterialTheme.typography.titleSmall)
        Text(hint, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun FormatSheet(model: Model, photo: Photo?, recipe: JSONObject, count: Int, close: () -> Unit) {
    val presets = model.presets()
    val format = model.format()
    var custom by remember { mutableStateOf(presets.none { same(it.second, format) }) }
    val found = weights(model, photo, recipe, presets.map { it.second } + format)
    val current = found?.lastOrNull()
    val details = listOf(
        model.tr("The camera's file, untouched. To print or retouch.", "Le fichier de l'appareil, tel quel. Pour imprimer ou retoucher."),
        model.tr("Close to the best, much lighter: 4000 pixels on the longest side.", "Proche de la meilleure, bien plus légère : 4000 pixels sur le grand côté."),
        model.tr("For screens and messaging apps: 2560 pixels on the longest side.", "Pour l'écran et les messageries : 2560 pixels sur le grand côté."),
    )

    ModalBottomSheet(onDismissRequest = close, sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)) {
        Column(Modifier.padding(horizontal = 16.dp).padding(bottom = 16.dp)) {
            // Toujours visible : ce que donnera le réglage en cours.
            Text(model.tr("Each JPEG will weigh", "Chaque JPEG pèsera"), style = MaterialTheme.typography.labelLarge, color = MaterialTheme.colorScheme.onSurfaceVariant)
            Text(about(model, current), style = MaterialTheme.typography.headlineMedium, color = MaterialTheme.colorScheme.primary)
            val pixels = current?.let { "${it.width} × ${it.height} pixels" }.orEmpty()
            val total = if (count > 1 && current != null) model.tr(" · ≈ ${size(model, current.bytes * count)} for $count photos", " · ≈ ${size(model, current.bytes * count)} pour $count photos") else ""
            Text(
                if (photo == null) model.tr("Copy a photo to get an estimate.", "Copiez une photo pour avoir une estimation.") else pixels + total,
                style = MaterialTheme.typography.bodySmall,
            )
            Column(Modifier.weight(1f, fill = false).verticalScroll(rememberScrollState()).padding(top = 12.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                presets.forEachIndexed { i, (title, preset) ->
                    Offer(title, details.getOrElse(i) { "" }, about(model, found?.getOrNull(i)), !custom && same(preset, format)) {
                        custom = false
                        model.chooseOutput(preset)
                    }
                }
                Offer(
                    model.tr("Custom", "Personnalisé"),
                    model.tr("I choose the dimensions and the compression.", "Je choisis les dimensions et la compression."),
                    if (custom) about(model, current) else "",
                    custom,
                ) { custom = true }
                if (custom) {
                    Question(
                        model.tr("Dimensions", "Dimensions"),
                        model.tr("Longest side, in pixels. Fewer pixels: lighter file. 2560 is enough on a screen.", "Le plus grand côté, en pixels. Moins de pixels : fichier plus léger. 2560 suffit sur un écran."),
                    )
                    Row(Modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                        listOf(null, 4000, 2560, 2048, 1600, 1080).forEach { edge ->
                            val chosen = if (edge == null) format.isNull("long_edge") else format.optInt("long_edge") == edge
                            FilterChip(chosen, { model.chooseOutput(format.with("long_edge", edge).with("max_mb", null)) }, { Text(edge?.toString() ?: model.tr("All (${model.fullWidth})", "Tous (${model.fullWidth})")) })
                        }
                    }
                    Question(
                        model.tr("Compression", "Compression"),
                        model.tr("How much fine detail and grain is kept. More compression: lighter file.", "Ce qui reste des détails fins et du grain. Plus on compresse, plus le fichier est léger."),
                    )
                    val reduced = format.optBoolean("recompress")
                    val quality = format.optInt("quality", 92)
                    Row(Modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                        FilterChip(!reduced, { model.chooseOutput(format.with("recompress", false).with("max_mb", null)) }, { Text(model.tr("Like the camera", "Comme l'appareil")) })
                        listOf(
                            90 to model.tr("Light", "Faible"),
                            80 to model.tr("Medium", "Moyenne"),
                            65 to model.tr("Strong", "Forte"),
                        ).forEach { (value, label) ->
                            FilterChip(reduced && quality == value, { model.chooseOutput(format.with("recompress", true).with("quality", value).with("max_mb", null)) }, { Text(label) })
                        }
                    }
                    if (reduced) {
                        Text(model.tr("Fine tuning: quality $quality %", "Réglage fin : qualité $quality %"), style = MaterialTheme.typography.bodySmall)
                        Slider(quality.toFloat(), { model.chooseOutput(format.with("quality", it.roundToInt()).with("max_mb", null)) }, valueRange = 40f..100f)
                    }
                    Row(Modifier.fillMaxWidth().padding(top = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                        Column(Modifier.weight(1f)) {
                            Text(model.tr("Keep the photo's information", "Garder les informations de la photo"), style = MaterialTheme.typography.titleSmall)
                            Text(model.tr("Date, camera, settings. Hardly changes the weight.", "Date, appareil, réglages. Ne change presque pas le poids."), style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
                        }
                        Switch(format.optBoolean("metadata", true), { model.chooseOutput(format.with("metadata", it)) })
                    }
                }
            }
            Button(onClick = close, Modifier.fillMaxWidth().padding(top = 12.dp)) { Text(model.tr("Done", "Terminé")) }
        }
    }
}
