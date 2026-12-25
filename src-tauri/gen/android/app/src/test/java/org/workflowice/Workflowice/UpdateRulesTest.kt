package org.workflowice.Workflowice

import android.content.pm.PackageInstaller
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class UpdateRulesTest {
  private val own = AppPackage("org.workflowice.Workflowice", 65_000, setOf("aa"))

  @Test
  fun `a newer build of the same app with the same key may replace it`() =
    assertTrue(mayReplace(own, own.copy(versionCode = 65_001)))

  @Test
  fun `the same version may be installed again`() = assertTrue(mayReplace(own, own.copy()))

  @Test
  fun `an older version is refused`() = assertFalse(mayReplace(own, own.copy(versionCode = 64_999)))

  @Test
  fun `another app is refused`() = assertFalse(mayReplace(own, own.copy(name = "org.example.other")))

  @Test
  fun `another signing key is refused, also next to the right one`() {
    assertFalse(mayReplace(own, own.copy(signers = setOf("bb"))))
    assertFalse(mayReplace(own, own.copy(signers = setOf("aa", "bb"))))
  }

  @Test
  fun `unreadable files and certificates are refused`() {
    assertFalse(mayReplace(own, null))
    assertFalse(mayReplace(own, own.copy(signers = emptySet())))
    assertFalse(mayReplace(own.copy(signers = emptySet()), own.copy(signers = emptySet())))
  }

  @Test
  fun `only the user's own refusal counts as cancelled`() {
    val aborted = PackageInstaller.STATUS_FAILURE_ABORTED
    assertEquals(InstallEnd.CANCELLED, installEnd(aborted, "INSTALL_FAILED_ABORTED: User rejected permissions"))
    assertEquals(InstallEnd.CANCELLED, installEnd(aborted, null))
    assertEquals(InstallEnd.FAILED, installEnd(aborted, "INSTALL_FAILED_VERIFICATION_FAILURE"))
  }

  @Test
  fun `every other status is a success or a failure`() {
    assertEquals(InstallEnd.DONE, installEnd(PackageInstaller.STATUS_SUCCESS, null))
    listOf(
      PackageInstaller.STATUS_FAILURE,
      PackageInstaller.STATUS_FAILURE_BLOCKED,
      PackageInstaller.STATUS_FAILURE_CONFLICT,
      PackageInstaller.STATUS_FAILURE_INCOMPATIBLE,
      PackageInstaller.STATUS_FAILURE_INVALID,
      PackageInstaller.STATUS_FAILURE_STORAGE,
    ).forEach { assertEquals(InstallEnd.FAILED, installEnd(it, null)) }
  }
}
