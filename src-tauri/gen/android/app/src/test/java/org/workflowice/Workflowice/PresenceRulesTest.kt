package org.workflowice.Workflowice

import androidx.biometric.BiometricManager
import androidx.biometric.BiometricPrompt
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test

class PresenceRulesTest {
  private val label = "workflowice/remote-flow/1 confirm\u0000".toByteArray()
  private val good = label + ByteArray(128) { it.toByte() }

  @Test
  fun onlyAConfirmationIsSigned() {
    assertTrue(isConfirmation(good))
    assertFalse(isConfirmation(ByteArray(0)))
    assertFalse(isConfirmation(label))
    assertFalse(isConfirmation(good.copyOf(good.size - 1)))
    assertFalse(isConfirmation(good + 0))
    for (i in label.indices) assertFalse("byte $i", isConfirmation(good.copyOf().also { it[i] = (it[i] + 1).toByte() }))
    assertFalse(isConfirmation("workflowice/remote-flow/2 confirm\u0000".toByteArray() + ByteArray(128)))
  }

  @Test
  fun theCodeWillDoOnlyWhereEverySignatureCanAskForIt() {
    assertEquals(BiometricManager.Authenticators.BIOMETRIC_STRONG, authenticators(28))
    assertEquals(BiometricManager.Authenticators.BIOMETRIC_STRONG, authenticators(29))
    val both = BiometricManager.Authenticators.BIOMETRIC_STRONG or BiometricManager.Authenticators.DEVICE_CREDENTIAL
    assertEquals(both, authenticators(30))
    assertEquals(both, authenticators(37))
  }

  @Test
  fun aPhoneThatCantConfirmSaysWhatIsMissing() {
    assertNull(obstacle(28, BiometricManager.BIOMETRIC_SUCCESS))
    assertNull(obstacle(29, BiometricManager.BIOMETRIC_STATUS_UNKNOWN))
    // With a PIN but no fingerprint Android 9 can't tell, and such a key can't be made there.
    assertEquals(PresenceEnd.NO_FINGERPRINT, obstacle(28, BiometricManager.BIOMETRIC_STATUS_UNKNOWN))
    assertEquals(PresenceEnd.NO_FINGERPRINT, obstacle(28, BiometricManager.BIOMETRIC_ERROR_NONE_ENROLLED))
    assertEquals(PresenceEnd.UNSUPPORTED, obstacle(28, BiometricManager.BIOMETRIC_ERROR_NO_HARDWARE))
    assertEquals(PresenceEnd.NO_LOCK, obstacle(30, BiometricManager.BIOMETRIC_ERROR_NONE_ENROLLED))
    assertEquals(PresenceEnd.NO_LOCK, obstacle(37, BiometricManager.BIOMETRIC_ERROR_NO_HARDWARE))
    assertEquals(PresenceEnd.UNSUPPORTED, obstacle(37, BiometricManager.BIOMETRIC_ERROR_SECURITY_UPDATE_REQUIRED))
  }

  @Test
  fun everyEndOfTheWindowIsToldApart() {
    val ends = mapOf(
      BiometricPrompt.ERROR_USER_CANCELED to PresenceEnd.CANCELLED,
      BiometricPrompt.ERROR_NEGATIVE_BUTTON to PresenceEnd.CANCELLED,
      BiometricPrompt.ERROR_CANCELED to PresenceEnd.INTERRUPTED,
      BiometricPrompt.ERROR_LOCKOUT to PresenceEnd.LOCKOUT,
      BiometricPrompt.ERROR_LOCKOUT_PERMANENT to PresenceEnd.LOCKOUT_LONG,
      BiometricPrompt.ERROR_NO_DEVICE_CREDENTIAL to PresenceEnd.NO_LOCK,
      BiometricPrompt.ERROR_VENDOR to PresenceEnd.FAILED,
    )
    for ((error, end) in ends) assertEquals("error $error", end, promptEnd(30, error))
    assertEquals(PresenceEnd.NO_FINGERPRINT, promptEnd(28, BiometricPrompt.ERROR_NO_BIOMETRICS))
  }

  @Test
  fun aKeyBelongsToOneProfile() {
    assertEquals("wf.presence.0a1b-2c", presenceAlias("0a1b-2c"))
    for (bad in listOf("", "a/b", "a b", "a".repeat(65))) assertThrows(IllegalArgumentException::class.java) { presenceAlias(bad) }
  }
}
