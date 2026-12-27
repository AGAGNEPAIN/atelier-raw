package app.xrawlab

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.MaterialTheme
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
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.foundation.gestures.detectTransformGestures
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.sp
import java.io.File
import org.json.JSONObject

private data class Offer(val title: String, val detail: String, val recipe: JSONObject)

@Composable
private fun OfferCard(offer: Offer, selected: Boolean, onClick: () -> Unit) {
    Card(
        Modifier.width(150.dp).height(64.dp).clickable(onClick = onClick),
        border = if (selected) BorderStroke(2.dp, MaterialTheme.colorScheme.primary) else null,
    ) {
        Column(Modifier.padding(horizontal = 10.dp, vertical = 6.dp)) {
            Text(offer.title, style = MaterialTheme.typography.labelLarge, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(offer.detail, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant, maxLines = 2, lineHeight = 14.sp, overflow = TextOverflow.Ellipsis)
        }
    }
}

private fun headline(model: Model, shot: Shot) = when {
    shot.exact -> "${shot.name} (${shot.source})"
    shot.name != null -> model.tr("close to ${shot.name} (${shot.source})", "proche de ${shot.name} (${shot.source})")
    else -> model.tr("custom settings", "réglages personnalisés")
}

/** Ce que le boîtier a appliqué à la prise de vue, comme sur le Mac. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun ShotSheet(model: Model, shot: Shot, adjust: () -> Unit, close: () -> Unit) {
    ModalBottomSheet(onDismissRequest = close, sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)) {
        Column(Modifier.fillMaxWidth().padding(start = 20.dp, end = 20.dp, bottom = 16.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
            Text(model.tr("RECIPE WHEN SHOT", "RECETTE À LA PRISE DE VUE"), style = MaterialTheme.typography.labelMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
            Text(headline(model, shot).replaceFirstChar { it.uppercase() }, style = MaterialTheme.typography.titleMedium, color = MaterialTheme.colorScheme.primary)
            if (shot.differences.isNotEmpty()) {
                Text(model.tr("Differs: ${shot.differences}", "Diffère : ${shot.differences}"))
            }
            Text(shot.summary)
            val conditions = listOf(shot.exposure, shot.date).filter { it.isNotEmpty() }.joinToString(" · ")
            Text(conditions, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
            Button(onClick = { close(); adjust() }, Modifier.fillMaxWidth().padding(top = 8.dp)) { Text(model.tr("See and adjust the settings", "Voir et ajuster les réglages")) }
        }
    }
}

/** La photo : on zoome à deux doigts, on la déplace, un appui long montre l'original. */
@Composable
private fun Viewer(file: File?, photo: Photo, compare: (Boolean) -> Unit, modifier: Modifier, over: @Composable BoxScope.() -> Unit) {
    var zoom by remember(photo) { mutableFloatStateOf(1f) }
    var shift by remember(photo) { mutableStateOf(Offset.Zero) }
    var size by remember { mutableStateOf(IntSize.Zero) }

    /** La photo agrandie ne quitte jamais son cadre. */
    fun within(offset: Offset, scale: Float): Offset {
        val x = size.width * (scale - 1) / 2
        val y = size.height * (scale - 1) / 2
        return Offset(offset.x.coerceIn(-x, x), offset.y.coerceIn(-y, y))
    }

    /** `point` reste sous les doigts quand l'échelle change. */
    fun scaleAround(point: Offset, scale: Float, pan: Offset) {
        val from = point - Offset(size.width / 2f, size.height / 2f)
        shift = within((shift - from) * (scale / zoom) + from + pan, scale)
        zoom = scale
    }

    Box(
        modifier.clipToBounds().onSizeChanged { size = it }
            .pointerInput(photo) {
                detectTransformGestures { centroid, pan, change, _ -> scaleAround(centroid, (zoom * change).coerceIn(1f, 8f), pan) }
            }
            .pointerInput(photo) {
                detectTapGestures(
                    onDoubleTap = { if (zoom > 1f) scaleAround(it, 1f, Offset.Zero) else scaleAround(it, 3f, Offset.Zero) },
                    onLongPress = { compare(true) },
                    onPress = {
                        tryAwaitRelease()
                        compare(false)
                    },
                )
            },
    ) {
        Picture(file, Modifier.fillMaxSize().graphicsLayer(scaleX = zoom, scaleY = zoom, translationX = shift.x, translationY = shift.y), ContentScale.Fit)
        over()
        if (zoom > 1f) {
            Tag("%.1f×  ✕".format(zoom), Modifier.align(Alignment.TopEnd).clickable { zoom = 1f; shift = Offset.Zero })
        }
    }
}

/** La photo telle qu'elle sera enregistrée ; l'entière tant que le calcul n'est pas fini. */
@Composable
private fun cropped(model: Model, picture: File?, crop: Crop?): File? {
    if (picture == null || crop == null) return picture
    val cut by produceState<File?>(null, picture, crop) { value = model.cut(picture, crop) }
    return cut ?: picture
}

/** La photo en grand, les recettes dessous, un bouton pour enregistrer. */
@Composable
fun Develop(model: Model, state: Developing, adjust: (Editing) -> Unit) {
    val photo = state.photos[state.shown]
    val recipe = state.recipe
    val asShot = recipe.length() <= 1 && recipe.optString("name").isEmpty()
    val ready = model.camera?.convert == true
    val shot by produceState<File?>(null, photo) { value = model.picture(photo, 3120) }
    val developed = model.previews[model.key(photo, recipe)]
    var comparing by remember { mutableStateOf(false) }
    var details by remember { mutableStateOf(false) }
    val taken by produceState<Shot?>(null, photo, model.french, model.slots.toList(), model.library.toList()) { value = model.shot(photo) }
    fun adjusting() = adjust(Editing(recipe, apply = { state.recipe = it }, shot = taken?.recipe))

    val crop = model.crop(photo)
    if (state.cropping) {
        CropScreen(model, developed ?: shot, crop ?: Crop()) { chosen ->
            chosen?.let { model.chooseCrop(photo, it) }
            state.cropping = false
        }
        return
    }
    val visible = cropped(model, if (comparing) shot else developed ?: shot, crop)

    // Choisir une recette suffit : l'aperçu se fait seul.
    LaunchedEffect(photo, recipe, ready) {
        if (ready && !asShot) model.tryOn(photo, recipe)
    }

    val original = Offer(
        model.tr("As shot", "Prise de vue"),
        taken?.let { if (it.exact) "${it.name} · ${it.source}" else it.summary } ?: model.tr("Settings of the photo", "Réglages de la photo"),
        JSONObject().put("name", ""),
    )
    val offers = listOf(original) +
        model.slots.map { Offer("C${it.slot} · ${it.recipe.optString("name")}", it.summary, it.recipe) } +
        model.library.map { Offer(it.recipe.optString("name"), it.summary, it.recipe) }

    Column(Modifier.fillMaxSize(), horizontalAlignment = Alignment.CenterHorizontally) {
        Viewer(visible, photo, { comparing = it }, Modifier.fillMaxWidth().weight(1f)) {
            Tag(
                when {
                    comparing || asShot -> model.tr("Original", "Original")
                    developed != null -> model.tr("Preview · hold to compare", "Aperçu · maintenir pour comparer")
                    else -> model.tr("Original (no preview yet)", "Original (pas encore d'aperçu)")
                },
                Modifier.align(Alignment.TopStart),
            )
            // Sur la photo plutôt qu'en dessous : elle ne lui prend pas de hauteur.
            taken?.let {
                Tag("ⓘ " + model.tr("Shot: ", "Prise de vue : ") + headline(model, it), Modifier.align(Alignment.BottomCenter).clickable { details = true })
            }
        }
        if (state.photos.size > 1) {
            LazyRow(Modifier.padding(top = 6.dp), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                itemsIndexed(state.photos) { index, other ->
                    val small by produceState<File?>(null, other) { value = model.picture(other, 480) }
                    val outline = if (index == state.shown) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.surface
                    Picture(cropped(model, small, model.crop(other)), Modifier.width(66.dp).aspectRatio(1.5f).border(2.dp, outline).clickable { state.shown = index }, ContentScale.Crop)
                }
            }
        }
        LazyRow(Modifier.padding(top = 8.dp), horizontalArrangement = Arrangement.spacedBy(8.dp), contentPadding = PaddingValues(horizontal = 12.dp)) {
            items(offers) { offer -> OfferCard(offer, offer.recipe.toString() == recipe.toString()) { state.recipe = offer.recipe } }
        }
        Column(Modifier.fillMaxWidth().padding(start = 12.dp, end = 12.dp, bottom = 8.dp), horizontalAlignment = Alignment.CenterHorizontally) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                TextButton(onClick = { state.cropping = true }, enabled = shot != null) {
                    Text(if (crop == null) model.tr("✂ Crop", "✂ Recadrer") else model.tr("✂ Cropped", "✂ Recadrée"))
                }
                FormatButton(model, photo, recipe, state.photos.size)
            }
            Button(onClick = { model.export(state.photos, recipe) }, Modifier.fillMaxWidth(), enabled = ready && model.busy == null) {
                Text(
                    if (state.photos.size == 1) model.tr("Save the JPEG", "Enregistrer le JPEG")
                    else model.tr("Save ${state.photos.size} JPEG", "Enregistrer ${state.photos.size} JPEG"),
                )
            }
            if (!ready) {
                Text(
                    model.tr("To develop: set the camera to USB RAW CONV./BACKUP RESTORE and plug it in again.", "Pour développer : mettez l'appareil en USB RAW CONV./BACKUP RESTORE et rebranchez-le."),
                    Modifier.padding(top = 4.dp),
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
        }
    }
    taken?.let { if (details) ShotSheet(model, it, { adjusting() }) { details = false } }
}
