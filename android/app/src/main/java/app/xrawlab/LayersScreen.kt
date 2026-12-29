package app.xrawlab

import android.graphics.BitmapFactory
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.ScrollState
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilterChip
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.PrimaryTabRow
import androidx.compose.material3.SegmentedButton
import androidx.compose.material3.SegmentedButtonDefaults
import androidx.compose.material3.SingleChoiceSegmentedButtonRow
import androidx.compose.material3.Tab
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.graphics.drawscope.rotate
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import java.io.File
import kotlin.math.abs
import kotlin.math.atan2
import kotlin.math.cos
import kotlin.math.hypot
import kotlin.math.min
import kotlin.math.roundToInt
import kotlin.math.sin
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.conflate
import kotlinx.coroutines.withContext

/** Un curseur d'un calque : `rest` est sa valeur sans effet. */
private class Level(val key: String, val title: String, val from: Float, val to: Float, val step: Float, val rest: Float = 0f)

private fun Layer.value(level: Level): Float = when (level.key) {
    "feather" -> (shape as Shape.Oval).feather * 100
    "size" -> (shape as Shape.Linear).size * 100
    else -> tune[level.key] ?: level.rest
}

private fun Layer.with(level: Level, value: Float): Layer = when (level.key) {
    "feather" -> copy(shape = (shape as Shape.Oval).copy(feather = value / 100))
    "size" -> copy(shape = (shape as Shape.Linear).copy(size = value / 100))
    else -> copy(tune = if (value == level.rest) tune - level.key else tune + (level.key to value))
}

/** Les curseurs, rangés par onglet comme sur le Mac ; `Forme` en plus pour l'ovale et le dégradé. */
private fun tabs(model: Model, shape: Shape): List<Pair<String, List<Level>>> {
    fun level(key: String, en: String, fr: String, from: Float = -100f, to: Float = 100f, step: Float = 5f, rest: Float = 0f) =
        Level(key, model.tr(en, fr), from, to, step, rest)
    val light = listOf(
        level("exposure", "Exposure", "Exposition", -3f, 3f, 0.1f),
        level("contrast", "Contrast", "Contraste"),
        level("highlights", "Highlights", "Hautes lumières"),
        level("shadows", "Shadows", "Ombres"),
        level("whites", "Whites", "Blancs"),
        level("blacks", "Blacks", "Noirs"),
    )
    val color = listOf(
        level("temperature", "Temperature", "Température"),
        level("tint", "Green / magenta", "Vert / magenta"),
        level("color", "Saturation", "Saturation"),
        level("hue", "Hue", "Teinte", -180f, 180f),
    )
    val detail = listOf(
        level("blur", "Blur", "Flou", 0f),
        level("clarity", "Clarity", "Clarté"),
        level("sharpness", "Sharpness", "Netteté"),
        level("dehaze", "Dehaze", "Voile"),
    )
    val form = when (shape) {
        is Shape.Oval -> level("feather", "Soft edge", "Contour doux", 5f, 100f, 5f, 50f)
        is Shape.Linear -> level("size", "Softness", "Douceur", 1f, 150f, 1f, 35f)
        is Shape.Subject -> null
    }
    return listOfNotNull(
        model.tr("Light", "Lumière") to light,
        model.tr("Color", "Couleur") to color,
        model.tr("Detail", "Détail") to detail,
        form?.let { model.tr("Shape", "Forme") to listOf(it) },
    )
}

/** Un genre de calque : son nom, son icône, à quoi il sert. */
private class Kind3(val name: String, val icon: Int, val use: String, val make: () -> Layer)

private fun kinds(model: Model) = listOf(
    Kind3(model.tr("Subject", "Sujet"), R.drawable.subject, model.tr("A person, animal or object, found for you", "Une personne, un animal ou un objet, trouvé tout seul"), Layer::subject),
    Kind3(model.tr("Oval", "Ovale"), R.drawable.oval, model.tr("A round area, a face for example", "Une zone ronde, un visage par exemple"), Layer::oval),
    Kind3(model.tr("Gradient", "Dégradé"), R.drawable.gradient, model.tr("One side of the photo, the sky for example", "Un côté de la photo, le ciel par exemple"), Layer::linear),
)

