//! WIC のロックの画素と、描く画像の間の行の写し。

use sake_geom::Point;
use sake_vector::image::Image;

/// 行の幅 `stride` の、形式の画素を `image` の大きさだけ持つ場所のバイト数。
///
/// # 契約
/// - 拒む: 行が幅に足りないか、数が大き過ぎれば `None`
/// - 後: 最後の行の終わりまで @test(sake_d2d1_core::wictarget::tests::rows_come_back)
#[must_use]
pub fn span(image: &Image, stride: u32) -> Option<usize> {
    let [width, height] = image.pixels();
    let row = usize::try_from(width).ok()?.checked_mul(image.format().bytes())?;
    let stride = usize::try_from(stride).ok().filter(|stride| *stride >= row)?;
    let Some(above) = usize::try_from(height).ok()?.checked_sub(1) else { return Some(0) };
    above.checked_mul(stride)?.checked_add(row)
}

/// ロックの画素 `bytes` (行の幅 `stride`) を `image` に写す。
///
/// # 契約
/// - 後: `bytes` の行が `image` の行になる @test(sake_d2d1_core::wictarget::tests::rows_come_back)
pub fn load(image: &mut Image, bytes: &[u8], stride: u32) {
    let [width, _] = image.pixels();
    let Some(row) = usize::try_from(width).ok().and_then(|width| width.checked_mul(image.format().bytes())) else { return };
    let stride = usize::try_from(stride).ok().filter(|stride| *stride != 0);
    for (line, y) in stride.into_iter().flat_map(|stride| bytes.chunks(stride)).zip(0..) {
        if let Some(pixels) = line.get(..row) {
            image.put_row(Point { x: 0, y }, pixels);
        }
    }
}

/// `image` の行を、行の幅 `stride` のロックの画素 `bytes` に写す。行の間のバイトは変えない。
///
/// # 契約
/// - 後: [`load`] の逆 @test(sake_d2d1_core::wictarget::tests::rows_come_back)
pub fn store(image: &Image, bytes: &mut [u8], stride: u32) {
    let [width, _] = image.pixels();
    let Some(stride) = usize::try_from(stride).ok().filter(|stride| *stride != 0) else { return };
    for (line, y) in bytes.chunks_mut(stride).zip(0..) {
        if let Some(pixels) = image.row(Point { x: 0, y }, width)
            && let Some(held) = line.get_mut(..pixels.len())
        {
            held.copy_from_slice(pixels);
        }
    }
}
