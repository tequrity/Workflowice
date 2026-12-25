package org.workflowice.Workflowice

import android.app.Activity
import android.os.Build
import android.util.Log
import android.view.WindowManager
import android.webkit.JavascriptInterface
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit

private const val WAIT_MS = 2000L

/**
 * Hides the window from screenshots, screen recordings and the list of recent apps while the page shows what others must
 * not see, and hides the windows other apps draw over it: they could cover a command or the words to compare. `WfSecure.set(true)` answers only when it is done, and the page draws after that (src/lib/secureScreen.ts).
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
      if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) activity.window.setHideOverlayWindows(wanted)
      // Before Android 12 such windows stay, but a touch that went through one doesn't count.
      else activity.window.decorView.filterTouchesWhenObscured = wanted
    }
  }
}
