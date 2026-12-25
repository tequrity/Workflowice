package org.workflowice.Workflowice

import android.content.pm.ApplicationInfo
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.view.View
import android.webkit.WebView
import androidx.activity.OnBackPressedCallback
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat

private const val BACK_WAIT_MS = 700L
// Any failure on the page (the function doesn't exist yet, an exception) answers false, i.e. "minimize".
private const val BACK_JS = "(function(){try{return !!(window.__wfBack&&window.__wfBack()===true)}catch(e){return false}})()"

class MainActivity : TauriActivity() {
  private val handler = Handler(Looper.getMainLooper())
  private var page: WebView? = null
  private var keyboard: Boolean? = null
  private var onPermission: (() -> Unit)? = null
  private val permission = registerForActivityResult(ActivityResultContracts.RequestPermission()) {
    onPermission?.invoke()
    onPermission = null
  }

  /** Shows Android's question about [name]; [done] runs when it is answered, or at once if Android won't ask again. */
  fun askPermission(name: String, done: () -> Unit) {
    onPermission = done
    permission.launch(name)
  }

  /** For the page: while the keyboard is open (the `kb-open` class on <html>) the bottom section bar hides. */
  private fun tellKeyboard(open: Boolean) {
    if (keyboard == open) return
    val w = page ?: return
    keyboard = open
    w.evaluateJavascript("document.documentElement.classList.toggle('kb-open', $open)", null)
  }

  override fun onWebViewCreate(webView: WebView) {
    page = webView
    webView.addJavascriptInterface(OpenFile(this), "WfAndroid")
    webView.addJavascriptInterface(QrScan(this, webView), "WfScan")
    webView.addJavascriptInterface(SelfUpdate(this, webView), "WfUpdate")
    webView.addJavascriptInterface(LocalNetwork(this, webView), "WfLocalNetwork")
    webView.addJavascriptInterface(SecureScreen(this), "WfSecure")
    // The release build check on the emulator (android test) drives the page via DevTools. The published app isn't
    // debuggable (the build checks this), so nothing can attach to it.
    if (applicationInfo.flags and ApplicationInfo.FLAG_DEBUGGABLE != 0) WebView.setWebContentsDebuggingEnabled(true)
    // "Back": the app's pages switch by state, not by browser history, so the page is asked first (window.__wfBack,
    // src/lib/back.ts): it closes an open dialog or menu, leaves a nested view, or goes to the previous page. Only if
    // the page didn't handle it (main page, sign-in screen, no response) is the app minimized. It is never closed:
    // shutting down the Tauri engine frees shared resources while background threads (reminders, sync) still use them,
    // which crashes the app. Minimizing also makes it reopen instantly. Added after Tauri's handler, so it fires first.
    onBackPressedDispatcher.addCallback(this, object : OnBackPressedCallback(true) {
      override fun handleOnBackPressed() = askPage(webView)
    })
  }

  /** Asks the page whether it handled "Back"; minimizes the app if there is no answer within [BACK_WAIT_MS]. */
  private fun askPage(webView: WebView) {
    var answered = false
    val fallback = Runnable {
      if (answered) return@Runnable
      answered = true
      leave(webView)
    }
    handler.postDelayed(fallback, BACK_WAIT_MS)
    try {
      webView.evaluateJavascript(BACK_JS) { result ->
        if (answered) return@evaluateJavascript
        answered = true
        handler.removeCallbacks(fallback)
        if (result != "true") leave(webView)
      }
    } catch (e: Exception) {
      if (!answered) {
        answered = true
        handler.removeCallbacks(fallback)
        leave(webView)
      }
    }
  }

  private fun leave(webView: WebView) {
    if (webView.canGoBack()) webView.goBack() else moveTaskToBack(true)
  }

  override fun onCreate(savedInstanceState: Bundle?) {
    enableEdgeToEdge()
    super.onCreate(savedInstanceState)
    SecureScreen.apply(this)
    SelfUpdate.hideUpdated(this)
    // Android 15+ draws the app under the status bar and navigation buttons (edge-to-edge). The page must not go under
    // them, and the keyboard must not cover the chat input. System bar and keyboard insets are handled here, natively,
    // because older WebViews don't know env(safe-area-inset-*).
    val root = findViewById<View>(android.R.id.content)
    ViewCompat.setOnApplyWindowInsetsListener(root) { v, insets ->
      val bars = insets.getInsets(WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.displayCutout() or WindowInsetsCompat.Type.ime())
      v.setPadding(bars.left, bars.top, bars.right, bars.bottom)
      tellKeyboard(insets.isVisible(WindowInsetsCompat.Type.ime()))
      WindowInsetsCompat.CONSUMED
    }
  }
}
