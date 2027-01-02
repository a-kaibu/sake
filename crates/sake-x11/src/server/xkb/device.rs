//! `XkbGetDeviceInfo`。

use super::*;
use crate::keyboard::xkb::{INDICATOR_NAMES, INDICATORS, Indicator, REAL_INDICATORS};
use crate::server::xinput::devices::{self, Listed};
use sake_num::{Absent, OrAbsent as _};
use crate::wire::Writer;

const BUTTON_ACTIONS: u16 = 2;
/// 表示灯の名前・対応・状態。
const LEDS: u16 = 0x1C;
const ALL_FEATURES: u16 = 0x1E;
/// `XkbDfltXIClass`・`XkbAllXIClasses`・`KbdFeedbackClass`。
const DEFAULT_CLASS: u16 = 0x0300;
const ALL_CLASSES: u16 = 0x0500;
const KEYBOARD_FEEDBACK: u16 = 0;
/// `XkbDfltXIId`・`XkbAllXIIds`・キーボードの表示灯の番号。
const DEFAULT_ID: u16 = 0x0400;
const ALL_IDS: u16 = 0x0600;
const FEEDBACK_ID: u16 = 0;
/// `XkbXINone`。
const NONE: u16 = 0xFF00;
const BAD_ID: u32 = 0xFD;

/// 頼み。
struct Wanted {
    spec: u16,
    features: u16,
    all_buttons: bool,
    first: u8,
    count: u8,
    class: u16,
    id: u16,
}

/// 答える内容。
struct Answer {
    present: u16,
    /// 頼まれたボタンの (始め, 数)。ボタンの動作は持たないので、返す動作は無い。
    buttons: (u8, u8),
}

fn read(fields: &mut Fields<'_>) -> Result<Wanted, Fail> {
    let spec = fields.u16()?;
    let features = fields.u16()?;
    let all_buttons = fields.u8()? != 0;
    let first = fields.u8()?;
    let count = fields.u8()?;
    fields.skip(1)?;
    let class = fields.u16()?;
    let id = fields.u16()?;
    fields.done()?;
    Ok(Wanted { spec, features, all_buttons, first, count, class, id })
}

/// 装置の指定 (キーボードでもポインタでもよい) の装置。
fn device(spec: u16) -> Result<Listed, Fail> {
    let chosen = match spec {
        CORE_KEYBOARD | DEFAULT_DEVICE => u16::from(MASTER_KEYBOARD),
        0x0200 => 2,
        other => other,
    };
    for listed in devices::listed() {
        if listed.id == chosen {
            return Ok(listed);
        }
    }
    Err(Fail::Error(Code::Device, value(BAD_DEVICE, u32::from(spec))))
}

/// 頼みを装置の持つものに合わせる。
fn answered(wanted: &Wanted, device: &Listed) -> Result<Answer, Fail> {
    legal(1, u32::from(wanted.features), u32::from(ALL_FEATURES))?;
    let mut present = wanted.features;
    let keyboard = device.buttons.is_none();
    if device.buttons.is_none() || (wanted.count < 1 && !wanted.all_buttons) {
        present &= !BUTTON_ACTIONS;
    }
    if !keyboard {
        present &= !LEDS;
    }
    let mut buttons = (0, 0);
    if present & BUTTON_ACTIONS != 0 {
        let total: u8 = sake_num::Clamped::clamped(device.buttons.absent(Absent::Omitted, 0));
        buttons = if wanted.all_buttons { (0, total) } else { (wanted.first, wanted.count) };
        let (first, count) = buttons;
        if u16::from(first).saturating_add(u16::from(count)) > u16::from(total) {
            let bad = u32::from(total).wrapping_shl(16) | u32::from(first).wrapping_shl(8) | u32::from(count);
            return Err(Fail::Error(Code::Value, value(2, bad)));
        }
    }
    if present & LEDS != 0 {
        feedback(wanted.class, wanted.id)?;
    }
    Ok(Answer { present, buttons })
}

/// キーボードの表示灯の組は一つ。
fn feedback(class: u16, id: u16) -> Result<(), Fail> {
    let class = if class == DEFAULT_CLASS { KEYBOARD_FEEDBACK } else { class };
    if class != KEYBOARD_FEEDBACK && class != ALL_CLASSES {
        return Err(Fail::Error(Code::Keyboard, value(BAD_CLASS, u32::from(class))));
    }
    if id != ALL_IDS && id != DEFAULT_ID && id != FEEDBACK_ID {
        return Err(Fail::Error(Code::Keyboard, value(BAD_ID, u32::from(id))));
    }
    Ok(())
}

/// 使われている対応 (番号の順)。
fn used() -> Vec<(u32, &'static Indicator)> {
    let mut found = Vec::new();
    let mut number = 0_u32;
    for map in &INDICATORS {
        let [_, which_groups, _, which_mods] = map.which;
        if which_groups != 0 || which_mods != 0 || map.controls != 0 {
            found.push((number, map));
        }
        number = number.saturating_add(1);
    }
    found
}

impl Server {
    pub(super) fn xkb_get_device_info(&mut self, client: Client, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let wanted = read(fields)?;
        let device = device(wanted.spec)?;
        let answer = answered(&wanted, &device)?;
        let kind = device.kind.and_then(|name| self.atoms.find(name.as_bytes())).map_or(0, |atom| atom.0);
        self.reply(client, sake_num::Clamped::clamped(device.id), |out| written(out, &device, &answer, kind));
        Ok(())
    }
}

/// 固定の欄、装置の名前、表示灯の組。
fn written(out: Writer, device: &Listed, answer: &Answer, kind: u32) -> Writer {
    let keyboard = device.buttons.is_none();
    let leds = answer.present & LEDS != 0;
    let total: u8 = sake_num::Clamped::clamped(device.buttons.absent(Absent::Omitted, 0));
    let (first, count) = answer.buttons;
    let out = out.u16(answer.present).u16(ALL_FEATURES).u16(0).u16(u16::from(leds));
    let out = out.u8(first).u8(count).u8(0).u8(0).u8(total).u8(u8::from(keyboard));
    let out = out.u16(if keyboard { FEEDBACK_ID } else { NONE }).u16(NONE).u16(0).u32(kind);
    // 名前は長さの 2 バイトを含めて 4 の倍数にそろえる。
    let name = device.name.as_bytes();
    let pad = 4_usize.wrapping_sub(name.len().wrapping_add(2) % 4) % 4;
    let mut out = out.u16(sake_num::Clamped::clamped(name.len())).raw(name).zeros(pad);
    if leds {
        out = indicators(out);
    }
    out
}

fn indicators(out: Writer) -> Writer {
    let used = used();
    let mut names = 0_u32;
    for &(number, _) in &INDICATOR_NAMES {
        names |= 1_u32.wrapping_shl(u32::from(number));
    }
    let mut maps = 0_u32;
    for &(number, _) in &used {
        maps |= 1_u32.wrapping_shl(number);
    }
    // 組の種類と番号、名前と対応の有る番号、実際の灯り、点いている灯り。
    let mut out = out.u16(KEYBOARD_FEEDBACK).u16(FEEDBACK_ID).u32(names).u32(maps).u32(REAL_INDICATORS).u32(0);
    for &(_, atom) in &INDICATOR_NAMES {
        out = out.u32(atom);
    }
    for (_, map) in used {
        out = out.raw(&map.which).u8(map.mods.mask).u8(map.mods.real).u16(map.mods.virtual_mods).u32(map.controls);
    }
    out
}
