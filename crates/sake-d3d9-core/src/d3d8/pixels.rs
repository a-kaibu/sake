//! 面と段の画素を、並びの詰まった形で読み書きする。

use sake_num::host_len;
use sake_winapi::guest::Guest;
use sake_winapi::step::Halt;
use sake_core::end::Broken;

use super::cases::D3d8Case;
use super::lock::Latching;
use super::lock::spot::{Spot, latch};
use crate::common::table::Table;

#[cfg(test)]
mod tests;

fn refused(case: D3d8Case) -> Halt {
    Halt::Refused(case.into())
}

/// `spot` の画素。
///
/// # 契約
/// - 拒む: 無い段か、深度の面か、読めなければ止まる
/// - 後: 形のバイト数の画素 @test(tests::stored_pixels_come_back)
pub(super) fn load<K: Latching>(objects: &mut Table<K>, guest: &mut Guest<'_>, spot: Spot) -> Result<Vec<u8>, Halt> {
    let (found, _) = latch(objects, spot)?;
    if let Some(pixels) = found.host {
        return Ok(pixels.clone());
    }
    let base = found.base.ok_or_else(|| refused(D3d8Case::CopyShape))?;
    let len = host_len(found.shape.bytes().ok_or(Halt::Broken(Broken::State("面のバイト数")))?);
    let mut pixels = vec![0; len];
    guest.read_into(base, &mut pixels).map_err(|_| refused(D3d8Case::UnreadableArgs))?;
    Ok(pixels)
}

/// `spot` の画素を `pixels` にする。
///
/// # 契約
/// - 前: `pixels` は形のバイト数 @caller
/// - 拒む: 無い段か、深度の面か、書けなければ止まる
/// - 後: 画素を書いて、描画の写しを捨てた @test(tests::stored_pixels_come_back)
pub(super) fn store<K: Latching>(objects: &mut Table<K>, guest: &mut Guest<'_>, spot: Spot, pixels: Vec<u8>) -> Result<(), Halt> {
    let (found, _) = latch(objects, spot)?;
    *found.seen = None;
    if let Some(kept) = found.host {
        *kept = pixels;
        return Ok(());
    }
    let base = found.base.ok_or_else(|| refused(D3d8Case::CopyShape))?;
    guest.write(base, &pixels).map_err(|_| refused(D3d8Case::UnwritableOut))
}
