package org.workflowice.Workflowice

import android.Manifest
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Bundle
import android.util.Log
import android.util.Size
import android.view.View
import android.widget.Button
import android.widget.TextView
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.appcompat.app.AppCompatActivity
import androidx.appcompat.app.AppCompatDelegate
import androidx.camera.core.CameraSelector
import androidx.camera.core.CameraState
import androidx.camera.core.ImageAnalysis
import androidx.camera.core.ImageProxy
import androidx.camera.core.Preview
import androidx.camera.core.resolutionselector.ResolutionSelector
import androidx.camera.core.resolutionselector.ResolutionStrategy
import androidx.camera.lifecycle.ProcessCameraProvider
import androidx.camera.view.PreviewView
import androidx.core.content.ContextCompat
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import java.util.concurrent.Executors

private const val EXTRA_HINT = "hint"
private const val EXTRA_CANCEL = "cancel"
private const val EXTRA_DARK = "dark"

// A pairing code is dense (over 100 modules a side): at CameraX's default 640×480 its modules would be too small.
private val FRAME_SIZE = Size(1920, 1080)

/**
 * Full-screen QR scanner. Asks for the camera only here, with the explanation already visible behind Android's question,
 * and always finishes with a [ScanResult]. Frames are decoded in memory and never stored.
 */
class ScanActivity : AppCompatActivity() {
  private val decoder = Executors.newSingleThreadExecutor()
  private val permission = registerForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
    if (granted) openCamera() else finishWith(ScanResult(ScanOutcome.DENIED))
  }

  override fun onCreate(savedInstanceState: Bundle?) {
    // The theme chosen in the app may differ from the system one; set before the views are created.
    delegate.localNightMode =
      if (intent.getBooleanExtra(EXTRA_DARK, false)) AppCompatDelegate.MODE_NIGHT_YES else AppCompatDelegate.MODE_NIGHT_NO
    super.onCreate(savedInstanceState)
    if (!packageManager.hasSystemFeature(PackageManager.FEATURE_CAMERA_ANY)) {
      finishWith(ScanResult(ScanOutcome.UNAVAILABLE))
      return
    }
    enableEdgeToEdge()
    setContentView(R.layout.activity_scan)
    findViewById<TextView>(R.id.scan_hint).text = intent.getStringExtra(EXTRA_HINT)
    findViewById<Button>(R.id.scan_cancel).apply {
      text = intent.getStringExtra(EXTRA_CANCEL)
      setOnClickListener { finish() }
    }
    ViewCompat.setOnApplyWindowInsetsListener(findViewById<View>(R.id.scan_controls)) { v, insets ->
      val bars = insets.getInsets(WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.displayCutout())
      v.setPadding(bars.left, bars.top, bars.right, bars.bottom)
      insets
    }
    val granted =
      ContextCompat.checkSelfPermission(this, Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED
    when {
      granted -> openCamera()
      // Recreated while Android's question is open: its answer still arrives, and a second request would be refused.
      savedInstanceState == null -> permission.launch(Manifest.permission.CAMERA)
    }
  }

  override fun onDestroy() {
    decoder.shutdown()
    super.onDestroy()
  }

  private fun openCamera() {
    val opening = ProcessCameraProvider.getInstance(this)
    opening.addListener({
      if (isFinishing || isDestroyed) return@addListener
      try {
        bindCamera(opening.get())
      } catch (e: Exception) {
        // No usable camera despite the declared feature, or the camera service failed: pairing goes on by hand.
        Log.w("ScanActivity", "camera unavailable", e)
        finishWith(ScanResult(ScanOutcome.UNAVAILABLE))
      }
    }, ContextCompat.getMainExecutor(this))
  }

  private fun bindCamera(provider: ProcessCameraProvider) {
    // Some tablets and Chromebooks have only a front camera.
    val lens = listOf(CameraSelector.DEFAULT_BACK_CAMERA, CameraSelector.DEFAULT_FRONT_CAMERA).first(provider::hasCamera)
    val preview = Preview.Builder().build()
    preview.surfaceProvider = findViewById<PreviewView>(R.id.scan_preview).surfaceProvider
    val frames = ImageAnalysis.Builder()
      .setResolutionSelector(
        ResolutionSelector.Builder()
          .setResolutionStrategy(ResolutionStrategy(FRAME_SIZE, ResolutionStrategy.FALLBACK_RULE_CLOSEST_HIGHER_THEN_LOWER))
          .build(),
      )
      .build()
    frames.setAnalyzer(decoder, ::readFrame)
    val camera = provider.bindToLifecycle(this, lens, preview, frames)
    // Disabled by policy or failed while open: without this the user would look at a black screen.
    camera.cameraInfo.cameraState.observe(this) { state ->
      if (state.error?.type == CameraState.ErrorType.CRITICAL) finishWith(ScanResult(ScanOutcome.UNAVAILABLE))
    }
  }

  private fun readFrame(frame: ImageProxy) {
    val text = frame.use {
      val luma = it.planes[0]
      val bytes = ByteArray(luma.buffer.remaining()).also(luma.buffer::get)
      decodeQr(bytes, luma.rowStride, it.width, it.height)
    } ?: return
    runOnUiThread { finishWith(ScanResult(ScanOutcome.SCANNED, text)) }
  }

  /** The first outcome wins: the next frames may hold the same code while the screen is closing. */
  private fun finishWith(result: ScanResult) {
    if (isFinishing) return
    setResult(RESULT_OK, result.toIntent())
    finish()
  }

  companion object {
    fun intent(context: Context, hint: String, cancel: String, dark: Boolean): Intent =
      Intent(context, ScanActivity::class.java)
        .putExtra(EXTRA_HINT, hint)
        .putExtra(EXTRA_CANCEL, cancel)
        .putExtra(EXTRA_DARK, dark)
  }
}
