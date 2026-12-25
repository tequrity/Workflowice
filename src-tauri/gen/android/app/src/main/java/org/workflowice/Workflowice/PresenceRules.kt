package org.workflowice.Workflowice

import android.os.Build
import androidx.biometric.BiometricManager
import androidx.biometric.BiometricManager.Authenticators.BIOMETRIC_STRONG
import androidx.biometric.BiometricManager.Authenticators.DEVICE_CREDENTIAL
import androidx.biometric.BiometricPrompt

/** How asking the person ended. [id] is the name the core and the page know it by (src-tauri/src/remote/presence.rs). */
internal enum class PresenceEnd(val id: String) {
  CONFIRMED("confirmed"),
  CANCELLED("cancelled"),
  LOCKOUT("lockout"),
  LOCKOUT_LONG("lockoutLong"),
  NO_LOCK("noLock"),
  NO_FINGERPRINT("noFingerprint"),
  UNSUPPORTED("unsupported"),
  KEY_LOST("keyLost"),
  INTERRUPTED("interrupted"),
  BUSY("busy"),
  FAILED("failed"),
}

/** Before Android 11 a key can't be used once per screen lock code: the code opened it for a while, for anything. */
internal fun codeWorks(sdk: Int): Boolean = sdk >= Build.VERSION_CODES.R

internal fun authenticators(sdk: Int): Int = if (codeWorks(sdk)) BIOMETRIC_STRONG or DEVICE_CREDENTIAL else BIOMETRIC_STRONG

/** What keeps the person from confirming, by the answer of `BiometricManager.canAuthenticate`; `null`: nothing known. */
internal fun obstacle(sdk: Int, canAuthenticate: Int): PresenceEnd? = when (canAuthenticate) {
  BiometricManager.BIOMETRIC_SUCCESS -> null
  // Android 9 knows only fingerprints and says this when there is a screen lock, but none of them.
  BiometricManager.BIOMETRIC_STATUS_UNKNOWN -> if (sdk <= Build.VERSION_CODES.P) PresenceEnd.NO_FINGERPRINT else null
  BiometricManager.BIOMETRIC_ERROR_NONE_ENROLLED -> if (codeWorks(sdk)) PresenceEnd.NO_LOCK else PresenceEnd.NO_FINGERPRINT
  // With the code allowed this means that there is no screen lock on a phone without a fingerprint reader.
  BiometricManager.BIOMETRIC_ERROR_NO_HARDWARE -> if (codeWorks(sdk)) PresenceEnd.NO_LOCK else PresenceEnd.UNSUPPORTED
  BiometricManager.BIOMETRIC_ERROR_HW_UNAVAILABLE -> PresenceEnd.FAILED
  else -> PresenceEnd.UNSUPPORTED
}

/** What an error of Android's window means. */
internal fun promptEnd(sdk: Int, error: Int): PresenceEnd = when (error) {
  BiometricPrompt.ERROR_USER_CANCELED, BiometricPrompt.ERROR_NEGATIVE_BUTTON, BiometricPrompt.ERROR_TIMEOUT -> PresenceEnd.CANCELLED
  // Android took the window away: another app came to the front or the screen went off.
  BiometricPrompt.ERROR_CANCELED -> PresenceEnd.INTERRUPTED
  BiometricPrompt.ERROR_LOCKOUT -> PresenceEnd.LOCKOUT
  BiometricPrompt.ERROR_LOCKOUT_PERMANENT -> PresenceEnd.LOCKOUT_LONG
  BiometricPrompt.ERROR_NO_DEVICE_CREDENTIAL -> PresenceEnd.NO_LOCK
  BiometricPrompt.ERROR_NO_BIOMETRICS -> if (codeWorks(sdk)) PresenceEnd.NO_LOCK else PresenceEnd.NO_FINGERPRINT
  BiometricPrompt.ERROR_HW_NOT_PRESENT -> PresenceEnd.UNSUPPORTED
  else -> PresenceEnd.FAILED
}

private val LABEL = "workflowice/remote-flow/1 confirm\u0000".toByteArray(Charsets.US_ASCII)

// The computer's number, the binding of the connection, the computer's key, this phone's key: 32 bytes each.
private const val FIELDS = 4 * 32

/**
 * Whether these bytes are what confirms presence (`confirm::message` in the core), and nothing else. The key signs
 * nothing else, so that a mistake elsewhere can't turn it into a key for something it was never meant for.
 */
internal fun isConfirmation(message: ByteArray): Boolean =
  message.size == LABEL.size + FIELDS && LABEL.indices.all { message[it] == LABEL[it] }

private const val ALIAS = "wf.presence."
private val PROFILE = Regex("[A-Za-z0-9_-]{1,64}")

/** The name of a profile's key in the keystore, away from the keys of other parts of the app. */
internal fun presenceAlias(profile: String): String {
  require(PROFILE.matches(profile)) { "not a profile id" }
  return ALIAS + profile
}
