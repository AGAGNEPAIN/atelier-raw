package app.xrawlab

import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectVerticalDragGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Slider
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.unit.dp
import androidx.compose.ui.zIndex
import kotlin.math.roundToInt
import org.json.JSONArray
import org.json.JSONObject

@Composable
private fun Header(title: String, action: String? = null, enabled: Boolean = true, onAction: () -> Unit = {}) {
    Row(Modifier.fillMaxWidth().padding(start = 16.dp, end = 4.dp).heightIn(min = 48.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.SpaceBetween) {
        Text(title, style = MaterialTheme.typography.titleSmall, color = MaterialTheme.colorScheme.primary)
        if (action != null) TextButton(onClick = onAction, enabled = enabled) { Text(action) }
    }
}

@Composable
private fun RecipeRow(tag: String?, name: String, summary: String, modifier: Modifier = Modifier, handle: Modifier? = null, held: Boolean = false, onClick: () -> Unit) {
    val scheme = MaterialTheme.colorScheme
    val fill by animateColorAsState(if (held) scheme.surfaceContainerHighest else Color.Transparent, label = "held")
    Row(
        modifier.fillMaxWidth().clip(RoundedCornerShape(16.dp)).background(fill).clickable(onClick = onClick).padding(start = 16.dp, end = 8.dp, top = 10.dp, bottom = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(16.dp),
    ) {
        Box(Modifier.size(40.dp).clip(CircleShape).background(if (tag != null) scheme.primaryContainer else scheme.secondaryContainer), contentAlignment = Alignment.Center) {
            if (tag != null) Text(tag, style = MaterialTheme.typography.labelLarge, color = scheme.onPrimaryContainer)
            else Icon(painterResource(R.drawable.recipes), null, Modifier.size(20.dp), tint = scheme.onSecondaryContainer)
        }
        Column(Modifier.weight(1f)) {
            Text(name, style = MaterialTheme.typography.bodyLarge)
            Text(summary, style = MaterialTheme.typography.bodySmall, color = scheme.onSurfaceVariant)
        }
        if (handle != null) Box(handle.size(48.dp), contentAlignment = Alignment.Center) {
            Icon(painterResource(R.drawable.drag), null, tint = scheme.onSurfaceVariant)
        }
    }
}

/** C1 à C7, à réordonner en glissant la poignée d'une ligne. */
@Composable
private fun CameraRecipes(model: Model, edit: (Editing) -> Unit) {
    var from by remember { mutableStateOf<Int?>(null) }
    var offset by remember { mutableStateOf(0f) }
    var height by remember { mutableStateOf(0) }
    val count = model.slots.size
    fun target(start: Int) = (start + (offset / maxOf(height, 1)).roundToInt()).coerceIn(0, maxOf(count - 1, 0))
    val movable = model.camera?.convert == true && model.busy == null && count > 1

    Column {
        model.slots.forEachIndexed { index, saved ->
            val start = from
            // La ligne tenue suit le doigt, les autres lui font de la place en glissant.
            val room = when {
                start == null || index == start -> 0f
                index in (start + 1)..target(start) -> -height.toFloat()
                index in target(start)..<start -> height.toFloat()
                else -> 0f
            }
            val slide by animateFloatAsState(room, label = "room")
            val handle = Modifier.pointerInput(index, count, saved) {
                detectVerticalDragGestures(
                    onDragStart = { from = index; offset = 0f },
                    onDragCancel = { from = null },
                    onDragEnd = {
                        val to = target(index)
                        from = null
                        model.moveSlot(index, to)
                    },
                ) { change, amount ->
                    change.consume()
                    offset += amount
                }
            }
            RecipeRow(
                "C${saved.slot}", saved.recipe.optString("name"), saved.summary,
                Modifier.zIndex(if (index == start) 1f else 0f).onSizeChanged { height = it.height }.graphicsLayer {
                    translationY = when {
                        start == null -> 0f
                        index == start -> offset
                        else -> slide
                    }
                },
                handle.takeIf { movable }, held = index == start,
            ) { edit(Editing(saved.recipe, slot = saved.slot)) }
        }
    }
}

@Composable
fun Recipes(model: Model, edit: (Editing) -> Unit) {
    // De la place sous le bouton flottant.
    LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(start = 8.dp, end = 8.dp, bottom = 96.dp)) {
        item {
            Header(model.tr("In the camera", "Dans l'appareil"), model.tr("Read again", "Relire"), model.camera?.convert == true && model.busy == null) { model.refreshSlots() }
        }
        if (model.slots.isEmpty()) {
            item {
                Text(
                    model.tr("Connect the camera in “USB RAW CONV./BACKUP RESTORE” mode to see C1 to C7.", "Branchez l'appareil en mode « USB RAW CONV./BACKUP RESTORE » pour voir C1 à C7."),
                    Modifier.padding(horizontal = 16.dp),
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
        }
        item { CameraRecipes(model, edit) }
        item { Header(model.tr("My recipes", "Mes recettes")) }
        if (model.library.isEmpty()) {
            item {
                Text(
                    model.tr("Your saved recipes will appear here.", "Vos recettes enregistrées apparaîtront ici."),
                    Modifier.padding(horizontal = 16.dp),
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
        }
        itemsIndexed(model.library) { index, saved ->
            RecipeRow(null, saved.recipe.optString("name"), saved.summary, Modifier.animateItem()) { edit(Editing(saved.recipe, index = index)) }
        }
    }
}

private fun JSONObject.number(key: String): Int? = if (isNull(key)) null else optInt(key)

private fun JSONObject.with(key: String, value: Int?): JSONObject = JSONObject(toString()).put(key, value ?: JSONObject.NULL)

private fun JSONArray.choices(): List<Pair<Int, String>> = (0 until length()).map { getJSONArray(it).getInt(0) to getJSONArray(it).getString(1) }

@Composable
private fun Choice(label: String, unset: String, list: List<Pair<Int, String>>, value: Int?, onPick: (Int?) -> Unit) {
    var open by remember { mutableStateOf(false) }
    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.SpaceBetween) {
        Text(label)
        Column {
            OutlinedButton(onClick = { open = true }) { Text(list.firstOrNull { it.first == value }?.second ?: unset) }
            DropdownMenu(open, { open = false }) {
                DropdownMenuItem({ Text(unset) }, { onPick(null); open = false })
                list.forEach { (code, name) -> DropdownMenuItem({ Text(name) }, { onPick(code); open = false }) }
            }
        }
    }
}

/** `scale` : nombre d'unités de l'appareil pour 1 affiché. */
@Composable
private fun Level(label: String, value: Int?, from: Float, to: Float, step: Float, scale: Int, asShot: Boolean, onSet: (Int?) -> Unit) {
    val shown = ((value ?: 0).toFloat() / scale).coerceIn(from, to)
    Column {
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
            Text(label)
            val number = if (step < 1) "%.1f".format(shown) else shown.roundToInt().toString()
            Text((if (shown > 0) "+$number" else number) + if (asShot) " •" else "")
        }
        Slider(
            value = shown,
            onValueChange = { onSet(((it / step).roundToInt() * step * scale).roundToInt()) },
            valueRange = from..to,
            steps = ((to - from) / step).roundToInt() - 1,
        )
    }
}

@Composable
fun Editor(model: Model, editing: Editing, close: () -> Unit) {
    var recipe by remember(editing) { mutableStateOf(editing.recipe) }
    var choosingSlot by remember { mutableStateOf(false) }
    val choices = model.choices
    val unset = model.tr("Unchanged", "Inchangé")
    val shot = editing.shot
    /** Ce que la photo recevra : la recette, sinon le réglage de prise de vue. */
    fun effective(key: String) = recipe.number(key) ?: shot?.number(key)
    val film = effective("film")
    val mono = choices.getJSONArray("monochrome").let { list -> (0 until list.length()).any { list.getInt(it) == film } }

    @Composable
    fun pick(label: String, list: String, key: String) {
        val values = choices.getJSONArray(list).choices()
        val taken = values.firstOrNull { it.first == shot?.number(key) }?.second
        Choice(label, taken?.let { "$it •" } ?: unset, values, recipe.number(key)) { recipe = recipe.with(key, it) }
    }

    @Composable
    fun level(label: String, key: String, from: Float, to: Float, step: Float = 1f, scale: Int = 1) =
        Level(label, effective(key), from, to, step, scale, recipe.number(key) == null && shot?.number(key) != null) { recipe = recipe.with(key, it) }

    @Composable
    fun section(title: String) =
        Text(title.uppercase(), Modifier.padding(top = 10.dp), style = MaterialTheme.typography.labelLarge, color = MaterialTheme.colorScheme.primary)

    Column(Modifier.verticalScroll(rememberScrollState()).padding(16.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
        OutlinedTextField(recipe.optString("name"), { recipe = JSONObject(recipe.toString()).put("name", it) }, Modifier.fillMaxWidth(), label = { Text(model.tr("Recipe name", "Nom de la recette")) }, singleLine = true)
        if (shot != null) {
            Text(model.tr("• = setting of the shot, unchanged", "• = réglage de la prise de vue, inchangé"), style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
        section(model.tr("Film look", "Rendu film"))
        pick(model.tr("Film simulation", "Simulation"), "film", "film")
        pick("Grain", "grain", "grain")
        pick(model.tr("Color chrome", "Couleur chrome"), "strength", "chrome")
        pick(model.tr("Chrome blue", "Chrome bleu"), "strength", "chrome_blue")
        pick(model.tr("Smooth skin", "Peau lisse"), "strength", "smooth_skin")
        section(model.tr("Light", "Lumière"))
        pick(model.tr("Dynamic range", "Plage dynamique"), "dr", "dr")
        level(model.tr("Highlights", "Hautes lumières"), "highlight", -2f, 4f, 0.5f, 10)
        level(model.tr("Shadows", "Ombres"), "shadow", -2f, 4f, 0.5f, 10)
        section(model.tr("Color", "Couleur"))
        pick(model.tr("White balance", "Balance des blancs"), "wb", "wb")
        if (effective("wb") == choices.getInt("kelvin")) {
            val kelvin = effective("wb_kelvin") ?: 5600
            Text("$kelvin K")
            Slider(kelvin.toFloat(), { recipe = recipe.with("wb_kelvin", (it / 100).roundToInt() * 100) }, valueRange = 2500f..10000f)
        }
        level(model.tr("Red shift", "Décalage rouge"), "wb_r", -9f, 9f)
        level(model.tr("Blue shift", "Décalage bleu"), "wb_b", -9f, 9f)
        if (mono) {
            level(model.tr("Warm / cool", "Chaud / froid"), "mono_wc", -18f, 18f, 1f, 10)
            level(model.tr("Magenta / green", "Magenta / vert"), "mono_mg", -18f, 18f, 1f, 10)
        } else {
            level(model.tr("Color", "Couleur"), "color", -4f, 4f, 1f, 10)
        }
        section(model.tr("Detail", "Détail"))
        level(model.tr("Sharpness", "Netteté"), "sharpness", -4f, 4f, 1f, 10)
        level(model.tr("Clarity", "Clarté"), "clarity", -5f, 5f, 1f, 10)
        pick(model.tr("Noise reduction", "Réduction du bruit"), "nr", "nr")
        pick(model.tr("Color space", "Espace couleur"), "space", "color_space")

        val named = recipe.optString("name").isNotBlank()
        editing.apply?.let { apply ->
            Button(onClick = { apply(recipe); close() }, Modifier.fillMaxWidth()) {
                Text(model.tr("Apply to the photo", "Appliquer à la photo"))
            }
        }
        Button(onClick = { model.keep(recipe, editing.index); close() }, Modifier.fillMaxWidth(), enabled = named) {
            Text(if (editing.index >= 0) model.tr("Save", "Enregistrer") else model.tr("Add to My recipes", "Ajouter à Mes recettes"))
        }
        if (editing.apply == null) Column(Modifier.fillMaxWidth()) {
            OutlinedButton(onClick = { choosingSlot = true }, Modifier.fillMaxWidth(), enabled = model.camera?.convert == true && model.busy == null) {
                Text(model.tr("Send to the camera…", "Envoyer dans l'appareil…"))
            }
            DropdownMenu(choosingSlot, { choosingSlot = false }) {
                (1..7).forEach { slot ->
                    val current = model.slots.firstOrNull { it.slot == slot }?.recipe?.optString("name").orEmpty()
                    DropdownMenuItem({ Text(model.tr("Replace C$slot $current", "Remplacer C$slot $current")) }, { choosingSlot = false; model.send(slot, recipe); close() })
                }
            }
        }
        if (editing.slot > 0) {
            TextButton(onClick = { model.restore(editing.slot); close() }, enabled = model.camera?.convert == true && model.busy == null) {
                Text(model.tr("Restore the previous C${editing.slot} setting", "Rétablir l'ancien réglage de C${editing.slot}"))
            }
        }
        if (editing.index >= 0) {
            TextButton(onClick = { model.delete(editing.index); close() }) { Text(model.tr("Delete this recipe", "Supprimer cette recette")) }
        }
    }
}
