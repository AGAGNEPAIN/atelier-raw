package app.xrawlab

import androidx.compose.foundation.ScrollState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ExposedDropdownMenu
import androidx.compose.material3.ExposedDropdownMenuAnchorType
import androidx.compose.material3.ExposedDropdownMenuBox
import androidx.compose.material3.ExposedDropdownMenuDefaults
import androidx.compose.material3.FilterChip
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.PrimaryTabRow
import androidx.compose.material3.Tab
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.dp
import kotlin.math.roundToInt
import org.json.JSONArray
import org.json.JSONObject

private sealed interface Setting {
    val key: String
    val title: String

    /** Un curseur, de `from` à `to` ; `scale` : unités de l'appareil pour 1 affiché. */
    data class Level(override val key: String, override val title: String, val from: Float, val to: Float, val step: Float, val scale: Float, val unit: String = "") : Setting

    /** Un choix parmi la liste `list` du cœur ; `menu` : liste déroulante plutôt que pastilles. */
    data class Choice(override val key: String, override val title: String, val list: String, val menu: Boolean = false) : Setting
}

private fun JSONObject.number(key: String): Int? = if (isNull(key)) null else optInt(key)

private fun JSONArray.pairs(): List<Pair<Int, String>> = (0 until length()).map { getJSONArray(it).getInt(0) to getJSONArray(it).getString(1) }

