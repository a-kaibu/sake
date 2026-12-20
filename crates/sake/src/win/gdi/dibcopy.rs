//! 行のバイト列と画素の生の値の読み書き (転送とブラシの共用)。
//!
//! 規則は kikizake pixel-32 の実機との三者一致で確かめてある。

use sake_cpu::integer::low_u32;

/// 行のバイト列から画素 `x` の生の値を読む (行の中の位置だけ、向きは見ない)。
///
/// # 契約
/// - 前: なし
/// - 拒む: 行の外の画素なら `None`
/// - 後: 画素の生の値 (形式の幅だけ)
pub(super) fn row_pixel(row: &[u8], x: u32, depth: super::surface::Depth) -> Option<u32> {
    let bits = u32::from(depth.bits());
    if depth.packed() {
        let bit = x.checked_mul(bits)?;
        let byte = usize::try_from(bit / 8).ok()?;
        let shift = 8u32.checked_sub(bit % 8)?.checked_sub(bits)?;
        return Some((u32::from(*row.get(byte)?) >> shift) & depth.mask());
    }
    let size = depth.bytes();
    let at = usize::try_from(x.checked_mul(u32::try_from(size).ok()?)?).ok()?;
    let part = row.get(at..at.checked_add(size)?)?;
    let mut word = [0u8; 4];
    word.get_mut(..part.len())?.copy_from_slice(part);
    Some(u32::from_le_bytes(word))
}

/// 行のバイト列へ画素 `x` の生の値を書く。
///
/// # 契約
/// - 前: なし
/// - 拒む: なし (行の外の画素は書かない)
/// - 後: 画素のバイトだけに形式の幅の値を書く
/// - 変える: row
pub(super) fn row_pixel_put(row: &mut [u8], x: u32, depth: super::surface::Depth, raw: u32) {
    let bits = u32::from(depth.bits());
    if depth.packed() {
        let Some(bit) = x.checked_mul(bits) else { return };
        let Ok(byte) = usize::try_from(bit / 8) else { return };
        let Some(shift) = 8u32.checked_sub(bit % 8).and_then(|rest| rest.checked_sub(bits)) else { return };
        let mask = depth.mask();
        let Ok(value) = u8::try_from((raw & mask) << shift) else { return };
        let Ok(clearing) = u8::try_from(mask << shift) else { return };
        if let Some(cell) = row.get_mut(byte) {
            *cell = (*cell & !clearing) | value;
        }
        return;
    }
    let size = depth.bytes();
    let Ok(at) = usize::try_from(x.wrapping_mul(low_u32(crate::guest::len64(size)))) else { return };
    let word = (raw & depth.mask()).to_le_bytes();
    if let (Some(part), Some(bytes)) = (row.get_mut(at..at.wrapping_add(size)), word.get(..size)) {
        part.copy_from_slice(bytes);
    }
}
