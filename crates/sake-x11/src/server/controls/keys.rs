//! `ChangeKeyboardControl` と `GetKeyboardControl`。

use crate::server::request::values;
use crate::server::{Client, Code, Fail, Server};
use crate::wire::Fields;

/// 値の旗の全部 (8 個)。
const CHANGES: u32 = 0xFF;
/// 一番小さいキーの番号。
const FIRST_KEY: u8 = 8;

/// 鍵盤の設定。
#[derive(Clone, Copy, Debug)]
pub(super) struct KeyboardControl {
    click: u8,
    bell: u8,
    pitch: u16,
    duration: u16,
    leds: u32,
    repeating: bool,
    /// キーごとの自動の繰り返し。番号の順の旗。
    repeats: [u8; 32],
}

/// Xorg の鍵盤の表 (`pc105+us`) の、繰り返すキー。修飾キーと切り替えのキーは繰り返さない。
const REPEATS: [u8; 32] = [
    0, 255, 255, 255, 223, 255, 251, 191, 250, 223, 255, 239, 255, 237, 255, 255, 159, 255, 255, 255, 255, 255, 255, 255, 255, 247, 255, 255, 255, 255, 255, 255,
];

impl Default for KeyboardControl {
    fn default() -> KeyboardControl {
        KeyboardControl { click: 0, bell: 50, pitch: 400, duration: 100, leds: 0, repeating: true, repeats: REPEATS }
    }
}

/// 値の欄の下の 1 バイトと 2 バイト。
const fn byte(value: u32) -> u8 {
    value.to_le_bytes()[0]
}

/// 符号の付く値の欄を読む。-1 は既定の値。`0..=highest` の外は誤り。
fn level(signed: i32, highest: i32, default: u16) -> Result<u16, Fail> {
    if signed == -1 {
        return Ok(default);
    }
    match u16::try_from(signed) {
        Ok(found) if i32::from(found) <= highest => Ok(found),
        Ok(_) | Err(core::num::TryFromIntError { .. }) => Err(Fail::Error(Code::Value, signed.cast_unsigned())),
    }
}

/// `held` の番号 `at` の旗を `on` にする。
fn flag(held: &mut [u8; 32], at: u8, on: bool) {
    let mask = 1_u8.wrapping_shl(u32::from(at % 8));
    if let Some(found) = held.get_mut(usize::from(at / 8)) {
        *found = if on { *found | mask } else { *found & !mask };
    }
}

impl KeyboardControl {
    /// `ChangeKeyboardControl` の値の列を当てた設定。
    fn changed(mut self, chosen: u32, list: &[(u32, u32)]) -> Result<KeyboardControl, Fail> {
        let default = KeyboardControl::default();
        let mismatch = Fail::Error(Code::Match, 0);
        let mut led = None;
        let mut key = None;
        let percent = |value: u32| level(i32::from(i8::from_le_bytes([byte(value)])), 100, 0);
        let short = |value: u32| {
            let [low, high, ..] = value.to_le_bytes();
            i32::from(i16::from_le_bytes([low, high]))
        };
        for &(bit, value) in list {
            match bit {
                0 => self.click = narrow(percent_or(value, percent, default.click)?),
                1 => self.bell = narrow(percent_or(value, percent, default.bell)?),
                2 => self.pitch = level(short(value), i32::from(i16::MAX), default.pitch)?,
                3 => self.duration = level(short(value), i32::from(i16::MAX), default.duration)?,
                4 => {
                    let found = byte(value);
                    if !(1..=32).contains(&found) {
                        return Err(Fail::Error(Code::Value, u32::from(found)));
                    }
                    if chosen & 0x20 == 0 {
                        return Err(mismatch);
                    }
                    led = Some(found);
                }
                5 => {
                    let on = match byte(value) {
                        0 => false,
                        1 => true,
                        other => return Err(Fail::Error(Code::Value, u32::from(other))),
                    };
                    let mask = led.map_or(u32::MAX, |led: u8| 1_u32.wrapping_shl(u32::from(led.wrapping_sub(1))));
                    self.leds = if on { self.leds | mask } else { self.leds & !mask };
                }
                6 => {
                    let found = byte(value);
                    if found < FIRST_KEY {
                        return Err(Fail::Error(Code::Value, u32::from(found)));
                    }
                    if chosen & 0x80 == 0 {
                        return Err(mismatch);
                    }
                    key = Some(found);
                }
                _ => {
                    // 0 は切る、1 は入れる、2 は既定。
                    let mode = byte(value);
                    if mode > 2 {
                        return Err(Fail::Error(Code::Value, u32::from(mode)));
                    }
                    // 既定は、全体もキーごとも繰り返す (Xorg の `defaultKeyboardControl`)。
                    match key {
                        None => self.repeating = mode != 0,
                        Some(key) => flag(&mut self.repeats, key, mode != 0),
                    }
                }
            }
        }
        Ok(self)
    }
}

/// `percent` の値。-1 は `default`。
fn percent_or(value: u32, percent: impl Fn(u32) -> Result<u16, Fail>, default: u8) -> Result<u16, Fail> {
    if byte(value) == u8::MAX { Ok(u16::from(default)) } else { percent(value) }
}

/// 100 以下の値を 1 バイトにする。
const fn narrow(value: u16) -> u8 {
    value.to_le_bytes()[0]
}

impl Server {
    pub(in crate::server) fn change_keyboard_control(&mut self, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let chosen = fields.u32()?;
        let list = values(fields, chosen, CHANGES)?;
        self.controls.keyboard = self.controls.keyboard.changed(chosen, &list)?;
        Ok(())
    }

    pub(in crate::server) fn get_keyboard_control(&mut self, client: Client, fields: &Fields<'_>) -> Result<(), Fail> {
        fields.done()?;
        let KeyboardControl { click, bell, pitch, duration, leds, repeating, repeats } = self.controls.keyboard;
        self.reply(client, u8::from(repeating), |out| out.u32(leds).u8(click).u8(bell).u16(pitch).u16(duration).zeros(2).raw(&repeats));
        Ok(())
    }
}
