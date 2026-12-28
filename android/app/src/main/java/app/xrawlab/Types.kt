package app.xrawlab

import android.net.Uri
import org.json.JSONArray
import org.json.JSONObject

data class Saved(val slot: Int, val summary: String, val recipe: JSONObject)

data class CardPhoto(val id: Long, val name: String, val size: Long, val width: Int, val height: Int) {
    val isRaw get() = name.endsWith(".raf", ignoreCase = true)
}

/** `convert` : mode « conversion RAW » ; sinon l'appareil est un lecteur de carte. */
data class Camera(val model: String, val convert: Boolean)

/** La prise de vue d'un RAF ; `name` : la recette connue la plus proche. */
data class Shot(
    val exposure: String,
    val date: String,
    val recipe: JSONObject,
    val summary: String,
    val name: String?,
    val source: String,
    val differences: String,
) {
    val exact get() = name != null && differences.isEmpty()
}

/** Ce que pèsera et mesurera un JPEG, à peu près. */
data class Weight(val bytes: Long, val width: Int, val height: Int)

/** Un message en bas de l'écran ; `view` : l'image à ouvrir. */
data class Notice(val text: String, val view: Uri? = null)

fun JSONArray?.objects(): List<JSONObject> = if (this == null) emptyList() else (0 until length()).map { getJSONObject(it) }
