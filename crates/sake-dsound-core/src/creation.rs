//! 装置とバッファを作る方法。仮想関数の表の区画とデータの領域はホストに頼む ([`crate::com::Lifecycle`])。

use kome::Instant;
use sake_ordered::BTreeMap;

use crate::frame::FrameLen;
use crate::object::{Kind, Object, Stage, Version};
use crate::state::{Buffer, Device};
use crate::wave::Wave;

pub mod buffer;
pub mod desc;
pub mod device;
pub mod duplicate;
pub mod flags;
#[cfg(test)]
mod tests;

/// 版 `version` の段 `stage` の、協調レベルを据えていない装置。
///
/// # 契約
/// - 後: 参照 1 の装置 @test(prop_a_created_device_is_ready) @test(sake::guests comdsound::the_default_host_matches_windows)
#[must_use]
pub const fn fresh_device(version: Version, stage: Stage) -> Object {
    Object { refs: 1, kind: Kind::Device(Device { version, stage, coop_level: 0, coop_hwnd: 0, primary_kept: None }) }
}

/// 作ったバッファの欄。
pub struct Shape {
    /// 作った装置の版。
    pub version: Version,
    /// DSBCAPS の旗。
    pub flags: u32,
    /// バイト数。
    pub bytes: FrameLen,
    /// 形式。
    pub wave: Wave,
    /// 一次バッファなら、作った装置のオブジェクト。
    pub primary: Option<u32>,
    /// データの番地と確保した長さ。
    pub memory: Option<(u32, u32)>,
    /// 頼まれた算法を使えないことの知らせ方。
    pub fallback: desc::Fallback,
}

/// 再生と通知を持たない先頭位置のバッファ。
#[must_use]
pub fn new_buffer(Shape { version, flags, bytes, wave, primary, memory, fallback }: Shape) -> Buffer {
    Buffer {
        version,
        primary,
        flags,
        bytes,
        wave,
        memory,
        fallback,
        volume: 0,
        pan: 0,
        freq: 0,
        playing: None,
        output: None,
        pos: 0,
        notifications: Vec::new(),
        notify_cursor: 0,
        notify_total: 0,
        notify_scan_time: Instant::from_nanos(0),
        notify_was_playing: false,
        notify_looping: false,
        notify_object: None,
        notify_hold: false,
        notify_service: None,
        held: Vec::new(),
    }
}

/// バッファのオブジェクトを `at` に置く。
fn place(objects: &mut BTreeMap<u32, Object>, at: u32, buffer: Buffer) {
    objects.insert(at, Object { refs: 1, kind: Kind::Buffer(Box::new(buffer)) });
}
