//! ホストへ見せた画面の画素の色 (gui.rs と keptdc.rs が使う)。

use sake::host::Frame;

/// 画面の (x, y) の COLORREF (0x00BBGGRR)。
pub fn color(frame: &Frame, x: u32, y: u32) -> Option<u32> {
    let at = usize::try_from(y.checked_mul(frame.width)?.checked_add(x)?.checked_mul(4)?).ok()?;
    let [blue, green, red, _] = <[u8; 4]>::try_from(frame.shown.pixels().get(at..at.checked_add(4)?)?).ok()?;
    Some(u32::from(blue) << 16 | u32::from(green) << 8 | u32::from(red))
}
