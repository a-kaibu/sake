//! ベル、画面の保護、ポインタの加速、鍵盤の設定の要求と、拡張の一覧。値の範囲と既定は Xorg の `dix/devices.c` と
//! `dix/dispatch.c` に合わせる。

pub(super) use self::mapping::ButtonMap;

use self::keys::KeyboardControl;
use super::{Client, Code, Fail, Server};
use crate::wire::Fields;

mod keys;
mod mapping;

/// ポインタの加速。
#[derive(Clone, Copy, Debug)]
struct Acceleration {
    numerator: u16,
    denominator: u16,
    threshold: u16,
}

const ACCELERATION: Acceleration = Acceleration { numerator: 2, denominator: 1, threshold: 4 };

/// 画面の保護。時間は秒。
#[derive(Clone, Copy, Debug)]
struct Saver {
    timeout: u16,
    interval: u16,
    prefer_blanking: u8,
    allow_exposures: u8,
}

/// Xorg の起動の引数が無いときの値。
const SAVER: Saver = Saver { timeout: 600, interval: 600, prefer_blanking: 1, allow_exposures: 1 };

/// 装置の設定。
#[derive(Debug)]
pub(super) struct Controls {
    acceleration: Acceleration,
    saver: Saver,
    keyboard: KeyboardControl,
    pub(super) buttons: ButtonMap,
}

impl Default for Controls {
    fn default() -> Controls {
        Controls { acceleration: ACCELERATION, saver: SAVER, keyboard: KeyboardControl::default(), buttons: ButtonMap::default() }
    }
}

/// `INT16` の欄。-1 は既定の値を表し、それより小さい値と `lowest` より小さい値は誤り。
fn setting(value: u16, lowest: u16, default: u16) -> Result<u16, Fail> {
    let [low, high] = value.to_le_bytes();
    let signed = i16::from_le_bytes([low, high]);
    if signed == -1 {
        return Ok(default);
    }
    match u16::try_from(signed) {
        Ok(found) if found >= lowest => Ok(found),
        Ok(_) => Err(Fail::Error(Code::Value, u32::from(value))),
        Err(core::num::TryFromIntError { .. }) => Err(Fail::Error(Code::Value, i32::from(signed).cast_unsigned())),
    }
}

/// `limit` 以下の値の欄。
fn choice(value: u8, limit: u8) -> Result<u8, Fail> {
    if value <= limit { Ok(value) } else { Err(Fail::Error(Code::Value, u32::from(value))) }
}

/// `Bell`: 音を出す装置は無いので、音量の範囲を確かめる。
pub(super) fn bell(percent: u8, fields: &Fields<'_>) -> Result<(), Fail> {
    fields.done()?;
    let percent = i8::from_le_bytes([percent]);
    if (-100..=100).contains(&percent) { Ok(()) } else { Err(Fail::Error(Code::Value, i32::from(percent).cast_unsigned())) }
}

/// `ForceScreenSaver`: 画面を消す装置は無いので、値を確かめる。画面の中身は保たれる。
pub(super) fn force_screen_saver(mode: u8, fields: &Fields<'_>) -> Result<(), Fail> {
    fields.done()?;
    choice(mode, 1)?;
    Ok(())
}

impl Server {
    pub(super) fn change_pointer_control(&mut self, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let [numerator, denominator, threshold] = [fields.u16()?, fields.u16()?, fields.u16()?];
        let [accelerate, limit] = fields.array()?;
        fields.done()?;
        let [accelerate, limit] = [choice(accelerate, 1)?, choice(limit, 1)?];
        let mut next = self.controls.acceleration;
        if accelerate == 1 {
            next.numerator = setting(numerator, 0, ACCELERATION.numerator)?;
            next.denominator = setting(denominator, 1, ACCELERATION.denominator)?;
        }
        if limit == 1 {
            next.threshold = setting(threshold, 0, ACCELERATION.threshold)?;
        }
        self.controls.acceleration = next;
        Ok(())
    }

    pub(super) fn get_pointer_control(&mut self, client: Client, fields: &Fields<'_>) -> Result<(), Fail> {
        fields.done()?;
        let Acceleration { numerator, denominator, threshold } = self.controls.acceleration;
        self.reply(client, 0, |out| out.u16(numerator).u16(denominator).u16(threshold).zeros(18));
        Ok(())
    }

    pub(super) fn set_screen_saver(&mut self, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let [timeout, interval] = [fields.u16()?, fields.u16()?];
        let [blanking, exposures] = fields.array()?;
        fields.skip(2)?;
        fields.done()?;
        // 2 は既定。Xorg は露出の欄を先に調べる。
        let exposures = choice(exposures, 2)?;
        let blanking = choice(blanking, 2)?;
        let timeout = setting(timeout, 0, SAVER.timeout)?;
        let interval = setting(interval, 0, SAVER.interval)?;
        let chosen = |value: u8, default: u8| if value == 2 { default } else { value };
        self.controls.saver = Saver { timeout, interval, prefer_blanking: chosen(blanking, SAVER.prefer_blanking), allow_exposures: chosen(exposures, SAVER.allow_exposures) };
        Ok(())
    }

    pub(super) fn get_screen_saver(&mut self, client: Client, fields: &Fields<'_>) -> Result<(), Fail> {
        fields.done()?;
        let Saver { timeout, interval, prefer_blanking, allow_exposures } = self.controls.saver;
        self.reply(client, 0, |out| out.u16(timeout).u16(interval).u8(prefer_blanking).u8(allow_exposures).zeros(18));
        Ok(())
    }
}
