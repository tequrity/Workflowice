package org.workflowice.Workflowice

import android.annotation.SuppressLint
import android.content.Context
import android.content.pm.PackageInfo
import android.content.pm.PackageManager
import androidx.core.content.pm.PackageInfoCompat
import java.io.File
import java.security.MessageDigest

// Android 9 reads the certificates of an APK file only when asked with the old flag.
@Suppress("DEPRECATION")
@SuppressLint("PackageManagerGetSignatures")
private const val CERTIFICATES = PackageManager.GET_SIGNING_CERTIFICATES or PackageManager.GET_SIGNATURES

/**
 * Whether [file] may replace this app. Every way an update leaves the app asks this first, also when the user installs
 * the file by hand: under another name Android would install it next to this app as a new one.
 */
internal fun isOurUpdate(context: Context, file: File): Boolean {
  val packages = context.packageManager
  val own = describe(packages.getPackageInfo(context.packageName, CERTIFICATES))
  return mayReplace(own, packages.getPackageArchiveInfo(file.path, CERTIFICATES)?.let(::describe))
}

@Suppress("DEPRECATION")
private fun describe(info: PackageInfo): AppPackage {
  val certificates = info.signingInfo?.apkContentsSigners ?: info.signatures ?: emptyArray()
  val signers = certificates.map { c ->
    MessageDigest.getInstance("SHA-256").digest(c.toByteArray()).joinToString("") { "%02x".format(it) }
  }
  return AppPackage(info.packageName, PackageInfoCompat.getLongVersionCode(info), signers.toSet())
}
