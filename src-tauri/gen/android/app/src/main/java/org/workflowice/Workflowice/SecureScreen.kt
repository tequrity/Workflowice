package org.workflowice.Workflowice

import android.app.Activity
import android.util.Log
import android.view.WindowManager
import android.webkit.JavascriptInterface
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit

private const val WAIT_MS = 2000L

/**
 * Hides the window from screenshots, screen recordings and the list of recent apps while the page shows what others must
 * not see. `WfSecure.set(true)` answers only when it is done, and the page draws after that (src/lib/secureScreen.ts).
 */
class SecureScreen(private val activity: Activity) {
  @JavascriptInterface
  fun set(on: Boolean): Boolean {
    val done = CountDownLatch(1)
    activity.runOnUiThread {
      wanted = on
      apply(activity)
      done.countDown()
    }
    return done.await(WAIT_MS, TimeUnit.MILLISECONDS).also { if (!it) Log.w("SecureScreen", "the window didn't answer") }
  }

  internal companion object {
    /** Outlives the window: Android may rebuild it at any time, and the new one must not start open. */
    private var wanted = false

    fun apply(activity: Activity) {
      if (wanted) activity.window.addFlags(WindowManager.LayoutParams.FLAG_SECURE)
      else activity.window.clearFlags(WindowManager.LayoutParams.FLAG_SECURE)
    }
  }
}
