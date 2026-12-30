//! IDirectSoundBuffer の方法 — 実機の規則は guest/dsound.golden。
//!
//! オブジェクトの番地は、IUnknown の facade なら本体に辿る。

use kome::Instant;
use sake_ordered::BTreeMap;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Halt, refuse_fault};

use crate::cases::DsoundCase;
use crate::object::{Kind, Object};
use crate::state::Buffer;

pub mod controls;
pub mod formats;
pub mod locking;
pub mod playback;
pub mod playing;
pub mod queries;
#[cfg(test)]
mod tests;

/// バッファの方法が借りる状態。
pub struct Buffers<'a> {
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
    /// COM の区画の番地からオブジェクトへ。
    pub objects: &'a mut BTreeMap<u32, Object>,
    /// 今の時刻。
    pub now: Instant,
    /// 書き込み位置からの錠がこのプロセスで一度でも成功したか。
    pub cursor_locked: &'a mut bool,
}

/// 扱わない使い方の失敗。
fn refused(case: DsoundCase) -> Halt {
    Halt::Refused(case.into())
}

/// バッファのオブジェクトの番地。IUnknown の facade なら本体に辿る。
///
/// # Errors
///
/// DirectSound のオブジェクトでなければ拒む。
///
/// # 契約
/// - 後: facade は本体の番地、他はそのまま @test(prop_a_facade_answers_like_its_buffer)
pub fn resolve(objects: &BTreeMap<u32, Object>, this: u32) -> Result<u32, Halt> {
    match objects.get(&this).map(|object| &object.kind) {
        Some(Kind::BufferUnknown { buffer }) => Ok(*buffer),
        Some(Kind::Device(_) | Kind::DeviceUnknown { .. } | Kind::Buffer(_) | Kind::Notify { .. } | Kind::NotifyUnknown { .. }) => Ok(this),
        None => Err(refused(DsoundCase::NotDirectSoundObject)),
    }
}

/// `this` のバッファ。
///
/// # Errors
///
/// DirectSound のオブジェクトでないか、バッファでなければ拒む。
///
/// # 契約
/// - 後: facade なら本体のバッファ @test(prop_a_facade_answers_like_its_buffer) @test(prop_only_buffers_answer)
pub fn buffer(objects: &BTreeMap<u32, Object>, this: u32) -> Result<&Buffer, Halt> {
    let target = resolve(objects, this)?;
    match objects.get(&target).map(|object| &object.kind) {
        Some(Kind::Buffer(buffer)) => Ok(buffer),
        Some(Kind::Device(_) | Kind::DeviceUnknown { .. } | Kind::BufferUnknown { .. } | Kind::Notify { .. } | Kind::NotifyUnknown { .. }) | None => Err(refused(DsoundCase::NotSoundBuffer)),
    }
}

/// 一次バッファを作った装置 `device` の協調レベル。
///
/// # Errors
///
/// 装置を既に手放していれば拒む (手放した後の一次バッファは測っていない)。
///
/// # 契約
/// - 後: 今の協調レベル (0 は据えていない) @test(prop_a_primary_position_needs_write_access) @test(sake::guests dsprimary::the_default_host_matches_windows)
pub fn coop_level(objects: &BTreeMap<u32, Object>, device: u32) -> Result<u32, Halt> {
    match objects.get(&device).map(|object| &object.kind) {
        Some(Kind::Device(device)) => Ok(device.coop_level),
        Some(Kind::DeviceUnknown { .. } | Kind::Buffer(_) | Kind::BufferUnknown { .. } | Kind::Notify { .. } | Kind::NotifyUnknown { .. }) | None => Err(refused(DsoundCase::PrimaryOutlivesDevice)),
    }
}

/// 番地 `target` のバッファを書き換えられる形で返す。
///
/// # Errors
///
/// バッファでなければ内部の障害 (呼ぶ側が先にバッファと確かめている)。
fn buffer_mut(objects: &mut BTreeMap<u32, Object>, target: u32) -> Result<&mut Buffer, Halt> {
    match objects.get_mut(&target).map(|object| &mut object.kind) {
        Some(Kind::Buffer(buffer)) => Ok(buffer),
        Some(Kind::Device(_) | Kind::DeviceUnknown { .. } | Kind::BufferUnknown { .. } | Kind::Notify { .. } | Kind::NotifyUnknown { .. }) | None => Err(Halt::Broken(sake_core::end::Broken::State("確かめた音のバッファが無い"))),
    }
}

/// ゲストの番地 `out` に書く。
///
/// # Errors
///
/// 書けなければ拒む。
fn put(guest: &mut Guest<'_>, out: Va, bytes: &[u8]) -> Result<(), Halt> {
    refuse_fault(guest.write(out, bytes), DsoundCase::UnwritableOut)
}
