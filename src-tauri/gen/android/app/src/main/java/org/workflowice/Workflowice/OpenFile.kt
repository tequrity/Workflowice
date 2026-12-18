package org.workflowice.Workflowice

import android.app.Activity
import android.app.DownloadManager
import android.content.ActivityNotFoundException
import android.content.ClipData
import android.content.ContentUris
import android.content.ContentValues
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.os.Environment
import android.provider.MediaStore
import android.webkit.JavascriptInterface
import android.webkit.MimeTypeMap
import androidx.core.content.FileProvider
import java.io.File
import java.io.IOException

/**
 * Hands app files to other apps. "Open attachment" and "Share" (log, report): a decrypted temporary copy lives in
 * cache/open and is handed over only through a FileProvider with a temporary permission to read exactly that file. The
 * report is also copied to "Downloads" (MediaStore, no permissions). Paths outside cache/open are rejected, so the page
 * can't hand out arbitrary app files.
 */
class OpenFile(private val activity: Activity) {
  private fun inside(path: String, dir: String): File? {
    val root = File(activity.cacheDir, dir).canonicalFile
    val file = File(path).canonicalFile
    return if (file.path.startsWith(root.path + File.separator) && file.isFile) file else null
  }

  private fun uriOf(file: File): Uri =
    FileProvider.getUriForFile(activity, activity.packageName + ".fileprovider", file)

  private fun start(intent: Intent): Boolean = try {
    activity.runOnUiThread { activity.startActivity(intent) }
    true
  } catch (_: ActivityNotFoundException) {
    false
  }

  @JavascriptInterface
  fun open(path: String, mime: String): Boolean {
    val file = inside(path, "open") ?: return false
    val view = Intent(Intent.ACTION_VIEW).apply {
      setDataAndType(uriOf(file), mime.ifBlank { "application/octet-stream" })
      addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
    }
    return start(Intent.createChooser(view, null))
  }

  /** "Share" a file: mail, messenger, "Save to Files" or Drive; the user picks where. */
  @JavascriptInterface
  fun share(path: String, mime: String): Boolean {
    val file = inside(path, "open") ?: return false
    val uri = uriOf(file)
    val send = Intent(Intent.ACTION_SEND).apply {
      type = mime.ifBlank { "application/octet-stream" }
      putExtra(Intent.EXTRA_STREAM, uri)
      clipData = ClipData.newRawUri(file.name, uri)
      addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
    }
    return start(Intent.createChooser(send, null).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION))
  }

  /**
   * Puts a downloaded app update into "Downloads" and opens that folder, where the user taps the file to install it.
   * The app doesn't open the installer itself: that needs REQUEST_INSTALL_PACKAGES, and Play Protect blocks an app that
   * both downloads and installs APKs as harmful. The name is always the same, so old updates don't pile up. Returns
   * false if the file couldn't be saved, also on Android 9, which has no MediaStore.Downloads (the page then offers
   * "Share").
   */
  @JavascriptInterface
  fun saveUpdate(path: String): Boolean {
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.Q) return false
    val file = inside(path, "open/update") ?: return false
    try {
      put(file, Environment.DIRECTORY_DOWNLOADS, UPDATE_NAME)
    } catch (_: Exception) {
      return false
    }
    // The file is saved even if the phone has no screen for this; the page says where it is.
    start(Intent(DownloadManager.ACTION_VIEW_DOWNLOADS))
    return true
  }

  /**
   * Copies the report into "Downloads/Workflowice/<login>". The core composes the report in cache/open/export/<login>;
   * everything in that folder (the report and its files folder) is copied via MediaStore, which needs no permissions
   * and is visible in "Files". Exporting the same report again replaces its file rather than creating "(1)", so links
   * to files keep working. Returns a path to show to the user, or "" on Android 9, which has no MediaStore.Downloads
   * (the page then offers "Share").
   */
  @JavascriptInterface
  fun saveToDownloads(path: String): String {
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.Q) return ""
    val file = inside(path, "open/export") ?: return ""
    val root = File(activity.cacheDir, "open/export").canonicalFile
    val dir = file.parentFile ?: return ""
    val base = Environment.DIRECTORY_DOWNLOADS + "/Workflowice/" + dir.relativeTo(root).path
    return try {
      dir.walkTopDown().filter { it.isFile }.forEach { f ->
        val rel = f.parentFile!!.relativeTo(dir).path
        put(f, if (rel.isEmpty()) base else "$base/$rel")
      }
      "$base/${file.name}"
    } catch (_: Exception) {
      ""
    }
  }

  private fun put(f: File, folder: String, name: String = f.name) {
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.Q) return
    val resolver = activity.contentResolver
    val collection = MediaStore.Downloads.EXTERNAL_CONTENT_URI
    val rel = "$folder/"
    val existing = resolver.query(
      collection,
      arrayOf(MediaStore.MediaColumns._ID),
      "${MediaStore.MediaColumns.RELATIVE_PATH}=? AND ${MediaStore.MediaColumns.DISPLAY_NAME}=?",
      arrayOf(rel, name),
      null,
    )?.use { c -> if (c.moveToFirst()) ContentUris.withAppendedId(collection, c.getLong(0)) else null }
    // The type Android knows for this extension; otherwise MediaStore would append its own ("report.md.txt").
    val mime = MimeTypeMap.getSingleton().getMimeTypeFromExtension(f.extension.lowercase())
      ?: "application/octet-stream"
    val uri = existing ?: resolver.insert(collection, ContentValues().apply {
      put(MediaStore.MediaColumns.DISPLAY_NAME, name)
      put(MediaStore.MediaColumns.MIME_TYPE, mime)
      put(MediaStore.MediaColumns.RELATIVE_PATH, rel)
    }) ?: throw IOException("MediaStore: ${f.name}")
    (resolver.openOutputStream(uri, "wt") ?: throw IOException("MediaStore: ${f.name}")).use { out ->
      f.inputStream().use { it.copyTo(out) }
    }
  }

  private companion object {
    const val UPDATE_NAME = "Workflowice-update.apk"
  }
}
