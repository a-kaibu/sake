//! `XkbGetMap`。

use super::*;
use crate::keyboard::xkb::{self, ACTIONS, BEHAVIORS, EXPLICIT, MAX_KEY, MIN_KEY, MODIFIER_MAP, TYPE_COUNT, VIRTUAL_MODIFIERS, VIRTUAL_MODIFIER_MAP};
use crate::wire::Writer;

const TYPES: u16 = 1;
const SYMS: u16 = 2;
const MODMAP: u16 = 4;
const EXPLICITS: u16 = 8;
const ACTS: u16 = 16;
const BEHAVES: u16 = 32;
const VMODS: u16 = 64;
const VMODMAP: u16 = 128;
const ALL_PARTS: u16 = 0xFF;

/// 続く番号の範囲。数が 0 なら空。
#[derive(Clone, Copy, Default)]
struct Run {
    first: u8,
    count: u8,
}

impl Run {
    fn read(fields: &mut Fields<'_>) -> Result<Run, Fail> {
        Ok(Run { first: fields.u8()?, count: fields.u8()? })
    }

    fn holds(self, code: u8) -> bool {
        code >= self.first && u16::from(code) < u16::from(self.first).saturating_add(u16::from(self.count))
    }

    fn codes(self) -> impl Iterator<Item = u8> {
        (self.first..=u8::MAX).take(usize::from(self.count))
    }
}

/// 範囲で頼む部分の旗と、範囲の誤りの理由の番号。型だけは番号の範囲で、他はキーの番号の範囲。
const KEYED: [(u16, u32); 6] = [(SYMS, 5), (ACTS, 7), (BEHAVES, 9), (EXPLICITS, 11), (MODMAP, 13), (VMODMAP, 15)];

/// 頼まれた部分。
struct Asked {
    present: u16,
    virtual_mods: u16,
    types: Run,
    /// [`KEYED`] の順のキーの範囲。
    keyed: [Run; 6],
}

/// 全ての部分と、部分ごとの範囲を読む。
fn asked(fields: &mut Fields<'_>) -> Result<(u16, Asked), Fail> {
    let spec = fields.u16()?;
    let full = fields.u16()?;
    let partial = fields.u16()?;
    let types = Run::read(fields)?;
    // 記号・動作・振る舞いの後に仮の修飾の旗があり、明示・修飾・仮の修飾が続く。
    let [syms, acts, behaviors] = [Run::read(fields)?, Run::read(fields)?, Run::read(fields)?];
    let virtual_mods = fields.u16()?;
    let keyed = [syms, acts, behaviors, Run::read(fields)?, Run::read(fields)?, Run::read(fields)?];
    fields.skip(2)?;
    fields.done()?;
    keyboard(spec)?;
    if full & partial != 0 {
        return Err(Fail::Error(Code::Match, value(1, u32::from(full & partial))));
    }
    legal(2, u32::from(full), u32::from(ALL_PARTS))?;
    legal(3, u32::from(partial), u32::from(ALL_PARTS))?;
    let types = chosen_types(full, partial, types)?;
    let mut chosen = [Run::default(); 6];
    for ((part, reason), (run, out)) in KEYED.into_iter().zip(keyed.into_iter().zip(&mut chosen)) {
        if full & part != 0 {
            *out = Run { first: MIN_KEY, count: 248 };
        } else if partial & part != 0 {
            range(reason, run)?;
            *out = run;
        }
    }
    let virtual_mods = if full & VMODS != 0 { u16::MAX } else if partial & VMODS != 0 { virtual_mods } else { 0 };
    Ok((spec, Asked { present: full | partial, virtual_mods, types, keyed: chosen }))
}

