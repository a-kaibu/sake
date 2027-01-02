//! WriteSource の解像度と、書く矩形。

use sake_image::{Rect, Size, jpeg_write, png_write};
use sake_num::{Absent, OrAbsent as _};

use super::Asked;
use crate::encoder::{Container, bmp};
use crate::refusal::Refusal;

/// 源の解像度の double の二語ずつを、`container` が覚える解像度にする。書かないなら `None`。
pub(super) fn density(container: Container, [x_low, x_high, y_low, y_high]: [u32; 4]) -> Option<[u32; 2]> {
    let [x, y] = [(x_low, x_high), (y_low, y_high)].map(|(low, high)| {
        let [a, b, c, d] = low.to_le_bytes();
        let [e, f, g, h] = high.to_le_bytes();
        f64::from_le_bytes([a, b, c, d, e, f, g, h])
    });
    match container {
        Container::Bmp => Some([x, y].map(|per_inch| bmp::per_metre(per_inch).absent(Absent::Omitted, 0))),
        Container::Png => Some([png_write::per_metre(x)?, png_write::per_metre(y)?]),
        Container::Jpeg => Some([jpeg_write::density(x)?.into(), jpeg_write::density(y)?.into()]),
        Container::Gif => None,
    }
}

/// 幅 `width` の絵に、源の大きさ `source` の矩形 `asked` を書くときの、源の左端と上端と行の数。
///
/// # 契約
/// - 拒む: 幅が絵の幅に足りないか源からはみ出せば SOURCERECTDOESNOTMATCHDIMENSIONS。源の下の端から下の矩形は `None`
/// - 後: 行の数は矩形の高さと源の残りの高さの小さいほう @test(a_rectangle_is_cut_to_the_picture)
pub(super) fn placed(asked: Asked, source: Size, width: u32) -> Result<Option<Rect>, Refusal> {
    let mismatch = Refusal::SourceRectMismatch;
    let (x, y) = (u32::try_from(asked.x).map_err(|_| mismatch)?, u32::try_from(asked.y).map_err(|_| mismatch)?);
    let taken = u32::try_from(asked.width).map_err(|_| mismatch)?.min(width);
    if taken != width || x.checked_add(taken).is_none_or(|end| end > source.width) {
        return Err(mismatch);
    }
    let Ok(height) = u32::try_from(asked.height) else { return Ok(None) };
    if y >= source.height {
        return Ok(None);
    }
    Ok(Some(Rect { x, y, size: Size { width, height: height.min(source.height.saturating_sub(y)) } }))
}
