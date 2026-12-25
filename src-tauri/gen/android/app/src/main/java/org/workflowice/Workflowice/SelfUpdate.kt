package org.workflowice.Workflowice

import android.Manifest
import android.annotation.SuppressLint
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.ActivityNotFoundException
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.pm.PackageInfo
import android.content.pm.PackageInstaller
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.provider.Settings
import android.util.Log
import android.webkit.JavascriptInterface
import android.webkit.WebView
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import androidx.core.content.IntentCompat
import androidx.core.content.pm.PackageInfoCompat
import org.json.JSONObject
import java.io.File
import java.io.IOException
import java.security.MessageDigest
import java.util.concurrent.Executors

private const val TAG = "SelfUpdate"
private const val PREFS = "self_update"
private const val NOTICE_TITLE = "title"
private const val NOTICE_TEXT = "text"
private const val NOTICE_GROUP = "group"
private const val CHANNEL = "updates"
private const val NOTICE_ID = 0x7566
private const val COPY_BUFFER = 256 * 1024

/**
 * Installs an update of this app: `WfUpdate.prepare(path)` checks the file and copies it into an installer session,
 * `WfUpdate.commit(…)` hands the session to Android. Two steps, so that the page saves the user's work at the very last
 * moment: Android closes the app as soon as it starts replacing it. `window.__wfUpdate(answer)` receives the progress
 * and the result. Only a file in cache/open/update is accepted, where the core puts an APK it has verified.
 */
class SelfUpdate(private val activity: MainActivity, private val page: WebView) {
  private val installer get() = activity.packageManager.packageInstaller
  private val worker = Executors.newSingleThreadExecutor()
  private var session: Int? = null

  init {
    onStatus = ::status
  }

  /** Whether the user has allowed this app to install packages ("Install unknown apps"). */
  @JavascriptInterface
  fun allowed(): Boolean = activity.packageManager.canRequestPackageInstalls()

