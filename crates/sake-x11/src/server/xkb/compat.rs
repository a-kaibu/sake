//! `XkbGetCompatMap`・`XkbGetIndicatorMap`・`XkbGetIndicatorState`・`XkbGetControls`。

use super::*;
use crate::keyboard::xkb::{CONTROLS, GROUP_COMPAT, INDICATORS, INTERPRETS, Indicator, Interpret, Mods, REAL_INDICATORS};
use crate::wire::Writer;

impl Server {
    pub(super) fn xkb_get_compat_map(&mut self, client: Client, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let spec = fields.u16()?;
        let groups = fields.u8()?;
        let all = fields.u8()?;
        let mut first = fields.u16()?;
        let mut count = fields.u16()?;
        fields.done()?;
        let device = keyboard(spec)?;
        let total: u16 = sake_num::Clamped::clamped(INTERPRETS.len());
        if all != 0 {
            (first, count) = (0, total);
        } else if count > 0 && u32::from(first).saturating_add(u32::from(count)) > u32::from(total) {
            return Err(Fail::Error(Code::Value, value(5, u32::from(total))));
        }
        let chosen: Vec<&Interpret> = INTERPRETS.iter().skip(usize::from(first)).take(usize::from(count)).collect();
        let named: Vec<&Mods> = selected(&GROUP_COMPAT, u32::from(groups));
        self.reply(client, device, |out| {
            let mut out = out.u8(groups).u8(0).u16(first).u16(count).u16(total).zeros(16);
            for interpret in chosen {
                out = out.u32(interpret.sym).raw(&interpret.matching).raw(&interpret.action);
            }
            named.into_iter().fold(out, |out, mods| out.u8(mods.mask).u8(mods.real).u16(mods.virtual_mods))
        });
        Ok(())
    }

    pub(super) fn xkb_get_indicator_map(&mut self, client: Client, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let spec = fields.u16()?;
        fields.skip(2)?;
        let which = fields.u32()?;
        fields.done()?;
        let device = keyboard(spec)?;
        let chosen: Vec<&Indicator> = selected(&INDICATORS, which);
        self.reply(client, device, |out| {
            let count: u8 = sake_num::Clamped::clamped(chosen.len());
            let out = out.u32(which).u32(REAL_INDICATORS).u8(count).zeros(15);
            chosen.into_iter().fold(out, |out, map| {
                let out = out.raw(&map.which).u8(map.mods.mask).u8(map.mods.real).u16(map.mods.virtual_mods);
                out.u32(map.controls)
            })
        });
        Ok(())
    }

    /// 固定した修飾は無いので、灯りは点かない。
    pub(super) fn xkb_get_indicator_state(&mut self, client: Client, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let spec = fields.u16()?;
        fields.skip(2)?;
        fields.done()?;
        let device = keyboard(spec)?;
        self.reply(client, device, |out| out.u32(0));
        Ok(())
    }

    pub(super) fn xkb_get_controls(&mut self, client: Client, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let spec = fields.u16()?;
        fields.skip(2)?;
        fields.done()?;
        let device = keyboard(spec)?;
        self.reply(client, device, controls);
        Ok(())
    }
}

/// `which` の旗が立つ番号の行。
fn selected<T>(table: &[T], which: u32) -> Vec<&T> {
    let mut found = Vec::new();
    let mut flag = 1_u32;
    for row in table {
        if which & flag != 0 {
            found.push(row);
        }
        flag = flag.wrapping_shl(1);
    }
    found
}

fn controls(out: Writer) -> Writer {
    let out = CONTROLS.words.iter().fold(out.raw(&CONTROLS.bytes), |out, &word| out.u16(word));
    let out = out.i16(i32::from(CONTROLS.mouse_keys_curve));
    let out = CONTROLS.access_words.iter().fold(out, |out, &word| out.u16(word));
    let out = CONTROLS.longs.iter().fold(out, |out, &long| out.u32(long));
    out.raw(&CONTROLS.per_key_repeat)
}
