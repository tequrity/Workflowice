//! Connection-string QR in the terminal (`./Workflowice.sh server invite`): SSH into the server and scan it with the
//! phone straight from the screen. The colors are always set explicitly to black on white, so the QR reads the same in
//! dark and light terminals (not every camera reads an inverted QR). Two module rows per text line (the "▀" character:
//! top is the foreground color, bottom is the background), so the QR is square and half as tall.

use qrcode::{Color, EcLevel, QrCode};

const QUIET: usize = 2;
const BLACK: &str = "16";
const WHITE: &str = "231";

/// QR width in terminal characters (to warn if the window is narrower).
pub fn width(text: &str) -> Result<usize, String> {
    Ok(code(text)?.width() + 2 * QUIET)
}

fn code(text: &str) -> Result<QrCode, String> {
    QrCode::with_error_correction_level(text.as_bytes(), EcLevel::L)
        .map_err(|e| format!("the string is too long for a QR code: {e}"))
}

pub fn terminal(text: &str) -> Result<String, String> {
    let c = code(text)?;
    let w = c.width();
    let colors = c.to_colors();
    let dark = |x: isize, y: isize| {
        x >= 0
            && y >= 0
            && (x as usize) < w
            && (y as usize) < w
            && colors[y as usize * w + x as usize] == Color::Dark
    };
    let q = QUIET as isize;
    let (from, to) = (-q, w as isize + q);
    let mut out = String::new();
    let mut y = from;
    while y < to {
        for x in from..to {
            let fg = if dark(x, y) { BLACK } else { WHITE };
            let bg = if y + 1 < to && dark(x, y + 1) {
                BLACK
            } else {
                WHITE
            };
            out.push_str(&format!("\x1b[38;5;{fg};48;5;{bg}m\u{2580}"));
        }
        out.push_str("\x1b[0m\n");
        y += 2;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_qr_is_square_with_a_white_border_and_resets_colours_on_every_line() {
        let text = format!("wfsync1:{}", "A".repeat(900));
        let w = width(&text).unwrap();
        let qr = terminal(&text).unwrap();
        let lines: Vec<&str> = qr.lines().collect();
        assert_eq!(lines.len(), w.div_ceil(2), "two module rows per line");
        for l in &lines {
            assert_eq!(l.matches('\u{2580}').count(), w);
            assert!(
                l.ends_with("\x1b[0m"),
                "color doesn't leak into subsequent output"
            );
        }
        // The top row is the quiet zone: white only.
        assert!(!lines[0].contains(&format!("38;5;{BLACK}")));
    }

    #[test]
    fn a_real_connection_line_fits_a_qr() {
        // A connection string with the CA root is about 1–1.5 thousand characters.
        assert!(width(&format!("wfsync1:{}", "x".repeat(1500))).unwrap() < 160);
    }
}