  /**
   * Opens Android's screen with that switch and answers `allowed` or `denied` on return. Android may close the app when
   * the switch is turned on; then there is no answer, and the page continues after the next sign-in.
   */
  @JavascriptInterface
  fun askAllowed() = activity.runOnUiThread {
    val screen = Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES, Uri.parse("package:${activity.packageName}"))
    try {
      activity.launchActivityForResult(screen) { answer(if (allowed()) "allowed" else "denied") }
    } catch (_: ActivityNotFoundException) {
      answer("denied")
    }
  }

  /** Android 13+ asks before the first notification; without it nothing leads back after an update. Answers `asked`. */
  @JavascriptInterface
  fun askNotifications() = activity.runOnUiThread {
    val allowed = NotificationManagerCompat.from(activity).areNotificationsEnabled()
    if (allowed || Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) answer("asked")
    else activity.askPermission(Manifest.permission.POST_NOTIFICATIONS) { answer("asked") }
  }

  @JavascriptInterface
  fun prepare(path: String) = worker.execute {
    try {
      val file = updateFile(path)
      if (file == null) {
        answer("gone")
      } else if (!mayReplace(own(), packageOf(file))) {
        answer("refused")
      } else {
        // A session left over from an earlier attempt (its window was never answered) would keep its copy of the APK.
        installer.mySessions.forEach { abandon(it.sessionId) }
        session = fill(file)
        answer("prepared")
      }
    } catch (e: Exception) {
      Log.w(TAG, "prepare", e)
      answer("failed", e.message)
    }
  }

  /**
   * [title] and [text] are for the notification that leads back into the app, [group] is its name in Android's
   * notification settings; the page knows the app's language.
   */
  @JavascriptInterface
  fun commit(title: String, text: String, group: String) = worker.execute {
    val id = session
    session = null
    try {
      if (id == null) throw IOException("no prepared session")
      // On disk before Android kills the process, hence not apply().
      prefs(activity).edit().putString(NOTICE_TITLE, title).putString(NOTICE_TEXT, text)
        .putString(NOTICE_GROUP, group).commit()
      installer.openSession(id).use { it.commit(statusIntent(id).intentSender) }
    } catch (e: Exception) {
      Log.w(TAG, "commit", e)
      prefs(activity).edit().clear().apply()
      answer("failed", e.message)
    }
  }

  /** The user left the update page while the file was being copied. */
  @JavascriptInterface
  fun cancel() = worker.execute {
    session?.let(::abandon)
    session = null
  }

  private fun updateFile(path: String): File? {
    val root = File(activity.cacheDir, "open/update").canonicalFile
    val file = File(path).canonicalFile
    return file.takeIf { it.path.startsWith(root.path + File.separator) && it.isFile }
  }

  private fun fill(file: File): Int {
    val params = PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL).apply {
      setAppPackageName(activity.packageName)
      setSize(file.length())
      setInstallReason(PackageManager.INSTALL_REASON_USER)
      // Android 12+ lets an app replace itself without its window; it may still decide to ask.
      if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
        setRequireUserAction(PackageInstaller.SessionParams.USER_ACTION_NOT_REQUIRED)
      }
    }
    val id = installer.createSession(params)
    try {
      installer.openSession(id).use { s -> copy(file, s) }
    } catch (e: Exception) {
      abandon(id)
      throw e
    }
    return id
  }

  private fun copy(file: File, to: PackageInstaller.Session) {
    val total = file.length()
    to.openWrite("app.apk", 0, total).use { out ->
      file.inputStream().use { input ->
        val buffer = ByteArray(COPY_BUFFER)
        var done = 0L
        var told = 0L
        while (true) {
          val n = input.read(buffer)
          if (n < 0) break
          out.write(buffer, 0, n)
          done += n
          // Twenty steps are enough for the page.
          if ((done - told) * 20 >= total) {
            told = done
            answer(JSONObject().put("state", "preparing").put("done", done).put("total", total))
          }
        }
      }
      to.fsync(out)
    }
  }

  private fun abandon(id: Int) {
    try {
      installer.abandonSession(id)
    } catch (e: Exception) {
      Log.i(TAG, "session $id is already gone: ${e.message}")
    }
  }

  // Mutable because Android writes the result into it; explicit, so nobody else can receive or send it.
  private fun statusIntent(id: Int): PendingIntent {
    val mutable = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) PendingIntent.FLAG_MUTABLE else 0
    val intent = Intent(activity, UpdateReceiver::class.java)
    return PendingIntent.getBroadcast(activity, id, intent, PendingIntent.FLAG_UPDATE_CURRENT or mutable)
  }

  private fun status(result: Intent) {
    val status = result.getIntExtra(PackageInstaller.EXTRA_STATUS, PackageInstaller.STATUS_FAILURE)
    if (status == PackageInstaller.STATUS_PENDING_USER_ACTION) {
      val window = IntentCompat.getParcelableExtra(result, Intent.EXTRA_INTENT, Intent::class.java)
      try {
        activity.startActivity(window ?: throw ActivityNotFoundException("no window to confirm"))
        answer("confirm")
      } catch (e: ActivityNotFoundException) {
        answer("failed", e.message)
      }
      return
    }
    val message = result.getStringExtra(PackageInstaller.EXTRA_STATUS_MESSAGE)
    val end = installEnd(status, message)
    if (end != InstallEnd.DONE) prefs(activity).edit().clear().apply()
    Log.i(TAG, "result $status: $message")
    answer(end.id, message)
  }

  private fun answer(state: String, reason: String? = null) = answer(JSONObject().put("state", state).put("reason", reason))

  /** JSON is also a valid JavaScript literal, so a text from Android cannot break out of the script. */
  private fun answer(json: JSONObject) {
    activity.runOnUiThread { page.evaluateJavascript("window.__wfUpdate?.($json)", null) }
  }

  private fun own(): AppPackage =
    describe(activity.packageManager.getPackageInfo(activity.packageName, CERTIFICATES))

  private fun packageOf(file: File): AppPackage? =
    activity.packageManager.getPackageArchiveInfo(file.path, CERTIFICATES)?.let(::describe)

  @Suppress("DEPRECATION")
  private fun describe(info: PackageInfo): AppPackage {
    val certificates = info.signingInfo?.apkContentsSigners ?: info.signatures ?: emptyArray()
    val signers = certificates.map { c ->
      MessageDigest.getInstance("SHA-256").digest(c.toByteArray()).joinToString("") { "%02x".format(it) }
    }
    return AppPackage(info.packageName, PackageInfoCompat.getLongVersionCode(info), signers.toSet())
  }

  internal companion object {
    // Android 9 reads the certificates of an APK file only when asked with the old flag.
    @Suppress("DEPRECATION")
    @SuppressLint("PackageManagerGetSignatures")
    private const val CERTIFICATES = PackageManager.GET_SIGNING_CERTIFICATES or PackageManager.GET_SIGNATURES

    /** Set while the app's window exists; Android delivers the result to [UpdateReceiver], not to the window. */
    var onStatus: ((Intent) -> Unit)? = null

    /** The window has been opened in this process, that is, already in the new version. */
    private var opened = false

    private fun prefs(context: Context) = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)

    /**
     * Android closes the app to update it and doesn't let it open its window again by itself. A notification is the way
     * back. Android 17 reopens an app that was on screen; its window may come before this, and then there is nothing to
     * show. Without the notification permission nothing is shown, and the page has said so in advance.
     */
    fun showUpdated(context: Context) {
      val saved = prefs(context)
      val title = saved.getString(NOTICE_TITLE, null) ?: return
      val text = saved.getString(NOTICE_TEXT, null)
      val group = saved.getString(NOTICE_GROUP, null) ?: title
      saved.edit().clear().apply()
      if (opened) return
      val manager = NotificationManagerCompat.from(context)
      if (!manager.areNotificationsEnabled()) return
      val open = context.packageManager.getLaunchIntentForPackage(context.packageName) ?: return
      manager.createNotificationChannel(NotificationChannel(CHANNEL, group, NotificationManager.IMPORTANCE_HIGH))
      val notice = NotificationCompat.Builder(context, CHANNEL)
        .setSmallIcon(android.R.drawable.stat_sys_download_done)
        .setContentTitle(title)
        .setContentText(text)
        .setAutoCancel(true)
        .setPriority(NotificationCompat.PRIORITY_HIGH)
        .setContentIntent(PendingIntent.getActivity(context, 0, open, PendingIntent.FLAG_IMMUTABLE))
        .build()
      try {
        manager.notify(NOTICE_ID, notice)
      } catch (e: SecurityException) {
        Log.i(TAG, "no notification permission: ${e.message}")
      }
    }

    /** The app is open again, so the notification has nothing more to say. */
    fun hideUpdated(context: Context) {
      opened = true
      NotificationManagerCompat.from(context).cancel(NOTICE_ID)
    }
  }
}

/** Results of an installation, and "this app has just been replaced", which starts the new version for a moment. */
class UpdateReceiver : BroadcastReceiver() {
  override fun onReceive(context: Context, intent: Intent) {
    if (intent.action == Intent.ACTION_MY_PACKAGE_REPLACED) SelfUpdate.showUpdated(context)
    else SelfUpdate.onStatus?.invoke(intent)
  }
}
