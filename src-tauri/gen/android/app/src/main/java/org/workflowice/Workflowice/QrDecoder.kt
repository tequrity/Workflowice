package org.workflowice.Workflowice

import com.google.zxing.BinaryBitmap
import com.google.zxing.PlanarYUVLuminanceSource
import com.google.zxing.common.HybridBinarizer
import com.google.zxing.qrcode.QRCodeReader

/**
 * Text of the QR code in one grayscale frame, or `null` if there is none. Only QR is read: other barcodes that get into
 * view are ignored. The text is untrusted: the app core validates it before using it.
 *
 * @param luma brightness, one byte per pixel, rows padded to [rowStride] bytes
 */
fun decodeQr(luma: ByteArray, rowStride: Int, width: Int, height: Int): String? = try {
  val frame = PlanarYUVLuminanceSource(luma, rowStride, height, 0, 0, width, height, false)
  QRCodeReader().decode(BinaryBitmap(HybridBinarizer(frame))).text.trim().ifEmpty { null }
} catch (_: Exception) {
  // A frame without a readable code is the normal case. ZXing reports it with its own checked exceptions, but a
  // malformed code can also trip its bounds checks, and whatever the camera sees must not crash the app.
  null
}
