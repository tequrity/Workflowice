package org.workflowice.Workflowice

import android.app.Activity
import android.content.Intent
import androidx.activity.result.ActivityResult
import org.json.JSONObject

/** How a scan ended. [id] is the name the page knows it by (src/lib/scan.ts). */
enum class ScanOutcome(val id: String) {
  SCANNED("scanned"),
  CANCELLED("cancelled"),
  DENIED("denied"),
  UNAVAILABLE("unavailable"),
}

private const val EXTRA_OUTCOME = "outcome"
private const val EXTRA_TEXT = "text"

/** The answer [ScanActivity] gives back; [text] is set only for [ScanOutcome.SCANNED]. */
data class ScanResult(val outcome: ScanOutcome, val text: String? = null) {
  fun toIntent(): Intent = Intent().putExtra(EXTRA_OUTCOME, outcome.name).putExtra(EXTRA_TEXT, text)

  /** JSON is also a valid JavaScript literal, so untrusted text cannot break out of the script it is put into. */
  fun toJson(): String = JSONObject().put("outcome", outcome.id).put("text", text).toString()

  companion object {
    /** "Back" and a closed task carry no data: that is a cancelled scan. */
    fun from(result: ActivityResult?): ScanResult {
      val data = result?.data?.takeIf { result.resultCode == Activity.RESULT_OK }
      val outcome = data?.getStringExtra(EXTRA_OUTCOME) ?: return ScanResult(ScanOutcome.CANCELLED)
      return ScanResult(ScanOutcome.valueOf(outcome), data.getStringExtra(EXTRA_TEXT))
    }
  }
}