private fun kindOf(shape: Shape) = when (shape) {
    is Shape.Subject -> 0
    is Shape.Oval -> 1
    is Shape.Linear -> 2
}

/** Ramène un angle entre -`half` et `half`. */
private fun turned(angle: Float, half: Float): Float {
    var a = angle % (2 * half)
    if (a > half) a -= 2 * half
    if (a < -half) a += 2 * half
    return a
}

/** Les axes d'une forme à l'écran : son centre, sa direction et sa perpendiculaire. */
private class Axes(val centre: Offset, degrees: Float) {
    private val radians = Math.toRadians(degrees.toDouble())
    val along = Offset(cos(radians).toFloat(), sin(radians).toFloat())
    val across = Offset(-along.y, along.x)

    fun u(p: Offset) = (p - centre).let { it.x * along.x + it.y * along.y }
    fun v(p: Offset) = (p - centre).let { it.x * across.x + it.y * across.y }
}

private fun at(shown: Rect, x: Float, y: Float) = Offset(shown.left + x * shown.width, shown.top + y * shown.height)

/** Les poignées : 0 déplace, 1 et 2 élargissent, 3 et 4 allongent, 5 tourne. */
private fun handles(shape: Shape, shown: Rect, reach: Float): List<Pair<Int, Offset>> = when (shape) {
    is Shape.Oval -> {
        val axes = Axes(at(shown, shape.x, shape.y), shape.angle)
        val a = shape.rx * shown.width
        val b = shape.ry * shown.height
        listOf(
            0 to axes.centre, 1 to axes.centre + axes.along * a, 2 to axes.centre - axes.along * a,
            3 to axes.centre + axes.across * b, 4 to axes.centre - axes.across * b, 5 to axes.centre - axes.across * (b + reach),
        )
    }
    is Shape.Linear -> {
        val axes = Axes(at(shown, shape.x, shape.y), shape.angle)
        val half = shape.size * shown.height / 2
        listOf(0 to axes.centre, 3 to axes.centre + axes.across * half, 4 to axes.centre - axes.across * half, 5 to axes.centre + axes.along * (reach * 2.5f))
    }
    is Shape.Subject -> emptyList()
}

/** La forme quand la poignée `handle` est tirée de `from` à `to`. */
private fun pulled(start: Shape, handle: Int, shown: Rect, from: Offset, to: Offset): Shape {
    fun moved(x: Float, y: Float) = (x + (to.x - from.x) / shown.width).coerceIn(0f, 1f) to (y + (to.y - from.y) / shown.height).coerceIn(0f, 1f)
    fun bearing(centre: Offset, p: Offset) = Math.toDegrees(atan2(p.y - centre.y, p.x - centre.x).toDouble()).toFloat()
    return when (start) {
        is Shape.Oval -> {
            val axes = Axes(at(shown, start.x, start.y), start.angle)
            when (handle) {
                0 -> moved(start.x, start.y).let { start.copy(x = it.first, y = it.second) }
                1, 2 -> start.copy(rx = (abs(axes.u(to)) / shown.width).coerceIn(0.03f, 1.5f))
                3, 4 -> start.copy(ry = (abs(axes.v(to)) / shown.height).coerceIn(0.03f, 1.5f))
                else -> start.copy(angle = turned(start.angle + bearing(axes.centre, to) - bearing(axes.centre, from), 90f))
            }
        }
        is Shape.Linear -> {
            val axes = Axes(at(shown, start.x, start.y), start.angle)
            when (handle) {
                0 -> moved(start.x, start.y).let { start.copy(x = it.first, y = it.second) }
                3, 4 -> start.copy(size = (2 * abs(axes.v(to)) / shown.height).coerceIn(0.01f, 1.5f))
                else -> start.copy(angle = turned(start.angle + bearing(axes.centre, to) - bearing(axes.centre, from), 180f))
            }
        }
        is Shape.Subject -> start
    }
}