/// 型の番号の範囲。
fn chosen_types(full: u16, partial: u16, run: Run) -> Result<Run, Fail> {
    if full & TYPES != 0 {
        return Ok(Run { first: 0, count: TYPE_COUNT });
    }
    if partial & TYPES == 0 {
        return Ok(Run::default());
    }
    if u16::from(run.first).saturating_add(u16::from(run.count)) > u16::from(TYPE_COUNT) {
        let bad = u32::from(TYPE_COUNT).wrapping_shl(16) | u32::from(run.first).wrapping_shl(8) | u32::from(run.count);
        return Err(Fail::Error(Code::Value, value(4, bad)));
    }
    Ok(run)
}

/// キーの範囲を確かめる。
fn range(reason: u32, run: Run) -> Result<(), Fail> {
    let last = u32::from(run.first).wrapping_add(u32::from(run.count)).wrapping_sub(1);
    if last > u32::from(MAX_KEY) {
        let bad = u32::from(run.first).wrapping_shl(16) | u32::from(run.count).wrapping_shl(8) | u32::from(MAX_KEY);
        return Err(Fail::Error(Code::Value, value(reason, bad)));
    }
    if run.first < MIN_KEY {
        let bad = u32::from(run.first).wrapping_shl(16) | u32::from(MIN_KEY);
        return Err(Fail::Error(Code::Value, value(reason.wrapping_add(1), bad)));
    }
    Ok(())
}

impl Server {
    pub(super) fn xkb_get_map(&mut self, client: Client, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let (spec, mut asked) = asked(fields)?;
        let device = keyboard(spec)?;
        // 中身の無い部分は、有る旗から外れて範囲も 0 になる。
        let mut parts = vec![(&mut asked.types, TYPES)];
        parts.extend(asked.keyed.iter_mut().zip(KEYED.map(|(part, _)| part)));
        for (run, part) in parts {
            if run.count == 0 {
                asked.present &= !part;
                *run = Run::default();
            }
        }
        if asked.virtual_mods == 0 {
            asked.present &= !VMODS;
        }
        self.reply(client, device, |out| written(out, &asked));
        Ok(())
    }
}

/// キーごとの表のうち、範囲にある行。
fn within<T: Copy>(table: &[(u8, T)], run: Run) -> Vec<(u8, T)> {
    let mut found = Vec::new();
    for &(code, held) in table {
        if run.holds(code) {
            found.push((code, held));
        }
    }
    found
}

/// 範囲にあるキーと記号と動作の数。
fn totals(syms: Run, acts: Run) -> (usize, usize) {
    let (mut sym_count, mut act_count) = (0_usize, 0_usize);
    for code in syms.codes() {
        if let Some(keys) = xkb::key_symbols(code) {
            sym_count = sym_count.saturating_add(keys.syms.len());
        }
    }
    for (_, chosen) in within(&ACTIONS, acts) {
        act_count = act_count.saturating_add(chosen.len());
    }
    (sym_count, act_count)
}

/// 範囲にあるキーの振る舞い。
fn behaved(run: Run) -> Vec<[u8; 3]> {
    let mut found = Vec::new();
    for &[code, kind, data] in &BEHAVIORS {
        if run.holds(code) {
            found.push([code, kind, data]);
        }
    }
    found
}

/// 範囲にあるキーの (番号, 値) の並び。
fn pairs(table: &[(u8, u8)], run: Run) -> Vec<u8> {
    let mut bytes = Vec::new();
    for (code, held) in within(table, run) {
        bytes.push(code);
        bytes.push(held);
    }
    bytes
}

