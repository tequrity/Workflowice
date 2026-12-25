package org.workflowice.Workflowice

import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.provider.Settings
import android.webkit.JavascriptInterface
import android.webkit.WebView
import androidx.core.content.ContextCompat
import org.json.JSONObject

private const val PERMISSION = "android.permission.ACCESS_LOCAL_NETWORK"
private const val ANDROID_17 = 37

/** Older Android versions neither restrict the local network nor know the permission. */
internal fun localNetworkOpen(sdk: Int, granted: Boolean): Boolean = sdk < ANDROID_17 || granted

/**
 * Access to addresses in the local network or a VPN, which Android 17 closes until the user allows it. The page asks
 * for it (src/lib/localNetwork.ts) right before contacting such an address; `window.__wfLocalNetwork(answer)` receives
 * the result.
 */
class LocalNetwork(private val activity: MainActivity, private val page: WebView) {
  @JavascriptInterface
  fun granted(): Boolean = localNetworkOpen(
    Build.VERSION.SDK_INT,
    ContextCompat.checkSelfPermission(activity, PERMISSION) == PackageManager.PERMISSION_GRANTED,
  )

  @JavascriptInterface
  fun ask() = activity.runOnUiThread {
    if (granted()) answer(true) else activity.askPermission(PERMISSION) { answer(granted()) }
  }

  /** The app's page in Android settings: after two refusals Android doesn't show its question any more. */
  @JavascriptInterface
  fun openSettings() = activity.runOnUiThread {
    activity.startActivity(
      Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.parse("package:${activity.packageName}")),
    )
  }

  private fun answer(granted: Boolean) {
    val blocked = !granted && !activity.shouldShowRequestPermissionRationale(PERMISSION)
    val json = JSONObject().put("granted", granted).put("blocked", blocked)
    page.evaluateJavascript("window.__wfLocalNetwork?.($json)", null)
  }
}