/** La forme pincée et tournée à deux doigts. */
private fun pinched(start: Shape, shown: Rect, pan: Offset, zoom: Float, degrees: Float): Shape {
    fun moved(x: Float, y: Float) = (x + pan.x / shown.width).coerceIn(0f, 1f) to (y + pan.y / shown.height).coerceIn(0f, 1f)
    return when (start) {
        is Shape.Oval -> moved(start.x, start.y).let {
            start.copy(x = it.first, y = it.second, rx = (start.rx * zoom).coerceIn(0.03f, 1.5f), ry = (start.ry * zoom).coerceIn(0.03f, 1.5f), angle = turned(start.angle + degrees, 90f))
        }
        is Shape.Linear -> moved(start.x, start.y).let {
            start.copy(x = it.first, y = it.second, size = (start.size * zoom).coerceIn(0.01f, 1.5f), angle = turned(start.angle + degrees, 180f))
        }
        is Shape.Subject -> start
    }
}

private fun DrawScope.outline(shape: Shape, shown: Rect) {
    val line = Stroke(1.5.dp.toPx())
    val faint = Color(0x66FFFFFF)
    when (shape) {
        is Shape.Oval -> {
            val centre = at(shown, shape.x, shape.y)
            val a = shape.rx * shown.width
            val b = shape.ry * shown.height
            rotate(shape.angle, centre) {
                drawOval(Color.White, centre - Offset(a, b), Size(2 * a, 2 * b), style = line)
                val k = 1 - shape.feather
                drawOval(faint, centre - Offset(a * k, b * k), Size(2 * a * k, 2 * b * k), style = Stroke(1.dp.toPx()))
                drawLine(faint, centre - Offset(0f, b), centre - Offset(0f, b + 36.dp.toPx()))
            }
        }
        is Shape.Linear -> {
            val axes = Axes(at(shown, shape.x, shape.y), shape.angle)
            val long = axes.along * (shown.width + shown.height)
            val half = axes.across * (shape.size * shown.height / 2)
            drawLine(Color.White, axes.centre - long, axes.centre + long, 1.5.dp.toPx())
            for (edge in listOf(axes.centre + half, axes.centre - half)) drawLine(faint, edge - long, edge + long, 1.dp.toPx())
        }
        is Shape.Subject -> {}
    }
}

/** L'image composée, recalculée à chaque geste ; les états dépassés sont sautés. */
@Composable
private fun composed(model: Model, base: File?, look: Look?, layers: List<Layer>, masks: List<Mask>, red: Int): ImageBitmap? {
    var result by remember { mutableStateOf<ImageBitmap?>(null) }
    val wanted by rememberUpdatedState(Triple(layers, masks, red))
    LaunchedEffect(base, look?.to.toString()) {
        if (base == null) return@LaunchedEffect
        snapshotFlow { wanted }.conflate().collect { (layers, masks, red) ->
            result = withContext(Dispatchers.Default) {
                runCatching {
                    val out = File.createTempFile("compose", ".jpg", model.context.cacheDir)
                    try {
                        compose(base, out, 1440, look, layers, masks, red)
                        BitmapFactory.decodeFile(out.absolutePath)?.asImageBitmap()
                    } finally {
                        out.delete()
                    }
                }.getOrNull()
            } ?: result
        }
    }
    return result
}

