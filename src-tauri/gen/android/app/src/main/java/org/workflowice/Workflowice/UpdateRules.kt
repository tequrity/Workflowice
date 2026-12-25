package org.workflowice.Workflowice

import android.content.pm.PackageInstaller

/** What decides whether an APK may replace this app. [signers] are the SHA-256 digests of the signing certificates. */
internal data class AppPackage(val name: String, val versionCode: Long, val signers: Set<String>)

/**
 * Whether [update] is this same app, signed with the same key and not older. The core has already compared the file with
 * the server's checksum, and Android checks the signature again; this is the app's own check before it asks Android.
 */
internal fun mayReplace(own: AppPackage, update: AppPackage?): Boolean =
  update != null &&
    update.name == own.name &&
    own.signers.isNotEmpty() &&
    update.signers == own.signers &&
    update.versionCode >= own.versionCode

/** How Android ended an installation, by the name the page knows (src/lib/selfUpdate.ts). */
internal enum class InstallEnd(val id: String) {
  DONE("done"),
  CANCELLED("cancelled"),
  FAILED("failed"),
}

/**
 * "Cancel" in Android's window and a block by a package verifier (Play Protect) share the status ABORTED and differ only
 * in the text. Only the user's own refusal counts as cancelled; after anything else the page offers the file.
 */
internal fun installEnd(status: Int, message: String?): InstallEnd = when {
  status == PackageInstaller.STATUS_SUCCESS -> InstallEnd.DONE
  status == PackageInstaller.STATUS_FAILURE_ABORTED && message?.contains("VERIFICATION") != true -> InstallEnd.CANCELLED
  else -> InstallEnd.FAILED
}
