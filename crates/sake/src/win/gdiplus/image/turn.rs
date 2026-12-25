//! ゲストのメモリの長方形の画素を、色の並びを替えて写す。

#[cfg(kani)]
mod proofs;

use crate::end::End;
use crate::guest::host_len;
use crate::win::Reply;
use crate::win::ctx::Ctx;
use crate::win::env::abi;
use crate::win::gdiplus::Gdiplus;
use crate::win::gdiplus::image::convert::{self, Way};
use crate::win::gdiplus::image::format::PixelFormat;
use crate::win::gdiplus::image::palette::{Chooser, Palette};
use crate::win::gdiplus::image::sheet::Plane;

/// 写す画素の片側。
#[derive(Debug)]
pub(super) struct Side {
    /// 画素の並び方。
    pub(super) plane: Plane,
    /// 左上の画素。
    pub(super) corner: (u32, u32),
    /// 番号の色を決めるパレット。
    pub(super) palette: Palette,
}

/// 行の中の画素の場所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Spot {
    /// 始めのバイト。
    at: usize,
    /// バイトの数。
    bytes: usize,
    /// バイトの中の、画素の一番下のビット。
    shift: u32,
    /// 画素の使うビット (`shift` だけ右へ動かした後)。
    mask: u8,
}

/// `index` 番目の画素の場所。
///
/// # 契約
/// - 拒む: 画素の大きさが無いか、位置が 32 ビットに収まらなければ `None`
/// - 後: 8 ビットより小さい画素はバイトの上のビットから並び、他はバイトの境から始まる @kani(gdiplus_pixels_stay_apart)
///
/// 篩型で絞らない: 位置はどの値でも
#[flux_rs::spec(fn(PixelFormat, u32) -> Option<Spot>)]
fn spot(format: PixelFormat, index: u32) -> Option<Spot> {
    match format.bits() {
        0 => None,
        bits @ 1..8 => {
            let bit = index.checked_mul(bits)?;
            let mask = u8::MAX.checked_shr(8u32.checked_sub(bits)?)?;
            Some(Spot { at: host_len(bit / 8), bytes: 1, shift: 8u32.checked_sub(bits)?.checked_sub(bit % 8)?, mask })
        }
        bits => Some(Spot { at: host_len(index.checked_mul(bits / 8)?), bytes: host_len(bits / 8), shift: 0, mask: u8::MAX }),
    }
}

/// 行 `row` の `index` 番目の画素の値。
///
/// # 契約
/// - 拒む: 行の外なら `None`
/// - 後: 小さい端のバイトから並べた値 @kani(gdiplus_pixels_stay_apart)
///
/// 篩型で絞らない: 位置はどの値でも
#[flux_rs::spec(fn(PixelFormat, &[u8], u32) -> Option<u64>)]
pub(in crate::win::gdiplus) fn pixel(format: PixelFormat, row: &[u8], index: u32) -> Option<u64> {
    let Spot { at, bytes, shift, mask } = spot(format, index)?;
    let mut value = [0; 8];
    for (to, from) in value.iter_mut().zip(row.get(at..at.checked_add(bytes)?)?) {
        *to = from.checked_shr(shift)? & mask;
    }
    Some(u64::from_le_bytes(value))
}

/// 行 `row` の `index` 番目の画素を `value` にする。
///
/// # 契約
/// - 拒む: 行の外なら `None`
/// - 後: その画素は `value` の、画素のビット数の下の方のビット。他の画素は変えない @kani(gdiplus_pixels_stay_apart)
/// - 変える: row
/// - 失敗: 変えうる row — 場所を求めてから書くので、実際には何も変えない
///
/// 篩型で絞らない: 位置と値はどの値でも
#[flux_rs::spec(fn(PixelFormat, &mut [u8], u32, u64) -> Option<()>)]
pub(in crate::win::gdiplus) fn set_pixel(format: PixelFormat, row: &mut [u8], index: u32, value: u64) -> Option<()> {
    let Spot { at, bytes, shift, mask } = spot(format, index)?;
    for (to, from) in row.get_mut(at..at.checked_add(bytes)?)?.iter_mut().zip(value.to_le_bytes()) {
        *to = *to & !mask.checked_shl(shift)? | (from & mask).checked_shl(shift)?;
    }
    Some(())
}

/// パレット `palette` の色の並び `from` の画素を、パレットの無い並び `to` で読めるか。
///
/// # 契約
/// - 後: [`convert::turned`] が読む変換を持てば真 @test(sake::guests gdiphbm::the_default_host_matches_windows)
///
/// 篩型で絞らない: 整数を受け取らない
#[flux_rs::spec(fn(PixelFormat, (PixelFormat, &Palette)) -> bool)]
pub(super) fn reads_as(to: PixelFormat, from: (PixelFormat, &Palette)) -> bool {
    convert::turned(Way::Read, from, to, 0, |_| None).is_some()
}

/// `from` の画素を、幅と高さが `size` の長方形だけ `to` へ写す。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 変換できる並びの組なら写して真、できなければ何も写さずに偽。行の端のバイトの長方形の外の画素は、同じ並びをバイトの境から読むときは続きの画素を写し、他は変えない。触れられなければ access violation の答え @test(sake::guests gdiplock::the_default_host_matches_windows) @test(sake::guests gdipconv::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 写す途中で止まる
///
/// 篩型で絞らない: 大きさはゲストの値でどの値でも
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, Way, (&Side, &Side), (u32, u32)) -> Result<Result<bool, Reply>, End>)]
pub(super) fn turn_area(ctx: &mut Ctx<'_, '_, Gdiplus>, way: Way, (from, to): (&Side, &Side), (width, height): (u32, u32)) -> Result<Result<bool, Reply>, End> {
    let formats = (from.plane.format, to.plane.format);
    let mut chooser = Chooser::new(&to.palette, formats.1);
    if convert::turned(way, (formats.0, &from.palette), formats.1, 0, |color| chooser.nearest(color)).is_none() {
        return Ok(Ok(false));
    }
    let packed = formats.0.in_byte();
    let whole = way == Way::Read && formats.0 == formats.1 && from.corner.0 % packed == 0;
    let width = if whole { width.div_ceil(packed.get()).saturating_mul(packed.get()) } else { width };
    let written = abi::batch(ctx.process(), ctx.env(), |memory| {
        for line in 0..height {
            let (source, skipped) = from.plane.place(from.corner.0, from.corner.1.wrapping_add(line));
            let (target, kept) = to.plane.place(to.corner.0, to.corner.1.wrapping_add(line));
            let mut read = vec![0; from.plane.span(width.saturating_add(skipped))];
            let mut row = vec![0; to.plane.span(width.saturating_add(kept))];
            memory.read(source, &mut read)?;
            if formats.1.bits() < 8 {
                memory.read(target, &mut row)?;
            }
            for index in 0..width {
                let value = pixel(formats.0, &read, index.wrapping_add(skipped));
                if let Some(value) = value.and_then(|value| convert::turned(way, (formats.0, &from.palette), formats.1, value, |color| chooser.nearest(color))) {
                    set_pixel(formats.1, &mut row, index.wrapping_add(kept), value);
                }
            }
            memory.write(target, &row)?;
        }
        Ok(())
    })?;
    Ok(ctx.or_raise(written).map(|()| true))
}
