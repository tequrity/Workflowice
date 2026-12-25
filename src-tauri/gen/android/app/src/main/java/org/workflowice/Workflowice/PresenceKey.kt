package org.workflowice.Workflowice

import android.os.Build
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyInfo
import android.security.keystore.KeyProperties
import android.util.Log
import java.security.GeneralSecurityException
import java.security.KeyFactory
import java.security.KeyPairGenerator
import java.security.KeyStore
import java.security.PrivateKey
import java.security.ProviderException
import java.security.Signature
import java.security.spec.ECGenParameterSpec

private const val TAG = "PresenceKey"
private const val STORE = "AndroidKeyStore"

/**
 * A P-256 key that never leaves the phone's secure hardware and has to be unlocked by the person for every single
 * signature: by a fingerprint or the screen lock code on Android 11+, by a fingerprint only on Android 9 and 10.
 */
internal class PresenceKey(profile: String) {
  private val alias = presenceAlias(profile)
  private val store = KeyStore.getInstance(STORE).apply { load(null) }

  /** Ready to sign one message, as soon as the person unlocks it; `null` if the key is gone or no longer valid. */
  fun signer(): Signature? = try {
    (store.getKey(alias, null) as? PrivateKey)?.let { key ->
      Signature.getInstance("SHA256withECDSA").apply { initSign(key) }
    }
  } catch (e: GeneralSecurityException) {
    // KeyPermanentlyInvalidatedException (another fingerprint, no screen lock any more), or a key that can't be read.
    Log.i(TAG, "the key can't be used: ${e.javaClass.simpleName}")
    null
  }

  /** The public key in the X.509 form. A key that is missing or no longer valid is replaced by a new one. */
  fun public(): ByteArray {
    if (signer() == null) create()
    return store.getCertificate(alias).publicKey.encoded
  }

  fun delete() = store.deleteEntry(alias)

  private fun create() {
    try {
      generate(strongBox = true)
    } catch (e: ProviderException) {
      // Most phones have no separate security chip, and some have one that fails: the processor's protected area then.
      Log.i(TAG, "no StrongBox: ${e.javaClass.simpleName}")
      generate(strongBox = false)
    }
    val key = store.getKey(alias, null) as PrivateKey
    val info = KeyFactory.getInstance(key.algorithm, STORE).getKeySpec(key, KeyInfo::class.java)
    // A phone that ignores the condition would sign for whoever holds it.
    if (!info.isUserAuthenticationRequired || info.userAuthenticationValidityDurationSeconds > 0) {
      delete()
      throw ProviderException("the keystore doesn't ask for the person")
    }
    @Suppress("DEPRECATION") // The replacement needs Android 12.
    if (!info.isInsideSecureHardware) Log.w(TAG, "the key is kept by software")
  }

  private fun generate(strongBox: Boolean) {
    val spec = KeyGenParameterSpec.Builder(alias, KeyProperties.PURPOSE_SIGN)
      .setAlgorithmParameterSpec(ECGenParameterSpec("secp256r1"))
      .setDigests(KeyProperties.DIGEST_SHA256)
      // Without a duration: every signature needs the person anew.
      .setUserAuthenticationRequired(true)
      // Keys that the code opens, too, outlive a new fingerprint: whoever adds one knows the code already.
      .setInvalidatedByBiometricEnrollment(true)
      .setIsStrongBoxBacked(strongBox)
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
      spec.setUserAuthenticationParameters(0, KeyProperties.AUTH_BIOMETRIC_STRONG or KeyProperties.AUTH_DEVICE_CREDENTIAL)
    }
    KeyPairGenerator.getInstance(KeyProperties.KEY_ALGORITHM_EC, STORE).apply { initialize(spec.build()) }.generateKeyPair()
  }
}
