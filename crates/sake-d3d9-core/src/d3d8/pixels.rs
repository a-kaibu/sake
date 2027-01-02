//! 面と段の画素を、並びの詰まった形で読み書きする。

use sake_num::host_len;
use sake_raster::fixed3d::lines::{Lines, narrow, widened};
use sake_winapi::args::ComObject;
use sake_winapi::guest::Guest;
use sake_winapi::step::Halt;

use super::image::POOL_MANAGED;
use sake_core::end::Broken;

use super::cases::D3d8Case;
use super::lock::Latching;
use super::image::D16_LOCKABLE;
use super::lock::spot::{Spot, latch, spot};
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
    let (found, ..) = latch(objects, spot)?;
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
/// - 後: 画素を書いた。MANAGED でなければ描画の写しを捨てた (MANAGED は書き換えた所を次の描画が送る) @test(tests::stored_pixels_come_back)
pub(super) fn store<K: Latching>(objects: &mut Table<K>, guest: &mut Guest<'_>, spot: Spot, pixels: Vec<u8>) -> Result<(), Halt> {
    let (found, ..) = latch(objects, spot)?;
    if found.shape.pool != POOL_MANAGED {
        *found.seen = None;
    }
    if let Some(kept) = found.host {
        *kept = pixels;
        return Ok(());
    }
    let base = found.base.ok_or_else(|| refused(D3d8Case::CopyShape))?;
    guest.write(base, &pixels).map_err(|_| refused(D3d8Case::UnwritableOut))
}

/// `spot` の画素を `act` で書き換える。ホストに置いた画素は、写さずにその場で書き換える。
///
/// # 契約
/// - 拒む: 無い段か、深度の面か、読み書きできないか、`act` が止まれば止まる
/// - 後: [`load`] して `act` を掛け [`store`] したのと同じ画素と描画の写し @test(tests::changed_pixels_are_the_stored_ones)
/// - 失敗: 変えうる objects — `act` が途中で止まると、ホストに置いた画素は途中まで書き換わる
pub(super) fn change<K: Latching, F: FnOnce(&mut [u8]) -> Result<(), Halt>>(objects: &mut Table<K>, guest: &mut Guest<'_>, spot: Spot, act: F) -> Result<(), Halt> {
    let (found, ..) = latch(objects, spot)?;
    if let Some(kept) = found.host {
        if found.shape.pool != POOL_MANAGED {
            *found.seen = None;
        }
        return act(kept);
    }
    let mut pixels = load(objects, guest, spot)?;
    act(&mut pixels)?;
    store(objects, guest, spot, pixels)
}

/// 深度の面の画素の置き場。
enum Deep {
    /// CPU が Lock できない面の置き場。
    Buried(Spot),
    /// CPU が Lock できる面の、ゲストのメモリの画素の並び。
    Locked(Spot, Lines),
}

fn deep<K: Latching>(objects: &mut Table<K>, surface: u32) -> Result<Deep, Halt> {
    let at = spot(objects, ComObject(surface))?;
    if buried(objects, at).is_some() {
        return Ok(Deep::Buried(at));
    }
    let (found, ..) = latch(objects, at)?;
    let shape = found.shape;
    if found.base.is_none() || shape.format != D16_LOCKABLE {
        return Err(refused(D3d8Case::DrawState));
    }
    let (pitch, _) = shape.rows().ok_or(Halt::Broken(Broken::State("面の行の幅")))?;
    Ok(Deep::Locked(at, Lines { pitch: host_len(pitch), width: host_len(shape.width) }))
}

fn buried<K: Latching>(objects: &mut Table<K>, at: Spot) -> Option<&mut Vec<u32>> {
    let (this, level) = match at {
        Spot::Own(this) => (this, None),
        Spot::Level { texture, index } => (texture, Some(index)),
    };
    objects.get_mut(&this).and_then(|object| object.kind.buried(level))
}

/// 深度の面 `surface` の画素を、描くときの置き場として取り出す。[`put_depths`] で戻すまで、CPU が Lock できない面の置き場は空である。
///
/// # 契約
/// - 拒む: 深度の面でないか、読めなければ止まる
/// - 後: 画素ごとの深度とステンシル。CPU が Lock できる面はゲストのメモリの画素から作る @test(tests::depths_come_back)
///
/// # Errors
/// 上の拒む場合。
pub fn take_depths<K: Latching>(objects: &mut Table<K>, guest: &mut Guest<'_>, surface: u32) -> Result<Vec<u32>, Halt> {
    match deep(objects, surface)? {
        Deep::Buried(at) => buried(objects, at).map(core::mem::take).ok_or_else(|| refused(D3d8Case::DrawState)),
        Deep::Locked(at, lines) => Ok(widened(&load(objects, guest, at)?, lines)),
    }
}

/// [`take_depths`] で取り出した置き場 `depths` を深度の面 `surface` へ戻す。
///
/// # 契約
/// - 拒む: 深度の面でないか、書けなければ止まる
/// - 後: 面の深度が `depths` @test(tests::depths_come_back)
///
/// # Errors
/// 上の拒む場合。
pub fn put_depths<K: Latching>(objects: &mut Table<K>, guest: &mut Guest<'_>, surface: u32, depths: Vec<u32>) -> Result<(), Halt> {
    match deep(objects, surface)? {
        Deep::Buried(at) => {
            *buried(objects, at).ok_or_else(|| refused(D3d8Case::DrawState))? = depths;
            Ok(())
        }
        Deep::Locked(at, lines) => {
            let mut pixels = load(objects, guest, at)?;
            narrow(&depths, &mut pixels, lines);
            store(objects, guest, at, pixels)
        }
    }
}
