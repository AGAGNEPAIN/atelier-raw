package app.xrawlab

import java.io.File
import org.json.JSONArray
import org.json.JSONObject

// Les calques, au format du Mac : le cœur Rust lit le même JSON.

/** La forme d'un calque, en fractions de la photo droite ; angles en degrés, sens des aiguilles. */
sealed interface Shape {
    data class Oval(val x: Float = 0.5f, val y: Float = 0.5f, val rx: Float = 0.3f, val ry: Float = 0.35f, val feather: Float = 0.5f, val angle: Float = 0f) : Shape

    /** Plein d'un côté d'une droite, nul de l'autre ; `size` : le fondu, en hauteurs de photo. */
    data class Linear(val x: Float = 0.5f, val y: Float = 0.4f, val angle: Float = 0f, val size: Float = 0.35f) : Shape

    /** Les sujets gardés, par rang ; vide : tous. */
    data class Subject(val picked: List<Int> = emptyList()) : Shape
}

/** `outside` : les réglages vont autour de la zone, pas dedans. */
data class Layer(val shape: Shape, val outside: Boolean = true, val tune: Map<String, Float> = mapOf("exposure" to -1f)) {
    fun json(): JSONObject {
        val (kind, values) = when (shape) {
            is Shape.Oval -> "Oval" to JSONObject().put("x", shape.x.toDouble()).put("y", shape.y.toDouble()).put("rx", shape.rx.toDouble())
                .put("ry", shape.ry.toDouble()).put("feather", shape.feather.toDouble()).put("angle", shape.angle.toDouble())
            is Shape.Linear -> "Linear" to JSONObject().put("x", shape.x.toDouble()).put("y", shape.y.toDouble())
                .put("angle", shape.angle.toDouble()).put("size", shape.size.toDouble())
            is Shape.Subject -> "Subject" to JSONObject().put("picked", JSONArray(shape.picked))
        }
        val tuned = JSONObject()
        tune.forEach { (key, value) -> tuned.put(key, value.toDouble()) }
        return JSONObject().put("shape", JSONObject().put(kind, values)).put("outside", outside).put("tune", tuned)
    }

    companion object {
        fun from(json: JSONObject): Layer {
            val shape = json.getJSONObject("shape")
            val kind = shape.keys().next()
            val v = shape.getJSONObject(kind)
            fun n(key: String) = v.getDouble(key).toFloat()
            val read = when (kind) {
                "Oval" -> Shape.Oval(n("x"), n("y"), n("rx"), n("ry"), n("feather"), n("angle"))
                "Linear" -> Shape.Linear(n("x"), n("y"), n("angle"), n("size"))
                else -> v.getJSONArray("picked").let { list -> Shape.Subject((0 until list.length()).map { list.getInt(it) }) }
            }
            val tune = json.getJSONObject("tune")
            return Layer(read, json.getBoolean("outside"), tune.keys().asSequence().associateWith { tune.getDouble(it).toFloat() })
        }

        fun oval() = Layer(Shape.Oval())

        /** Plein en haut : là où va d'habitude un ciel à retenir. */
        fun linear() = Layer(Shape.Linear(), outside = false)

        fun subject() = Layer(Shape.Subject())
    }
}

fun List<Layer>.json() = JSONArray(map { it.json() })

fun List<Layer>.wantsSubjects() = any { it.shape is Shape.Subject }

/** Le masque d'un sujet trouvé : un octet par pixel, `w` × `h`. */
data class Mask(val file: File, val w: Int, val h: Int) {
    fun json(): JSONObject = JSONObject().put("path", file.absolutePath).put("w", w).put("h", h)
}

/** Ce que la détection a donné pour une photo ; `error` : pourquoi elle a échoué. */
data class Found(val masks: List<Mask>, val error: String? = null)

/** L'imitation des réglages `to` sur une image développée avec `from`. */
data class Look(val shot: JSONObject, val from: JSONObject, val to: JSONObject)

/** Tous gardés : un toucher ne garde que celui-là ; ensuite il ajoute ou retire. */
fun picked(before: List<Int>, hit: Int, count: Int): List<Int> {
    val after = when {
        before.isEmpty() -> if (count > 1) listOf(hit) else before
        hit in before -> before - hit
        else -> before + hit
    }
    return if (after.size == count) emptyList() else after
}
