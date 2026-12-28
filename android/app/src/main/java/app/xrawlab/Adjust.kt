package app.xrawlab

import androidx.compose.animation.animateContentSize
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.material3.Button
import androidx.compose.material3.FilterChip
import androidx.compose.material3.MaterialTheme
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
import androidx.compose.ui.unit.dp
import kotlin.math.roundToInt
import org.json.JSONArray
import org.json.JSONObject

private sealed interface Setting {
    val key: String
    val title: String

    /** Un curseur, de `from` à `to` ; `scale` : unités de l'appareil pour 1 affiché. */
    data class Level(override val key: String, override val title: String, val from: Float, val to: Float, val step: Float, val scale: Float, val unit: String = "") : Setting

    /** Un choix parmi la liste `list` du cœur. */
    data class Choice(override val key: String, override val title: String, val list: String) : Setting
}

private fun JSONObject.number(key: String): Int? = if (isNull(key)) null else optInt(key)

private fun JSONArray.pairs(): List<Pair<Int, String>> = (0 until length()).map { getJSONArray(it).getInt(0) to getJSONArray(it).getString(1) }

/**
 * Les réglages sous la photo, un à la fois, comme dans Google Photos : la photo
 * reste visible et réagit pendant qu'on bouge le curseur.
 */
@Composable
fun AdjustPanel(model: Model, recipe: JSONObject, shot: JSONObject?, change: (JSONObject) -> Unit, sliding: (Boolean) -> Unit, more: () -> Unit, done: () -> Unit) {
    var chosen by remember { mutableStateOf("exposure") }
    val choices = model.choices
    fun effective(key: String) = recipe.number(key) ?: shot?.number(key)
    val film = effective("film")
    val mono = choices.getJSONArray("monochrome").let { list -> (0 until list.length()).any { list.getInt(it) == film } }
    val kelvin = effective("wb") == choices.getInt("kelvin")
    fun level(key: String, en: String, fr: String, from: Float, to: Float, step: Float = 1f, scale: Float = 1f, unit: String = "") =
        Setting.Level(key, model.tr(en, fr), from, to, step, scale, unit)
    fun choice(key: String, en: String, fr: String, list: String) = Setting.Choice(key, model.tr(en, fr), list)

    // D'abord ceux que l'aperçu imite tout de suite.
    val settings = listOfNotNull(
        level("exposure", "Exposure", "Exposition", -2f, 3f, 1f / 3, 1000f, " EV"),
        level("highlight", "Highlights", "Hautes lumières", -2f, 4f, 0.5f, 10f),
        level("shadow", "Shadows", "Ombres", -2f, 4f, 0.5f, 10f),
        if (mono) null else level("color", "Color", "Couleur", -4f, 4f, scale = 10f),
        choice("wb", "White balance", "Balance des blancs", "wb"),
        if (kelvin) level("wb_kelvin", "Temperature", "Température", 2500f, 10000f, 100f, unit = " K") else null,
        level("wb_r", "Red shift", "Rouge", -9f, 9f),
        level("wb_b", "Blue shift", "Bleu", -9f, 9f),
        choice("film", "Simulation", "Simulation", "film"),
        choice("dr", "Dynamic range", "Plage dynamique", "dr"),
        choice("grain", "Grain", "Grain", "grain"),
        choice("chrome", "Color chrome", "Couleur chrome", "strength"),
        choice("chrome_blue", "Chrome blue", "Chrome bleu", "strength"),
        choice("smooth_skin", "Smooth skin", "Peau lisse", "strength"),
        if (mono) level("mono_wc", "Warm / cool", "Chaud / froid", -18f, 18f, scale = 10f) else null,
        if (mono) level("mono_mg", "Magenta / green", "Magenta / vert", -18f, 18f, scale = 10f) else null,
        level("sharpness", "Sharpness", "Netteté", -4f, 4f, scale = 10f),
        level("clarity", "Clarity", "Clarté", -5f, 5f, scale = 10f),
        choice("nr", "Noise reduction", "Réduction du bruit", "nr"),
    )
    val setting = settings.firstOrNull { it.key == chosen } ?: settings.first()
    fun set(key: String, value: Int?) = change(JSONObject(recipe.toString()).put(key, value ?: JSONObject.NULL))

    Column(Modifier.fillMaxWidth().animateContentSize()) {
        val changed = recipe.number(setting.key) != null
        val value = effective(setting.key)
        Row(Modifier.fillMaxWidth().padding(horizontal = 20.dp).height(40.dp), verticalAlignment = Alignment.CenterVertically) {
            val shown = when {
                setting !is Setting.Level -> ""
                setting.key == "wb_kelvin" -> "${value ?: 5600}${setting.unit}"
                else -> {
                    val number = (value ?: 0) / setting.scale
                    val text = if (setting.step < 1) "%.1f".format(number) else number.roundToInt().toString()
                    (if (number > 0) "+$text" else text) + setting.unit
                }
            }
            Text("${setting.title}  $shown", Modifier.weight(1f), style = MaterialTheme.typography.titleSmall)
            if (changed) TextButton(onClick = { set(setting.key, null) }) { Text(model.tr("As shot", "Prise de vue")) }
        }
        when (setting) {
            is Setting.Level -> {
                val start = if (setting.key == "wb_kelvin") 5600f else 0f
                Slider(
                    value = (value?.let { it / setting.scale } ?: start).coerceIn(setting.from, setting.to),
                    onValueChange = {
                        sliding(true)
                        val stepped = (it / setting.step).roundToInt() * setting.step
                        set(setting.key, (stepped * setting.scale).roundToInt())
                    },
                    onValueChangeFinished = { sliding(false) },
                    modifier = Modifier.padding(horizontal = 20.dp),
                    valueRange = setting.from..setting.to,
                )
            }
            is Setting.Choice -> Row(Modifier.horizontalScroll(rememberScrollState()).padding(horizontal = 12.dp).height(48.dp), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                choices.getJSONArray(setting.list).pairs().forEach { (code, name) ->
                    FilterChip(value == code, { set(setting.key, code) }, { Text(name) })
                }
            }
        }
        Row(Modifier.horizontalScroll(rememberScrollState()).padding(horizontal = 12.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            settings.forEach {
                FilterChip(it.key == setting.key, { chosen = it.key }, { Text(it.title + if (recipe.number(it.key) != null) " •" else "") })
            }
        }
        Row(Modifier.fillMaxWidth().padding(horizontal = 12.dp, vertical = 4.dp), horizontalArrangement = Arrangement.SpaceBetween, verticalAlignment = Alignment.CenterVertically) {
            TextButton(onClick = more) { Text(model.tr("Save as a recipe…", "Enregistrer comme recette…")) }
            Button(onClick = done) { Text(model.tr("Done", "Terminé")) }
        }
    }
}
