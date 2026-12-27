package app.xrawlab

import android.content.ContentUris
import android.content.ContentValues
import android.content.Context
import android.content.Intent
import android.database.Cursor
import android.net.Uri
import android.provider.DocumentsContract
import android.provider.DocumentsContract.Document
import android.provider.MediaStore
import java.io.File
import java.io.InputStream

/** Les deux dossiers : les RAF copiés, et les JPEG développés. */
enum class Kind { RAW, JPEG }

data class Photo(val uri: Uri, val name: String, val size: Long) {
    val stem get() = name.substringBeforeLast('.')
}

/**
 * Des dossiers visibles depuis le téléphone : par défaut sous Pictures (la galerie),
 * ou celui que la personne choisit avec le sélecteur d'Android.
 */
class Storage(private val context: Context) {
    private val settings = context.getSharedPreferences("settings", Context.MODE_PRIVATE)
    private val resolver get() = context.contentResolver
    private val images = MediaStore.Images.Media.EXTERNAL_CONTENT_URI

    private fun key(kind: Kind) = if (kind == Kind.RAW) "rawFolder" else "jpegFolder"

    private fun standard(kind: Kind) = if (kind == Kind.RAW) "Pictures/X Raw Lab/RAW/" else "Pictures/X Raw Lab/"

    fun tree(kind: Kind): Uri? = settings.getString(key(kind), null)?.let(Uri::parse)

    fun label(kind: Kind): String =
        tree(kind)?.let { DocumentsContract.getTreeDocumentId(it).substringAfter(':').ifEmpty { "/" } } ?: standard(kind).trimEnd('/')

    /** `null` : revenir au dossier d'origine. */
    fun use(kind: Kind, tree: Uri?) {
        if (tree != null) resolver.takePersistableUriPermission(tree, Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_WRITE_URI_PERMISSION)
        settings.edit().putString(key(kind), tree?.toString()).apply()
    }

    private fun <T : Any> query(uri: Uri, columns: Array<String>, where: String?, args: Array<String>?, row: (Cursor) -> T?): List<T> =
        resolver.query(uri, columns, where, args, null)?.use { cursor ->
            buildList { while (cursor.moveToNext()) row(cursor)?.let { add(it) } }
        }.orEmpty()

    /** Les RAF (ou les JPEG) du dossier, les plus récents d'abord. */
    fun list(kind: Kind): List<Photo> {
        val tree = tree(kind)
        val found = if (tree == null) {
            val columns = arrayOf(MediaStore.MediaColumns._ID, MediaStore.MediaColumns.DISPLAY_NAME, MediaStore.MediaColumns.SIZE)
            query(images, columns, "${MediaStore.MediaColumns.RELATIVE_PATH}=?", arrayOf(standard(kind))) {
                Photo(ContentUris.withAppendedId(images, it.getLong(0)), it.getString(1).orEmpty(), it.getLong(2))
            }
        } else {
            val children = DocumentsContract.buildChildDocumentsUriUsingTree(tree, DocumentsContract.getTreeDocumentId(tree))
            val columns = arrayOf(Document.COLUMN_DOCUMENT_ID, Document.COLUMN_DISPLAY_NAME, Document.COLUMN_SIZE, Document.COLUMN_MIME_TYPE)
            query(children, columns, null, null) {
                if (it.getString(3) == Document.MIME_TYPE_DIR) null
                else Photo(DocumentsContract.buildDocumentUriUsingTree(tree, it.getString(0)), it.getString(1).orEmpty(), it.getLong(2))
            }
        }
        val extensions = if (kind == Kind.RAW) listOf("raf") else listOf("jpg", "jpeg")
        return found.filter { it.name.substringAfterLast('.').lowercase() in extensions }.sortedByDescending { it.name }
    }

    /** Ajoute une copie de `source` : un nom déjà pris est numéroté, rien n'est remplacé. */
    fun save(kind: Kind, source: File, name: String): Uri {
        val clean = File(name).name
        val mime = if (clean.endsWith(".raf", ignoreCase = true)) "image/x-fuji-raf" else "image/jpeg"
        val tree = tree(kind)
        val uri = if (tree == null) {
            resolver.insert(images, ContentValues().apply {
                put(MediaStore.MediaColumns.DISPLAY_NAME, clean)
                put(MediaStore.MediaColumns.MIME_TYPE, mime)
                put(MediaStore.MediaColumns.RELATIVE_PATH, standard(kind))
                put(MediaStore.MediaColumns.IS_PENDING, 1)
            })
        } else {
            val folder = DocumentsContract.buildDocumentUriUsingTree(tree, DocumentsContract.getTreeDocumentId(tree))
            DocumentsContract.createDocument(resolver, folder, mime, clean)
        } ?: throw RuntimeException("${label(kind)}: $clean")
        try {
            resolver.openOutputStream(uri)!!.use { out -> source.inputStream().use { it.copyTo(out) } }
            if (tree == null) resolver.update(uri, ContentValues().apply { put(MediaStore.MediaColumns.IS_PENDING, 0) }, null, null)
        } catch (e: Exception) {
            delete(uri)
            throw e
        }
        return uri
    }

    fun open(uri: Uri): InputStream = resolver.openInputStream(uri)!!

    fun size(uri: Uri): Long = resolver.openFileDescriptor(uri, "r")?.use { it.statSize } ?: -1

    fun delete(uri: Uri) {
        if (DocumentsContract.isDocumentUri(context, uri)) DocumentsContract.deleteDocument(resolver, uri) else resolver.delete(uri, null, null)
    }
}
