package org.workflowice.Workflowice

import android.webkit.JavascriptInterface
import android.webkit.WebView

/** The page's way to [ScanActivity]: `WfScan.start(…)` opens it, `window.__wfScan(result)` receives the answer. */
class QrScan(private val activity: MainActivity, private val page: WebView) {
  /** The texts come from the page because the app language is chosen in the app, not in Android; so does [dark]. */
  @JavascriptInterface
  fun start(hint: String, cancel: String, dark: Boolean) = activity.runOnUiThread {
    activity.launchActivityForResult(ScanActivity.intent(activity, hint, cancel, dark)) { result ->
      page.evaluateJavascript("window.__wfScan?.(${ScanResult.from(result).toJson()})", null)
    }
  }
}
