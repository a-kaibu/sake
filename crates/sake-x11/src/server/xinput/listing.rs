//! XInput 1 の `ListInputDevices`・`OpenDevice`・`CloseDevice`。

use super::devices::{self, Listed};
use crate::server::extension::XINPUT_EVENT;
use crate::server::{Client, Code, Fail, Server};
use crate::wire::{Fields, Writer};

/// 軸の値を覚える出来事の数 (Xorg の `GetMotionHistorySize`)。
const MOTION_BUFFER: u32 = 256;
/// 装置の軸の下限と上限。相対の軸は範囲を持たない。
const UNBOUNDED: i32 = -1;

impl Server {
    pub(super) fn xi_list_input_devices(&mut self, client: Client, fields: &Fields<'_>) -> Result<(), Fail> {
        fields.done()?;
        let listed = devices::listed();
        let mut kinds = Vec::new();
        for device in &listed {
            kinds.push(device.kind.and_then(|name| self.atoms.find(name.as_bytes())).map_or(0, |atom| atom.0));
        }
        self.reply(client, 2, |out| written(out, &listed, &kinds));
        Ok(())
    }

    /// 開いた装置が持つ組と、その組の最初の出来事の番号を答える。中核の装置は開けない。
    pub(super) fn xi_open_device(&mut self, client: Client, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let device = asked(fields)?;
        // 中核のポインタとキーボードの使い方は 0 と 1。
        if device.usage < 2 {
            return Err(Fail::Error(Code::Device, 0));
        }
        let classes = class_events(&device, XINPUT_EVENT);
        self.reply(client, 3, |out| {
            let mut out = out.u8(sake_num::Clamped::clamped(classes.len())).zeros(23);
            let mut written = 0_usize;
            for &(class, event) in &classes {
                out = out.u8(class).u8(event);
                written = written.saturating_add(2);
            }
            out.zeros(written.wrapping_neg() % 4)
        });
        Ok(())
    }
}

/// `CloseDevice`。装置ごとに覚えるものは無いので、装置の番号を確かめる。
pub(super) fn close_device(fields: &mut Fields<'_>) -> Result<(), Fail> {
    asked(fields)?;
    Ok(())
}

/// 頼みが指す装置。
fn asked(fields: &mut Fields<'_>) -> Result<Listed, Fail> {
    let id = u16::from(fields.u8()?);
    fields.skip(3)?;
    fields.done()?;
    for device in devices::listed() {
        if device.id == id {
            return Ok(device);
        }
    }
    Err(Fail::Error(Code::Device, 0))
}

/// 装置の持つ組の番号と、その組の最初の出来事の番号。番号は拡張の最初の出来事から数える。
fn class_events(device: &Listed, first_event: u8) -> Vec<(u8, u8)> {
    const KEY: (u8, u8) = (0, 1);
    const BUTTON: (u8, u8) = (1, 3);
    const VALUATOR: (u8, u8) = (2, 5);
    const FOCUS: (u8, u8) = (5, 6);
    const OTHER: (u8, u8) = (6, 10);
    /// 手応えの組は出来事を持たない。
    const FEEDBACK: (u8, u8) = (3, 0);
    let held: &[(u8, u8)] = if device.buttons.is_some() { &[BUTTON, VALUATOR] } else { &[KEY] };
    let focus: &[(u8, u8)] = if device.buttons.is_some() { &[] } else { &[FOCUS] };
    let mut found = Vec::new();
    for &(class, offset) in held {
        found.push((class, first_event.saturating_add(offset)));
    }
    found.push(FEEDBACK);
    for &(class, offset) in focus.iter().chain(&[OTHER]) {
        found.push((class, first_event.saturating_add(offset)));
    }
    found
}

/// 装置の見出し、持つものの並び、名前の順に書く。
fn written(out: Writer, listed: &[Listed], kinds: &[u32]) -> Writer {
    let mut out = out.u8(sake_num::Clamped::clamped(listed.len())).zeros(23);
    for (device, &kind) in listed.iter().zip(kinds) {
        let classes = if device.buttons.is_some() { 2 } else { 1 };
        out = out.u32(kind).u8(sake_num::Clamped::clamped(device.id)).u8(classes).u8(device.usage).u8(0);
    }
    for device in listed {
        out = classes(out, device);
    }
    let mut names = Vec::new();
    for device in listed {
        names.push(sake_num::Clamped::clamped(device.name.len()));
        names.extend_from_slice(device.name.as_bytes());
    }
    // Xorg は名前の後に 0 を 1 バイト足して数える。
    names.push(0);
    out.padded(&names)
}

fn classes(out: Writer, device: &Listed) -> Writer {
    let Some(buttons) = device.buttons else {
        // キーの組: 種類 0、長さ 8、一番小さいキー、一番大きいキー、キーの数。
        return out.u8(0).u8(8).u8(8).u8(255).u16(248).u16(0);
    };
    // ボタンの組 (種類 1) と、x と y の相対の軸の組 (種類 2)。
    let mut out = out.u8(1).u8(4).u16(buttons).u8(2).u8(32).u8(2).u8(0).u32(MOTION_BUFFER);
    for _ in 0..2 {
        out = out.u32(0).u32(i32::cast_unsigned(UNBOUNDED)).u32(i32::cast_unsigned(UNBOUNDED));
    }
    out
}
