package org.workflowice.Workflowice

import com.google.zxing.BarcodeFormat
import com.google.zxing.MultiFormatWriter
import com.google.zxing.common.BitMatrix
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test
import kotlin.random.Random

private const val WIDTH = 1920
private const val HEIGHT = 1080
// Cameras pad rows to their own alignment, so the decoder must not assume that a row is as long as the picture.
private const val STRIDE = 1984
private const val PAPER = 225
private const val INK = 35

class QrDecoderTest {
  /** As long as a real pairing string: keys, addresses and a certificate make a dense code. */
  private val pairing = "wfsync1p:" + Random(1).let { r -> (1..900).map { ('a'..'z').random(r) }.joinToString("") }

  private fun code(text: String, format: BarcodeFormat = BarcodeFormat.QR_CODE, width: Int = 800, height: Int = 800) =
    MultiFormatWriter().encode(text, format, width, height)

  /** A camera frame with the code in the middle: gray background, sensor noise, padded rows. */
  private fun frame(code: BitMatrix?): ByteArray {
    val noise = Random(2)
    val luma = ByteArray(STRIDE * HEIGHT)
    for (y in 0 until HEIGHT) for (x in 0 until WIDTH) {
      val cx = x - (WIDTH - (code?.width ?: 0)) / 2
      val cy = y - (HEIGHT - (code?.height ?: 0)) / 2
      val inCode = code != null && cx in 0 until code.width && cy in 0 until code.height
      val shade = if (inCode && code!!.get(cx, cy)) INK else PAPER
      luma[y * STRIDE + x] = (shade + noise.nextInt(-8, 9)).toByte()
    }
    return luma
  }

  private fun read(luma: ByteArray) = decodeQr(luma, STRIDE, WIDTH, HEIGHT)

  @Test
  fun `reads a dense pairing code from a padded noisy frame`() = assertEquals(pairing, read(frame(code(pairing))))

  @Test
  fun `reads a code turned sideways, as when the phone is rotated`() =
    assertEquals(pairing, read(frame(code(pairing).apply { rotate90() })))

  @Test
  fun `strips the whitespace around the text`() = assertEquals("wfsync1p:abc", read(frame(code(" wfsync1p:abc\n"))))

  @Test
  fun `a frame without a code gives nothing`() = assertNull(read(frame(null)))

  @Test
  fun `other barcodes are ignored`() {
    assertNull(read(frame(code("wfsync1p:abc", BarcodeFormat.CODE_128, 900, 300))))
    assertNull(read(frame(code("wfsync1p:abc", BarcodeFormat.AZTEC))))
    assertNull(read(frame(code("wfsync1p:abc", BarcodeFormat.DATA_MATRIX))))
  }

  @Test
  fun `a code with only spaces gives nothing`() = assertNull(read(frame(code("   "))))

  @Test
  fun `a damaged code gives nothing`() {
    val code = code(pairing).apply { setRegion(300, 300, 350, 350) }
    assertNull(read(frame(code)))
  }

  @Test
  fun `a frame shorter than announced gives nothing instead of crashing`() = assertNull(read(ByteArray(STRIDE)))
}
