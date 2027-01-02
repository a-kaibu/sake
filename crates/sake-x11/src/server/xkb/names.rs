//! `XkbGetNames`。

use super::*;
use crate::keyboard::xkb::{self, COMPONENT_NAMES, GROUP_NAMES, INDICATOR_NAMES, KEY_ALIASES, KEY_NAMES, MIN_KEY, TYPE_COUNT, VIRTUAL_MODIFIER_NAMES};
use crate::wire::Writer;

const COMPONENTS: u32 = 0x3F;
const TYPE_NAMES: u32 = 64;
const LEVEL_NAMES: u32 = 128;
const INDICATORS: u32 = 256;
const KEYS: u32 = 512;
const ALIASES: u32 = 1024;
const VIRTUAL_MODS: u32 = 2048;
const GROUPS: u32 = 4096;
const RADIO_GROUPS: u32 = 8192;
const ALL: u32 = 0x3FFF;

impl Server {
    pub(super) fn xkb_get_names(&mut self, client: Client, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let spec = fields.u16()?;
        fields.skip(2)?;
        let which = fields.u32()?;
        fields.done()?;
        let device = keyboard(spec)?;
        legal(1, which, ALL)?;
        // ラジオの群は無いので、その旗は答えから外れる。
        let present = which & !RADIO_GROUPS;
        self.reply(client, device, |out| names(head(out, present), present));
        Ok(())
    }
}

/// 名前の番号ごとの旗。
fn bits(table: &[(u8, u32)]) -> u32 {
    table.iter().fold(0, |held, &(number, _)| held | 1_u32.wrapping_shl(u32::from(number)))
}

/// 答えの 8 バイト目からの固定の欄。
fn head(out: Writer, present: u32) -> Writer {
    let when = |bit: u32, held: u32| if present & bit == 0 { 0 } else { held };
    let byte = |held: u32| -> u8 { sake_num::Clamped::clamped(held) };
    let half = |held: u32| -> u16 { sake_num::Clamped::clamped(held) };
    let levels = (0..TYPE_COUNT).filter_map(xkb::key_type).map(|named| sake_num::Clamped::clamped(named.level_names.len())).fold(0_u16, u16::saturating_add);
    let key_count: u8 = sake_num::Clamped::clamped(KEY_NAMES.len());
    let aliases: u8 = sake_num::Clamped::clamped(KEY_ALIASES.len());
    let out = out.u32(present).u8(MIN_KEY).u8(xkb::MAX_KEY).u8(TYPE_COUNT).u8(byte(when(GROUPS, bits(&GROUP_NAMES))));
    let out = out.u16(half(when(VIRTUAL_MODS, bits(&VIRTUAL_MODIFIER_NAMES)))).u8(MIN_KEY).u8(key_count);
    let out = out.u32(when(INDICATORS, bits(&INDICATOR_NAMES))).u8(0).u8(if present & ALIASES == 0 { 0 } else { aliases });
    // 段の名前の数の欄は、Xorg が相手のバイトの順に直さない。
    let levels = if present & LEVEL_NAMES == 0 { 0 } else { levels };
    out.raw(&levels.to_le_bytes()).u32(0)
}

/// 頼まれた名前を、通信の順に並べる。
fn names(mut out: Writer, present: u32) -> Writer {
    for (bit, atom) in (0..).zip(COMPONENT_NAMES) {
        if present & COMPONENTS & 1_u32.wrapping_shl(bit) != 0 {
            out = out.u32(atom);
        }
    }
    let types = || (0..TYPE_COUNT).filter_map(xkb::key_type);
    if present & TYPE_NAMES != 0 {
        out = types().fold(out, |out, named| out.u32(named.name));
    }
    if present & LEVEL_NAMES != 0 {
        let counts: Vec<u8> = types().map(|named| sake_num::Clamped::clamped(named.level_names.len())).collect();
        out = out.padded(&counts);
        out = types().flat_map(|named| named.level_names).fold(out, |out, &atom| out.u32(atom));
    }
    for (bit, table) in [(INDICATORS, &INDICATOR_NAMES[..]), (VIRTUAL_MODS, &VIRTUAL_MODIFIER_NAMES[..]), (GROUPS, &GROUP_NAMES[..])] {
        if present & bit != 0 {
            out = table.iter().fold(out, |out, &(_, atom)| out.u32(atom));
        }
    }
    if present & KEYS != 0 {
        out = KEY_NAMES.iter().fold(out, |out, name| out.raw(name));
    }
    if present & ALIASES != 0 {
        out = KEY_ALIASES.iter().fold(out, |out, (alias, real)| out.raw(alias).raw(real));
    }
    out
}