/** Les calques d'une photo, au doigt. Rien n'est gardé sans « Valider ». */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun LayersScreen(model: Model, photo: Photo, base: File?, look: Look?, initial: List<Layer>, done: (List<Layer>?) -> Unit) {
    var layers by remember { mutableStateOf(initial) }
    var selected by remember { mutableIntStateOf(initial.lastIndex.coerceAtLeast(0)) }
    var red by remember { mutableStateOf(false) }
    var tab by remember { mutableIntStateOf(0) }
    var shaping by remember { mutableStateOf(false) }
    var adding by remember { mutableStateOf(false) }
    var canvas by remember { mutableStateOf(IntSize.Zero) }
    val plain = remember(base) { base?.let(::upright) }
    val found = model.subjects[photo.uri.toString()]
    val layer = layers.getOrNull(selected)

    LaunchedEffect(photo, layers.wantsSubjects()) {
        if (layers.wantsSubjects()) model.findSubjects(photo)
    }
    val picture = composed(model, base, look, layers, found?.masks.orEmpty(), if (red || shaping) selected else -1) ?: plain

    fun change(next: Layer) {
        layers = layers.toMutableList().also { if (selected in it.indices) it[selected] = next }
    }

    fun add(next: Layer) {
        layers = layers + next
        selected = layers.lastIndex
    }

    /** La place de la photo dans le dessin, avec de la marge pour les poignées. */
    fun placed(margin: Float): Rect {
        val image = plain ?: return Rect.Zero
        val k = min((canvas.width - 2 * margin) / image.width, (canvas.height - 2 * margin) / image.height)
        val size = Size(image.width * k, image.height * k)
        return Rect(Offset((canvas.width - size.width) / 2, (canvas.height - size.height) / 2), size)
    }

    /** Un toucher sur un sujet le garde ou le retire. */
    fun tapped(point: Offset) {
        val current = layers.getOrNull(selected) ?: return
        val shape = current.shape as? Shape.Subject ?: return
        val shown = placed(16f)
        if (found == null || !shown.contains(point)) return
        val hit = found.masks.indexOfFirst { mask ->
            val x = ((point.x - shown.left) / shown.width * mask.w).toInt().coerceIn(0, mask.w - 1)
            val y = ((point.y - shown.top) / shown.height * mask.h).toInt().coerceIn(0, mask.h - 1)
            java.io.RandomAccessFile(mask.file, "r").use {
                it.seek((y * mask.w + x).toLong())
                it.read() > 127
            }
        }
        if (hit >= 0) change(current.copy(shape = Shape.Subject(picked(shape.picked, hit, found.masks.size))))
    }

    /** Ce qu'il y a à faire, dit sur la photo. */
    val hint = when (layer?.shape) {
        null -> null
        is Shape.Oval -> model.tr("Drag to move · pinch to resize and turn", "Glissez pour déplacer · deux doigts pour agrandir et tourner")
        is Shape.Linear -> model.tr("Drag to move · pull a line to soften · two fingers to turn", "Glissez pour déplacer · tirez une ligne pour adoucir · deux doigts pour tourner")
        is Shape.Subject -> when {
            found == null -> model.tr("Looking for the subject… (a download may be needed the first time)", "Recherche du sujet… (téléchargement possible la première fois)")
            found.error != null -> found.error
            found.masks.isEmpty() -> model.tr("No subject found in this photo", "Aucun sujet trouvé sur cette photo")
            found.masks.size > 1 -> model.tr("Tap the subjects to keep", "Touchez les sujets à garder")
            else -> model.tr("Subject found", "Sujet trouvé")
        }
    }

    Column(Modifier.fillMaxSize()) {
        Row(Modifier.fillMaxWidth().padding(horizontal = 8.dp).height(56.dp), verticalAlignment = Alignment.CenterVertically) {
            TextButton(onClick = { done(null) }) { Text(model.tr("Cancel", "Annuler")) }
            Text(model.tr("Layers", "Calques"), Modifier.weight(1f), style = MaterialTheme.typography.titleMedium, textAlign = TextAlign.Center)
            Button(onClick = { done(layers) }) { Text(model.tr("Apply", "Valider")) }
        }
        Box(Modifier.fillMaxWidth().weight(1f)) {
            Canvas(
                Modifier.fillMaxSize().onSizeChanged { canvas = it }.pointerInput(plain, selected, found) {
                    awaitEachGesture {
                        val down = awaitFirstDown()
                        val start = layers.getOrNull(selected) ?: return@awaitEachGesture
                        val shown = placed(16.dp.toPx())
                        val near = handles(start.shape, shown, 36.dp.toPx()).minByOrNull { (it.second - down.position).getDistance() }
                        // Loin des poignées, le doigt déplace la forme.
                        val handle = near?.takeIf { (it.second - down.position).getDistance() < 28.dp.toPx() }?.first ?: 0
                        var two: Pair<Offset, Offset>? = null
                        var from = start.shape
                        var moved = 0f
                        var pinching = false
                        while (true) {
                            shaping = start.shape !is Shape.Subject && (pinching || moved > viewConfiguration.touchSlop)
                            val pressed = awaitPointerEvent().changes.filter { it.pressed }
                            if (pressed.isEmpty()) break
                            pressed.forEach { it.consume() }
                            if (pressed.size >= 2) {
                                val now = pressed[0].position to pressed[1].position
                                val first = two
                                if (first == null) {
                                    two = now
                                    from = layers.getOrNull(selected)?.shape ?: from
                                    pinching = true
                                } else {
                                    val a = first.second - first.first
                                    val b = now.second - now.first
                                    val zoom = b.getDistance() / hypot(a.x, a.y).coerceAtLeast(1f)
                                    val degrees = Math.toDegrees((atan2(b.y, b.x) - atan2(a.y, a.x)).toDouble()).toFloat()
                                    val pan = (now.first + now.second - first.first - first.second) / 2f
                                    layers.getOrNull(selected)?.let { change(it.copy(shape = pinched(from, shown, pan, zoom, turned(degrees, 180f)))) }
                                }
                            } else if (!pinching) {
                                val to = pressed[0].position
                                moved = maxOf(moved, (to - down.position).getDistance())
                                if (moved > viewConfiguration.touchSlop) {
                                    layers.getOrNull(selected)?.let { change(it.copy(shape = pulled(start.shape, handle, shown, down.position, to))) }
                                }
                            }
                        }
                        shaping = false
                        if (!pinching && moved <= viewConfiguration.touchSlop) tapped(down.position)
                    }
                },
            ) {
                val image = picture ?: return@Canvas
                val shown = placed(16.dp.toPx())
                drawImage(image, dstOffset = IntOffset(shown.left.roundToInt(), shown.top.roundToInt()), dstSize = IntSize(shown.width.roundToInt(), shown.height.roundToInt()))
                val shape = layer?.shape ?: return@Canvas
                clipRect(shown.left, shown.top, shown.right, shown.bottom) { outline(shape, shown) }
                for ((_, point) in handles(shape, shown, 36.dp.toPx())) {
                    drawCircle(Color(0x99000000), 8.dp.toPx(), point)
                    drawCircle(Color.White, 6.dp.toPx(), point)
                }
            }
            hint?.let { Tag(it, Modifier.align(Alignment.BottomCenter)) }
            if (layer != null) {
                FilterChip(
                    red,
                    { red = !red },
                    { Text(model.tr("Show area", "Voir la zone")) },
                    Modifier.align(Alignment.TopEnd).padding(end = 8.dp),
                    leadingIcon = { Icon(painterResource(R.drawable.eye), null, Modifier.size(18.dp)) },
                )
            }
        }

        if (layer == null) {
            // Rien encore : le choix, expliqué.
            Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Text(model.tr("What do you want to retouch?", "Que voulez-vous retoucher ?"), style = MaterialTheme.typography.titleMedium)
                kinds(model).forEach { kind ->
                    Row(
                        Modifier.fillMaxWidth().clip(RoundedCornerShape(16.dp)).background(MaterialTheme.colorScheme.surfaceContainerHigh)
                            .clickable { add(kind.make()) }.padding(16.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(16.dp),
                    ) {
                        Icon(painterResource(kind.icon), null, tint = MaterialTheme.colorScheme.primary)
                        Column {
                            Text(kind.name, style = MaterialTheme.typography.titleSmall)
                            Text(kind.use, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
                        }
                    }
                }
            }
        } else {
            // Les calques de la photo, et de quoi en ajouter ou retirer.
            Row(Modifier.fillMaxWidth().padding(horizontal = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                Row(Modifier.weight(1f).horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                    layers.forEachIndexed { i, one ->
                        val kind = kinds(model)[kindOf(one.shape)]
                        val same = layers.count { kindOf(it.shape) == kindOf(one.shape) }
                        val number = if (same > 1) " ${layers.take(i + 1).count { kindOf(it.shape) == kindOf(one.shape) }}" else ""
                        FilterChip(i == selected, { selected = i }, { Text(kind.name + number) }, leadingIcon = { Icon(painterResource(kind.icon), null, Modifier.size(18.dp)) })
                    }
                    Box {
                        TextButton(onClick = { adding = true }) { Text("+ " + model.tr("Add", "Ajouter")) }
                        DropdownMenu(adding, { adding = false }) {
                            kinds(model).forEach { kind ->
                                DropdownMenuItem(text = { Text(kind.name) }, onClick = { adding = false; add(kind.make()) }, leadingIcon = { Icon(painterResource(kind.icon), null) })
                            }
                        }
                    }
                }
                IconButton(onClick = {
                    layers = layers.filterIndexed { i, _ -> i != selected }
                    selected = selected.coerceAtMost(layers.lastIndex).coerceAtLeast(0)
                }) { Icon(painterResource(R.drawable.delete), model.tr("Delete the layer", "Supprimer le calque")) }
            }

            // Où vont les réglages.
            val sides = when (layer.shape) {
                is Shape.Subject -> model.tr("The subject", "Le sujet") to model.tr("The background", "Le fond")
                is Shape.Oval -> model.tr("Inside", "Dedans") to model.tr("Outside", "Dehors")
                is Shape.Linear -> model.tr("This side", "Ce côté") to model.tr("Other side", "L'autre côté")
            }
            Row(Modifier.fillMaxWidth().padding(horizontal = 16.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                Text(model.tr("Retouch", "Retoucher"), style = MaterialTheme.typography.labelLarge)
                SingleChoiceSegmentedButtonRow(Modifier.weight(1f)) {
                    listOf(sides.first to false, sides.second to true).forEachIndexed { i, (label, outside) ->
                        SegmentedButton(layer.outside == outside, { change(layer.copy(outside = outside)) }, SegmentedButtonDefaults.itemShape(i, 2)) { Text(label, maxLines = 1) }
                    }
                }
            }

            val groups = tabs(model, layer.shape)
            val current = tab.coerceAtMost(groups.lastIndex)
            PrimaryTabRow(current, containerColor = Color.Transparent) {
                groups.forEachIndexed { i, (title, levels) ->
                    // Un point : cet onglet change déjà quelque chose.
                    val changed = levels.any { layer.value(it) != it.rest }
                    Tab(i == current, { tab = i }, text = { Text(if (changed) "$title •" else title) })
                }
            }
            // Tous les curseurs de l'onglet, avec leur nom.
            val scroll = remember(current) { ScrollState(0) }
            Column(Modifier.fillMaxWidth().height(272.dp).verticalScroll(scroll).padding(horizontal = 20.dp, vertical = 4.dp)) {
                groups[current].second.forEach { level ->
                    val value = layer.value(level)
                    val number = if (level.step < 1) "%.1f".format(value) else value.roundToInt().toString()
                    NamedSlider(
                        key = level.key to selected,
                        title = level.title,
                        shown = if (value > 0 && level.from < 0) "+$number" else number,
                        value = value,
                        range = level.from..level.to,
                        step = level.step,
                        reset = model.tr("Reset", "Réinitialiser").takeIf { value != level.rest },
                        onReset = { change(layer.with(level, level.rest)) },
                        onChange = {
                            // Sans les restes du calcul en virgule.
                            val stepped = (it / level.step).roundToInt() * (level.step * 10).roundToInt() / 10f
                            layers.getOrNull(selected)?.let { now -> change(now.with(level, stepped)) }
                        },
                    )
                }
            }
        }
    }
}