/// 32 バイトより後の欄と、部分の中身。
fn written(out: Writer, asked: &Asked) -> Writer {
    let [syms, acts, behaviors, explicit, modmap, vmodmap] = asked.keyed;
    let (total_syms, total_acts) = totals(syms, acts);
    let behaved = behaved(behaviors);
    let count = |number: usize| -> u8 { sake_num::Clamped::clamped(number) };
    let mut out = out.u16(0).u8(MIN_KEY).u8(MAX_KEY).u16(asked.present).u8(asked.types.first).u8(asked.types.count).u8(TYPE_COUNT);
    out = out.u8(syms.first).u16(sake_num::Clamped::clamped(total_syms)).u8(syms.count);
    out = out.u8(acts.first).u16(sake_num::Clamped::clamped(total_acts)).u8(acts.count);
    out = out.u8(behaviors.first).u8(behaviors.count).u8(count(behaved.len()));
    out = out.u8(explicit.first).u8(explicit.count).u8(count(within(&EXPLICIT, explicit).len()));
    out = out.u8(modmap.first).u8(modmap.count).u8(count(within(&MODIFIER_MAP, modmap).len()));
    out = out.u8(vmodmap.first).u8(vmodmap.count).u8(count(within(&VIRTUAL_MODIFIER_MAP, vmodmap).len()));
    // 仮の修飾の旗の欄と、仮の修飾を持つキーの表の値は、Xorg が相手のバイトの順に直さない。
    out = out.u8(0).raw(&asked.virtual_mods.to_le_bytes());
    let out = types(out, asked.types);
    let out = symbols(out, syms);
    let mut out = actions(out, acts);
    for [code, kind, data] in behaved {
        out = out.u8(code).u8(kind).u8(data).u8(0);
    }
    let chosen = virtual_mods(asked.virtual_mods);
    let out = out.padded(&chosen);
    let mut out = out.padded(&pairs(&EXPLICIT, explicit)).padded(&pairs(&MODIFIER_MAP, modmap));
    for (code, held) in within(&VIRTUAL_MODIFIER_MAP, vmodmap) {
        out = out.u8(code).u8(0).raw(&held.to_le_bytes());
    }
    out
}

/// `asked` の旗の仮の修飾の、実の修飾。
fn virtual_mods(asked: u16) -> Vec<u8> {
    let mut found = Vec::new();
    let mut flag = 1_u16;
    for real in VIRTUAL_MODIFIERS {
        if asked & flag != 0 {
            found.push(real);
        }
        flag = flag.wrapping_shl(1);
    }
    found
}

fn types(mut out: Writer, run: Run) -> Writer {
    for index in run.codes() {
        let Some(named) = xkb::key_type(index) else { continue };
        out = out.u8(named.mods.mask).u8(named.mods.real).u16(named.mods.virtual_mods).u8(named.levels);
        out = out.u8(sake_num::Clamped::clamped(named.entries.len())).u8(u8::from(named.preserve.is_some())).u8(0);
        for entry in named.entries {
            out = out.u8(entry.active).u8(entry.mods.mask).u8(entry.level).u8(entry.mods.real).u16(entry.mods.virtual_mods).u16(0);
        }
        for kept in named.preserve.into_iter().flatten() {
            out = out.u8(kept.mask).u8(kept.real).u16(kept.virtual_mods);
        }
    }
    out
}

fn symbols(mut out: Writer, run: Run) -> Writer {
    for code in run.codes() {
        let Some(keys) = xkb::key_symbols(code) else { continue };
        for named in keys.types {
            out = out.u8(named);
        }
        out = out.u8(keys.group_info).u8(keys.width).u16(sake_num::Clamped::clamped(keys.syms.len()));
        for &sym in keys.syms {
            out = out.u32(sym);
        }
    }
    out
}

/// キーごとの動作の数と、続けて動作。
fn actions(out: Writer, run: Run) -> Writer {
    if run.count == 0 {
        return out;
    }
    let mut counts = Vec::new();
    for code in run.codes() {
        let mut count = 0;
        for (_, chosen) in within(&ACTIONS, Run { first: code, count: 1 }) {
            count = sake_num::Clamped::clamped(chosen.len());
        }
        counts.push(count);
    }
    let mut out = out.padded(&counts);
    for (_, acts) in within(&ACTIONS, run) {
        for act in acts {
            out = out.raw(act);
        }
    }
    out
}