/**
 * Les réglages sous la photo, rangés par onglet comme les calques : chacun est
 * nommé, et la photo réagit pendant qu'on bouge un curseur.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun AdjustPanel(model: Model, recipe: JSONObject, shot: JSONObject?, change: (JSONObject) -> Unit, sliding: (Boolean) -> Unit, more: () -> Unit) {
    var tab by remember { mutableIntStateOf(0) }
    val choices = model.choices
    fun effective(key: String) = recipe.number(key) ?: shot?.number(key)
    val film = effective("film")
    val mono = choices.getJSONArray("monochrome").let { list -> (0 until list.length()).any { list.getInt(it) == film } }
    val kelvin = effective("wb") == choices.getInt("kelvin")
    fun level(key: String, en: String, fr: String, from: Float, to: Float, step: Float = 1f, scale: Float = 1f, unit: String = "") =
        Setting.Level(key, model.tr(en, fr), from, to, step, scale, unit)
    fun choice(key: String, en: String, fr: String, list: String) = Setting.Choice(key, model.tr(en, fr), list)
    fun set(key: String, value: Int?) = change(JSONObject(recipe.toString()).put(key, value ?: JSONObject.NULL))

    val groups = listOf<Pair<String, List<Setting>>>(
        model.tr("Light", "Lumière") to listOf(
            level("exposure", "Exposure", "Exposition", -2f, 3f, 1f / 3, 1000f, " EV"),
            level("highlight", "Highlights", "Hautes lumières", -2f, 4f, 0.5f, 10f),
            level("shadow", "Shadows", "Ombres", -2f, 4f, 0.5f, 10f),
            choice("dr", "Dynamic range", "Plage dynamique", "dr"),
        ),
        model.tr("Color", "Couleur") to listOfNotNull(
            if (mono) null else level("color", "Color", "Couleur", -4f, 4f, scale = 10f),
            if (mono) level("mono_wc", "Warm / cool", "Chaud / froid", -18f, 18f, scale = 10f) else null,
            if (mono) level("mono_mg", "Magenta / green", "Magenta / vert", -18f, 18f, scale = 10f) else null,
            choice("wb", "White balance", "Balance des blancs", "wb"),
            if (kelvin) level("wb_kelvin", "Temperature", "Température", 2500f, 10000f, 100f, unit = " K") else null,
            level("wb_r", "Red shift", "Rouge", -9f, 9f),
            level("wb_b", "Blue shift", "Bleu", -9f, 9f),
        ),
        "Film" to listOf(
            Setting.Choice("film", "Simulation", "film", menu = true),
            choice("grain", "Grain", "Grain", "grain"),
            choice("chrome", "Color chrome", "Couleur chrome", "strength"),
            choice("chrome_blue", "Chrome blue", "Chrome bleu", "strength"),
            choice("smooth_skin", "Smooth skin", "Peau lisse", "strength"),
        ),
        model.tr("Detail", "Détail") to listOf(
            level("sharpness", "Sharpness", "Netteté", -4f, 4f, scale = 10f),
            level("clarity", "Clarity", "Clarté", -5f, 5f, scale = 10f),
            choice("nr", "Noise reduction", "Réduction du bruit", "nr"),
        ),
    )

    Column(Modifier.fillMaxWidth()) {
        PrimaryTabRow(tab, containerColor = Color.Transparent) {
            groups.forEachIndexed { i, (title, settings) ->
                // Un point : cet onglet change déjà quelque chose à la prise de vue.
                val changed = settings.any { recipe.number(it.key) != null }
                Tab(i == tab, { tab = i }, text = { Text(if (changed) "$title •" else title, maxLines = 1) })
            }
        }
        val scroll = remember(tab) { ScrollState(0) }
        Column(Modifier.fillMaxWidth().height(272.dp).verticalScroll(scroll).padding(horizontal = 20.dp, vertical = 4.dp)) {
            groups[tab].second.forEach { setting ->
                val value = effective(setting.key)
                val reset = model.tr("As shot", "Prise de vue").takeIf { recipe.number(setting.key) != null }
                when (setting) {
                    is Setting.Level -> {
                        val rest = if (setting.key == "wb_kelvin") 5600f else 0f
                        val number = value?.let { it / setting.scale } ?: rest
                        val text = if (setting.step < 1) "%.1f".format(number) else number.roundToInt().toString()
                        NamedSlider(
                            key = setting.key,
                            title = setting.title,
                            shown = (if (number > 0 && setting.from < 0) "+$text" else text) + setting.unit,
                            value = number,
                            range = setting.from..setting.to,
                            step = setting.step,
                            reset = reset,
                            onReset = { set(setting.key, null) },
                            onChange = {
                                sliding(true)
                                val stepped = (it / setting.step).roundToInt() * setting.step
                                set(setting.key, (stepped * setting.scale).roundToInt())
                            },
                            onFinished = { sliding(false) },
                        )
                    }
                    is Setting.Choice -> {
                        SettingName(setting.title, "", reset) { set(setting.key, null) }
                        // La plage dynamique ne dépasse pas celle de la prise de vue.
                        val most = shot?.number("dr")?.takeIf { setting.key == "dr" }
                        val offered = choices.getJSONArray(setting.list).pairs().filter { most == null || it.first <= most }
                        val wanted = value
                        val value = if (most != null && wanted != null) minOf(wanted, most) else wanted
                        if (setting.menu) {
                            Select(offered, value) { set(setting.key, it) }
                        } else {
                            // La liste s'ouvre sur le choix en cours.
                            val row = remember(setting.key) { LazyListState((offered.indexOfFirst { it.first == value } - 1).coerceAtLeast(0)) }
                            LazyRow(state = row, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                items(offered) { (code, name) -> FilterChip(value == code, { set(setting.key, code) }, { Text(name) }) }
                            }
                        }
                        if (most != null && wanted != null && wanted > most) {
                            Text(model.tr("Shot in DR$most: developed in DR$most", "Prise en DR$most : développée en DR$most"), style = MaterialTheme.typography.bodySmall)
                        }
                    }
                }
            }
        }
        TextButton(onClick = more, Modifier.align(Alignment.CenterHorizontally)) { Text(model.tr("Save as a recipe…", "Enregistrer comme recette…")) }
    }
}

/** Une liste déroulante : le choix en cours, et tous les autres au toucher. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun Select(offered: List<Pair<Int, String>>, value: Int?, pick: (Int) -> Unit) {
    var open by remember { mutableStateOf(false) }
    ExposedDropdownMenuBox(open, { open = it }) {
        OutlinedTextField(
            value = offered.firstOrNull { it.first == value }?.second.orEmpty(),
            onValueChange = {},
            modifier = Modifier.fillMaxWidth().menuAnchor(ExposedDropdownMenuAnchorType.PrimaryNotEditable),
            readOnly = true,
            singleLine = true,
            trailingIcon = { ExposedDropdownMenuDefaults.TrailingIcon(open) },
        )
        ExposedDropdownMenu(open, { open = false }) {
            offered.forEach { (code, name) -> DropdownMenuItem(text = { Text(name) }, onClick = { open = false; pick(code) }) }
        }
    }
}
