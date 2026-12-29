package app.xrawlab

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.EnterTransition
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.detectTransformGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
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
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Button
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import java.io.File
import kotlinx.coroutines.delay
import org.json.JSONObject

private data class Offer(val title: String, val detail: String, val recipe: JSONObject)

@Composable
private fun OfferCard(offer: Offer, selected: Boolean, onClick: () -> Unit) {
    val scheme = MaterialTheme.colorScheme
    val fill by animateColorAsState(if (selected) scheme.primaryContainer else scheme.surfaceContainerHigh, label = "offer")
    val text = if (selected) scheme.onPrimaryContainer else scheme.onSurface
    Column(
        Modifier.width(150.dp).height(64.dp).clip(RoundedCornerShape(16.dp)).background(fill).clickable(onClick = onClick).padding(horizontal = 12.dp, vertical = 8.dp),
    ) {
        Text(offer.title, style = MaterialTheme.typography.labelLarge, color = text, maxLines = 1, overflow = TextOverflow.Ellipsis)
        Text(offer.detail, style = MaterialTheme.typography.bodySmall, color = text.copy(alpha = 0.7f), maxLines = 2, lineHeight = 14.sp, overflow = TextOverflow.Ellipsis)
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
private fun Viewer(file: File?, retouched: ImageBitmap?, comparing: Boolean, photo: Photo, compare: (Boolean) -> Unit, modifier: Modifier, over: @Composable BoxScope.() -> Unit) {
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
        Picture(file, Modifier.fillMaxSize().graphicsLayer(scaleX = zoom, scaleY = zoom, translationX = shift.x, translationY = shift.y), ContentScale.Fit, Color.Black, fade = false)
        // L'aperçu approché couvre l'image, puis s'efface sur le rendu de l'appareil.
        var last by remember(photo) { mutableStateOf(retouched) }
        retouched?.let { last = it }
        // Pendant la comparaison, il disparaît d'un coup.
        if (!comparing) {
            AnimatedVisibility(retouched != null, enter = EnterTransition.None, exit = fadeOut(tween(260))) {
                last?.let {
                    Image(it, null, Modifier.fillMaxSize().graphicsLayer(scaleX = zoom, scaleY = zoom, translationX = shift.x, translationY = shift.y), contentScale = ContentScale.Fit)
                }
            }
        }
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

/** La photo avec ses calques ; sans eux tant que le calcul n'est pas fini. */
@Composable
private fun dressed(model: Model, photo: Photo, picture: File?, look: Look?, layers: List<Layer>): File? {
    if (picture == null || layers.isEmpty()) return picture
    val found = model.subjects[photo.uri.toString()]
    LaunchedEffect(photo, layers.wantsSubjects()) {
        if (layers.wantsSubjects()) model.findSubjects(photo)
    }
    val worn by produceState<File?>(null, picture, look?.to.toString(), layers, found) {
        value = model.dressed(picture, look, layers, found?.masks.orEmpty())
    }
    return worn ?: picture
}

/** La photo en grand, les recettes dessous, un bouton pour enregistrer. */
@Composable
fun Develop(model: Model, state: Developing, back: () -> Unit, adjust: (Editing) -> Unit) {
    val photo = state.photos[state.shown]
    val recipe = state.recipe
    val asShot = recipe.optString("name").isEmpty() && recipe.keys().asSequence().all { it == "name" || recipe.isNull(it) }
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
    // En attendant l'appareil, les réglages sont imités sur l'image.
    val last = model.latest[photo.uri.toString()]
    val near = remember(photo, recipe.toString(), last, taken, developed) {
        if (developed != null || asShot) null else approximation(last, taken?.recipe, recipe)
    }
    val plain = if (asShot) shot else developed ?: near?.base ?: shot
    // Les calques se posent sur l'image, réglages imités compris, avant le recadrage.
    val layers = model.layers(photo)
    val look = if (developed != null || asShot) null else {
        val from = if (near?.base != null) last?.second else null
        Look(taken?.recipe ?: JSONObject(), from ?: JSONObject().put("name", ""), recipe)
    }
    if (state.layering) {
        LayersScreen(model, photo, developed ?: near?.base ?: shot, look, layers) { chosen ->
            chosen?.let { model.chooseLayers(photo, it) }
            state.layering = false
        }
        return
    }
    // Les deux images restent prêtes : passer de l'une à l'autre ne recalcule rien.
    val finished = cropped(model, dressed(model, photo, plain, look, layers), crop)
    val untouched = cropped(model, shot, crop)
    val visible = if (comparing) untouched else finished
    val approximate = retouched(finished, near?.curves.takeUnless { layers.isNotEmpty() }).takeUnless { comparing }

    // Choisir une recette suffit : l'aperçu se fait seul, une fois le curseur posé.
    LaunchedEffect(photo, recipe.toString(), ready, state.sliding) {
        if (state.sliding) return@LaunchedEffect
        delay(250)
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
        // Pendant les réglages, la barre du haut les valide ou les abandonne.
        if (state.adjusting) {
            Row(Modifier.fillMaxWidth().padding(horizontal = 8.dp).height(56.dp), verticalAlignment = Alignment.CenterVertically) {
                TextButton(onClick = { state.endAdjust(false) }) { Text(model.tr("Cancel", "Annuler")) }
                Text(model.tr("Settings", "Réglages"), Modifier.weight(1f), style = MaterialTheme.typography.titleMedium, textAlign = TextAlign.Center)
                Button(onClick = { state.endAdjust(true) }) { Text(model.tr("Apply", "Valider")) }
            }
        } else {
            Row(Modifier.fillMaxWidth().padding(start = 4.dp, end = 12.dp), verticalAlignment = Alignment.CenterVertically) {
                IconButton(onClick = back) { Icon(painterResource(R.drawable.back), model.tr("Back", "Retour")) }
                Text(photo.name, Modifier.weight(1f), style = MaterialTheme.typography.titleSmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
                Button(onClick = { model.export(state.photos, recipe) }, enabled = ready && model.busy == null) {
                    Text(
                        if (state.photos.size == 1) model.tr("Save", "Enregistrer")
                        else model.tr("Save ${state.photos.size}", "Enregistrer ${state.photos.size}"),
                    )
                }
            }
        }
        Viewer(visible, approximate, comparing, photo, { comparing = it }, Modifier.fillMaxWidth().weight(1f)) {
            Tag(
                when {
                    !comparing && layers.isNotEmpty() -> model.tr("With layers · hold to compare", "Avec calques · maintenir pour comparer")
                    comparing || asShot -> model.tr("Original", "Original")
                    developed != null -> model.tr("Preview · hold to compare", "Aperçu · maintenir pour comparer")
                    approximate != null -> model.tr("Approximate preview", "Aperçu approché")
                    near?.base != null -> model.tr("Previous preview", "Aperçu précédent")
                    else -> model.tr("Original (no preview yet)", "Original (pas encore d'aperçu)")
                },
                Modifier.align(Alignment.TopStart),
            )
            model.busy?.let {
                LinearProgressIndicator(Modifier.fillMaxWidth().align(Alignment.TopCenter))
                Tag(it, Modifier.align(Alignment.TopEnd).padding(top = 4.dp))
            }
            // Sur la photo plutôt qu'en dessous : elle ne lui prend pas de hauteur.
            taken?.let {
                Tag("ⓘ " + model.tr("Shot: ", "Prise de vue : ") + headline(model, it), Modifier.align(Alignment.BottomCenter).clickable { details = true })
            }
        }
        if (state.photos.size > 1 && !state.adjusting) {
            LazyRow(Modifier.padding(top = 6.dp), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                itemsIndexed(state.photos) { index, other ->
                    val small by produceState<File?>(null, other) { value = model.picture(other, 480) }
                    val outline = if (index == state.shown) MaterialTheme.colorScheme.primary else Color.Transparent
                    Picture(cropped(model, small, model.crop(other)), Modifier.width(66.dp).aspectRatio(1.5f).clip(RoundedCornerShape(8.dp)).border(2.dp, outline, RoundedCornerShape(8.dp)).clickable { state.shown = index }, ContentScale.Crop)
                }
            }
        }
        if (state.adjusting) {
            AdjustPanel(model, recipe, taken?.recipe, { state.recipe = it }, { state.sliding = it }, more = { adjusting() })
        } else {
            LazyRow(Modifier.padding(top = 8.dp), horizontalArrangement = Arrangement.spacedBy(8.dp), contentPadding = PaddingValues(horizontal = 12.dp)) {
                items(offers) { offer -> OfferCard(offer, offer.recipe.toString() == recipe.toString()) { state.recipe = offer.recipe } }
            }
            if (!ready) {
                Text(
                    model.tr("To develop: set the camera to USB RAW CONV./BACKUP RESTORE and plug it in again.", "Pour développer : mettez l'appareil en USB RAW CONV./BACKUP RESTORE et rebranchez-le."),
                    Modifier.padding(start = 16.dp, end = 16.dp, top = 8.dp),
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
            // La barre d'outils, comme dans l'éditeur de Google Photos.
            Row(Modifier.fillMaxWidth().padding(vertical = 4.dp), horizontalArrangement = Arrangement.SpaceEvenly) {
                ToolItem(R.drawable.crop, if (crop == null) model.tr("Crop", "Recadrer") else model.tr("Cropped", "Recadrée"), active = crop != null, enabled = shot != null) { state.cropping = true }
                ToolItem(R.drawable.tune, model.tr("Adjust", "Réglages")) { state.adjust() }
                ToolItem(R.drawable.layers, model.tr("Layers", "Calques"), active = layers.isNotEmpty(), enabled = shot != null) { state.layering = true }
                FormatTool(model, photo, recipe, state.photos.size)
            }
        }
    }
    taken?.let { if (details) ShotSheet(model, it, { state.adjust() }) { details = false } }
}
