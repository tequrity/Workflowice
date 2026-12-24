package org.workflowice.Workflowice

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class LocalNetworkTest {
  @Test
  fun `before Android 17 the local network is open without a permission`() =
    listOf(28, 33, 36).forEach { assertTrue(localNetworkOpen(it, granted = false)) }

  @Test
  fun `from Android 17 on it is open only with the permission`() {
    assertFalse(localNetworkOpen(37, granted = false))
    assertTrue(localNetworkOpen(37, granted = true))
    assertFalse(localNetworkOpen(38, granted = false))
  }
}
