package org.workflowice.Workflowice

import android.app.Activity
import android.os.Build
import android.util.Base64
import android.util.Log
import androidx.appcompat.app.AppCompatActivity
import androidx.biometric.BiometricManager
import androidx.biometric.BiometricPrompt
import androidx.core.content.ContextCompat
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import app.tauri.plugin.PluginManager
import java.security.Signature
import java.util.concurrent.Executors

private const val TAG = "Presence"

@InvokeArg
class PresenceKeyArgs {
  lateinit var profile: String
}

@InvokeArg
class PresenceSignArgs {
  lateinit var profile: String
  lateinit var message: String
  lateinit var title: String
  lateinit var text: String
  lateinit var cancel: String
}

/**
 * The hardware key that confirms the person's presence to a computer ([PresenceKey]). Only the core calls this
 * (src-tauri/src/remote/presence.rs): the commands are in no capability, so Tauri refuses them to the page.
 */
@TauriPlugin
class PresencePlugin(private val activity: Activity) : Plugin(activity) {
  private val worker = Executors.newSingleThreadExecutor()

  /** The question on the screen: who waits for its answer and in which window it is. Only on the main thread. */
  private var asking: Pair<Invoke, AppCompatActivity>? = null

  /** The window of a question was rebuilt: Android keeps the question on the screen, though nobody waits for it. */
  private var orphan = false

  private fun obstacle(): PresenceEnd? {
    val sdk = Build.VERSION.SDK_INT
    return obstacle(sdk, BiometricManager.from(activity).canAuthenticate(authenticators(sdk)))
  }

  @Command
  fun state(invoke: Invoke) {
    val answer = JSObject()
    answer.put("problem", obstacle()?.id)
    answer.put("code", codeWorks(Build.VERSION.SDK_INT))
    invoke.resolve(answer)
  }

  @Command
  fun key(invoke: Invoke) {
    val profile = invoke.parseArgs(PresenceKeyArgs::class.java).profile
    obstacle()?.let { return invoke.end(it) }
    work(invoke) { invoke.end(PresenceEnd.CONFIRMED, PresenceKey(profile).public()) }
  }

  @Command
  fun forget(invoke: Invoke) {
    val profile = invoke.parseArgs(PresenceKeyArgs::class.java).profile
    work(invoke) {
      PresenceKey(profile).delete()
      invoke.end(PresenceEnd.CONFIRMED)
    }
  }

  @Command
  fun sign(invoke: Invoke) {
    val args = invoke.parseArgs(PresenceSignArgs::class.java)
    val message = Base64.decode(args.message, Base64.DEFAULT)
    if (!isConfirmation(message)) {
      Log.e(TAG, "not a confirmation, not signed")
      return invoke.end(PresenceEnd.FAILED)
    }
    obstacle()?.let { return invoke.end(it) }
    work(invoke) {
      val signer = PresenceKey(args.profile).signer()
      activity.runOnUiThread { if (signer == null) invoke.end(PresenceEnd.KEY_LOST) else ask(invoke, args, signer, message) }
    }
  }

  private fun ask(invoke: Invoke, args: PresenceSignArgs, signer: Signature, message: ByteArray) {
    // The window of now: Android may have rebuilt it since the app started.
    val window = PluginManager.activity
    // In the background androidx shows nothing and never answers.
    if (window == null || window.isFinishing || window.supportFragmentManager.isStateSaved) return invoke.end(PresenceEnd.INTERRUPTED)
    if (asking != null) return invoke.end(PresenceEnd.BUSY)
    val answers = object : BiometricPrompt.AuthenticationCallback() {
      override fun onAuthenticationSucceeded(result: BiometricPrompt.AuthenticationResult) {
        val unlocked = result.cryptoObject?.signature ?: return finish(invoke, PresenceEnd.FAILED)
        try {
          unlocked.update(message)
          finish(invoke, PresenceEnd.CONFIRMED, unlocked.sign())
        } catch (e: Exception) {
          Log.w(TAG, "sign", e)
          finish(invoke, PresenceEnd.FAILED)
        }
      }

      override fun onAuthenticationError(errorCode: Int, errString: CharSequence) {
        Log.i(TAG, "not confirmed: $errorCode")
        finish(invoke, promptEnd(Build.VERSION.SDK_INT, errorCode))
      }
    }
    asking = invoke to window
    try {
      BiometricPrompt(window, ContextCompat.getMainExecutor(window), answers)
        .authenticate(promptInfo(args), BiometricPrompt.CryptoObject(signer))
    } catch (e: Exception) {
      Log.w(TAG, "ask", e)
      finish(invoke, PresenceEnd.FAILED)
    }
  }

  private fun promptInfo(args: PresenceSignArgs): BiometricPrompt.PromptInfo {
    val sdk = Build.VERSION.SDK_INT
    val info = BiometricPrompt.PromptInfo.Builder()
      .setTitle(args.title)
      .setSubtitle(args.text)
      .setAllowedAuthenticators(authenticators(sdk))
    // With the code allowed Android has its own way out and refuses this button.
    if (!codeWorks(sdk)) info.setNegativeButtonText(args.cancel)
    return info.build()
  }

  override fun onDestroy(activity: AppCompatActivity) {
    val (invoke, window) = asking ?: return
    if (window !== activity) return
    orphan = true
    finish(invoke, PresenceEnd.INTERRUPTED)
  }

  /** Only the new window can take the orphaned question off the screen. */
  override fun onResume(activity: AppCompatActivity) {
    if (!orphan) return
    orphan = false
    BiometricPrompt(activity, ContextCompat.getMainExecutor(activity), object : BiometricPrompt.AuthenticationCallback() {})
      .cancelAuthentication()
  }

  /** The first answer wins. */
  private fun finish(invoke: Invoke, end: PresenceEnd, value: ByteArray? = null) {
    if (asking?.first !== invoke) return
    asking = null
    invoke.end(end, value)
  }

  /** The keystore may take seconds, above all a separate security chip. */
  private fun work(invoke: Invoke, job: () -> Unit) = worker.execute {
    try {
      job()
    } catch (e: Exception) {
      Log.w(TAG, invoke.command, e)
      invoke.end(PresenceEnd.FAILED)
    }
  }

  private fun Invoke.end(end: PresenceEnd, value: ByteArray? = null) {
    val answer = JSObject()
    answer.put("end", end.id)
    answer.put("value", value?.let { Base64.encodeToString(it, Base64.NO_WRAP) } ?: "")
    resolve(answer)
  }
}
