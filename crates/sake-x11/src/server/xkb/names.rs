//! `XkbGetNames`。

use super::*;
use crate::keyboard::xkb::{self, COMPONENT_NAMES, GROUP_NAMES, INDICATOR_NAMES, KEY_ALIASES, KeyType, KEY_NAMES, MIN_KEY, TYPE_COUNT, VIRTUAL_MODIFIER_NAMES};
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
    let mut held = 0;
    for &(number, _) in table {
        held |= 1_u32.wrapping_shl(u32::from(number));
    }
    held
}

/// 全ての型。
fn types() -> Vec<&'static KeyType> {
    let mut found = Vec::new();
    for index in 0..TYPE_COUNT {
        if let Some(named) = xkb::key_type(index) {
            found.push(named);
        }
    }
    found
}

/// 全ての型の段の名前の数。
fn level_count() -> u16 {
    let mut count = 0_u16;
    for named in types() {
        count = count.saturating_add(sake_num::Clamped::clamped(named.level_names.len()));
    }
    count
}

/// 答えの 8 バイト目からの固定の欄。
fn head(out: Writer, present: u32) -> Writer {
    let when = |bit: u32, held: u32| if present & bit == 0 { 0 } else { held };
    let byte = |held: u32| -> u8 { sake_num::Clamped::clamped(held) };
    let half = |held: u32| -> u16 { sake_num::Clamped::clamped(held) };
    let key_count: u8 = sake_num::Clamped::clamped(KEY_NAMES.len());
    let aliases: u8 = sake_num::Clamped::clamped(KEY_ALIASES.len());
    let out = out.u32(present).u8(MIN_KEY).u8(xkb::MAX_KEY).u8(TYPE_COUNT).u8(byte(when(GROUPS, bits(&GROUP_NAMES))));
    let out = out.u16(half(when(VIRTUAL_MODS, bits(&VIRTUAL_MODIFIER_NAMES)))).u8(MIN_KEY).u8(key_count);
    let out = out.u32(when(INDICATORS, bits(&INDICATOR_NAMES))).u8(0).u8(if present & ALIASES == 0 { 0 } else { aliases });
    // 段の名前の数の欄は、Xorg が相手のバイトの順に直さない。
    let levels = if present & LEVEL_NAMES == 0 { 0 } else { level_count() };
    out.raw(&levels.to_le_bytes()).u32(0)
}

/// 頼まれた名前を、通信の順に並べる。
fn names(mut out: Writer, present: u32) -> Writer {
    let mut flag = 1_u32;
    for atom in COMPONENT_NAMES {
        if present & COMPONENTS & flag != 0 {
            out = out.u32(atom);
        }
        flag = flag.wrapping_shl(1);
    }
    if present & TYPE_NAMES != 0 {
        for named in types() {
            out = out.u32(named.name);
        }
    }
    if present & LEVEL_NAMES != 0 {
        out = level_names(out);
    }
    for (bit, table) in [(INDICATORS, &INDICATOR_NAMES[..]), (VIRTUAL_MODS, &VIRTUAL_MODIFIER_NAMES[..]), (GROUPS, &GROUP_NAMES[..])] {
        if present & bit != 0 {
            for &(_, atom) in table {
                out = out.u32(atom);
            }
        }
    }
    if present & KEYS != 0 {
        for name in &KEY_NAMES {
            out = out.raw(name);
        }
    }
    if present & ALIASES != 0 {
        for (alias, real) in &KEY_ALIASES {
            out = out.raw(alias).raw(real);
        }
    }
    out
}

/// 型ごとの段の数と、段の名前。
fn level_names(out: Writer) -> Writer {
    let mut counts = Vec::new();
    for named in types() {
        counts.push(sake_num::Clamped::clamped(named.level_names.len()));
    }
    let mut out = out.padded(&counts);
    for named in types() {
        for &atom in named.level_names {
            out = out.u32(atom);
        }
    }
    out
}
