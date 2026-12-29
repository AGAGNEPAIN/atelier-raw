package app.xrawlab

import android.content.Context
import android.graphics.Bitmap
import com.google.android.gms.common.moduleinstall.ModuleInstall
import com.google.android.gms.common.moduleinstall.ModuleInstallRequest
import com.google.android.gms.tasks.Task
import com.google.mlkit.vision.common.InputImage
import com.google.mlkit.vision.segmentation.subject.SubjectSegmentation
import com.google.mlkit.vision.segmentation.subject.SubjectSegmenterOptions
import kotlin.coroutines.resume
import kotlin.coroutines.resumeWithException
import kotlin.math.roundToInt
import kotlinx.coroutines.delay
import kotlinx.coroutines.suspendCancellableCoroutine

private suspend fun <T> Task<T>.await(): T = suspendCancellableCoroutine { waiting ->
    addOnSuccessListener { waiting.resume(it) }
    addOnFailureListener { waiting.resumeWithException(it) }
}

/**
 * Les sujets de la photo, un masque de la taille de `bitmap` chacun. Le modèle
 * de Google tourne sur le téléphone ; les services Google Play le téléchargent
 * une fois. La photo ne sort pas du téléphone.
 */
internal suspend fun segment(context: Context, bitmap: Bitmap): List<ByteArray> {
    val each = SubjectSegmenterOptions.SubjectResultOptions.Builder().enableConfidenceMask().build()
    val segmenter = SubjectSegmentation.getClient(SubjectSegmenterOptions.Builder().enableMultipleSubjects(each).build())
    try {
        val modules = ModuleInstall.getClient(context)
        suspend fun there() = modules.areModulesAvailable(segmenter).await().areModulesAvailable()
        if (!there()) {
            modules.installModules(ModuleInstallRequest.newBuilder().addApi(segmenter).build()).await()
            var waited = 0
            while (!there() && waited++ < 90) delay(1000)
        }
        val found = segmenter.process(InputImage.fromBitmap(bitmap, 0)).await()
        return found.subjects.mapNotNull { subject ->
            val confidence = subject.confidenceMask ?: return@mapNotNull null
            val whole = ByteArray(bitmap.width * bitmap.height)
            confidence.rewind()
            for (y in 0 until subject.height) {
                for (x in 0 until subject.width) {
                    val value = confidence.get()
                    val (px, py) = subject.startX + x to subject.startY + y
                    if (px < bitmap.width && py < bitmap.height) {
                        whole[py * bitmap.width + px] = (value.coerceIn(0f, 1f) * 255).roundToInt().toByte()
                    }
                }
            }
            whole
        }
    } finally {
        segmenter.close()
    }
}
