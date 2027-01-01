//! アトムと性質の要求。

use sake_num::{Absent, OrAbsent as _};
use crate::atom::Atom;
use crate::server::{Client, Code, Fail, Server, Unsupported};
use crate::server::id::WindowId;
use crate::server::property::{Format, Property};
use crate::server::window::mask;
use crate::wire::{Fields, pad};
use super::at_most;

impl Server {
    pub(super) fn intern_atom(&mut self, client: Client, only_if_exists: u8, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let length = usize::from(fields.u16()?);
        fields.skip(2)?;
        let name = fields.bytes(length)?;
        fields.end()?;
        at_most(u32::from(only_if_exists), 1)?;
        let atom = if only_if_exists == 1 {
            self.atoms.find(name).absent(Absent::NotFound, Atom(0))
        } else {
            self.atoms.intern(name).ok_or(Fail::Unsupported(Unsupported::Argument(16)))?
        };
        self.reply(client, 0, |out| out.u32(atom.0));
        Ok(())
    }

    pub(in crate::server) fn atom(&self, atom: Atom) -> Result<&[u8], Fail> {
        self.atoms.name(atom).ok_or(Fail::Error(Code::Atom, atom.0))
    }

    pub(super) fn get_atom_name(&mut self, client: Client, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let atom = Atom(fields.u32()?);
        fields.done()?;
        let name = self.atom(atom)?.to_vec();
        let length = u16::try_from(name.len()).map_err(|_| Fail::Unsupported(Unsupported::Argument(17)))?;
        self.reply(client, 0, |out| out.u16(length).zeros(22).raw(&name));
        Ok(())
    }

    pub(super) fn property_notify(&mut self, window: WindowId, atom: Atom, deleted: bool) {
        let time = self.time;
        for client in self.listeners(window, mask::PROPERTY) {
            self.event(client, 28, 0, |out| out.u32(window.0).u32(atom.0).u32(time).u8(u8::from(deleted)));
        }
    }

    pub(super) fn change_property(&mut self, mode: u8, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let id = WindowId(fields.u32()?);
        let property = Atom(fields.u32()?);
        let kind = Atom(fields.u32()?);
        let bits = fields.u8()?;
        fields.skip(3)?;
        let count = sake_num::host_len(fields.u32()?);
        at_most(u32::from(mode), 2)?;
        let format = Format::new(bits).ok_or(Fail::Error(Code::Value, u32::from(bits)))?;
        let length = count.checked_mul(format.size()).ok_or(Fail::Error(Code::Length, 0))?;
        let data = format.reorder(fields.order(), fields.bytes(length)?);
        if fields.remaining() != pad(length) {
            return Err(Fail::Error(Code::Length, 0));
        }
        self.window(id)?;
        self.atom(property)?;
        self.atom(kind)?;
        let Some(window) = self.windows.get_mut(id) else { return Ok(()) };
        let next = match (window.properties.get(property), mode) {
            (None, _) | (Some(_), 0) => Property { kind, format, data },
            (Some(old), _) => {
                if old.kind != kind || old.format != format {
                    return Err(Fail::Error(Code::Match, 0));
                }
                let joined = if mode == 1 { [data, old.data.clone()].concat() } else { [old.data.clone(), data].concat() };
                Property { kind, format, data: joined }
            }
        };
        window.properties.insert(property, next);
        self.property_notify(id, property, false);
        Ok(())
    }

    pub(super) fn delete_property(&mut self, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let id = WindowId(fields.u32()?);
        let property = Atom(fields.u32()?);
        fields.done()?;
        self.window(id)?;
        self.atom(property)?;
        let removed = self.windows.get_mut(id).and_then(|window| window.properties.remove(property)).is_some();
        if removed {
            self.property_notify(id, property, true);
        }
        Ok(())
    }

    /// `RotateProperties`: 名前の並びの値を `delta` 個先の名前に移し、それぞれを知らせる。
    pub(super) fn rotate_properties(&mut self, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let id = WindowId(fields.u32()?);
        let count = usize::from(fields.u16()?);
        let [low, high] = fields.array()?;
        let delta = i16::from_le_bytes([fields.order().u16([low, high]).to_le_bytes()[0], fields.order().u16([low, high]).to_le_bytes()[1]]);
        let mut names = Vec::with_capacity(count);
        for _ in 0..count {
            names.push(Atom(fields.u32()?));
        }
        fields.done()?;
        self.window(id)?;
        for (at, &name) in names.iter().enumerate() {
            self.atom(name)?;
            let repeated = names.iter().skip(at.saturating_add(1)).any(|other| *other == name);
            if repeated || self.window(id)?.properties.get(name).is_none() {
                return Err(Fail::Error(Code::Match, 0));
            }
        }
        // 負の `delta` は、数を法にして正にする。
        let Some(shift) = i32::from(delta).checked_rem_euclid(i32::try_from(count).unwrap_or(0)).and_then(|shift| usize::try_from(shift).ok()) else { return Ok(()) };
        if shift == 0 {
            return Ok(());
        }
        for &name in &names {
            self.property_notify(id, name, false);
        }
        if let Some(window) = self.windows.get_mut(id) {
            window.properties.rotate(&names, shift);
        }
        Ok(())
    }

    pub(super) fn get_property(&mut self, client: Client, delete: u8, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let id = WindowId(fields.u32()?);
        let property = Atom(fields.u32()?);
        // 0 は AnyPropertyType。
        let wanted = fields.u32()?;
        let wanted = (wanted != 0).then_some(Atom(wanted));
        let offset = fields.u32()?;
        let longs = fields.u32()?;
        fields.done()?;
        at_most(u32::from(delete), 1)?;
        let window = self.window(id)?;
        self.atom(property)?;
        if let Some(wanted) = wanted {
            self.atom(wanted)?;
        }
        let Some(found) = window.properties.get(property) else {
            self.reply(client, 0, |out| out.u32(0).u32(0).u32(0));
            return Ok(());
        };
        let (kind, format, total) = (found.kind, found.format, found.data.len());
        if wanted.is_some_and(|wanted| wanted != kind) {
            let total = sake_num::len32(total).ok_or(Fail::Unsupported(Unsupported::Argument(20)))?;
            self.reply(client, format.bits(), |out| out.u32(kind.0).u32(total).u32(0));
            return Ok(());
        }
        let start = sake_num::host_len(offset).checked_mul(4).filter(|start| *start <= total).ok_or(Fail::Error(Code::Value, offset))?;
        let length = sake_num::host_len(longs).saturating_mul(4).min(total.saturating_sub(start));
        let after = total.saturating_sub(start).saturating_sub(length);
        let value = found.data.get(start..).and_then(|rest| rest.get(..length)).ok_or(Fail::Error(Code::Value, offset))?;
        let value = format.reorder(fields.order(), value);
        let after32 = sake_num::len32(after).ok_or(Fail::Unsupported(Unsupported::Argument(20)))?;
        let units = sake_num::len32(length.checked_div(format.size()).absent(Absent::DividedByZero, 0)).ok_or(Fail::Unsupported(Unsupported::Argument(20)))?;
        let deleted = delete == 1 && after == 0;
        // Xorg は、消すことを知らせてから返事を送る。
        if deleted {
            self.property_notify(id, property, true);
        }
        self.reply(client, format.bits(), |out| out.u32(kind.0).u32(after32).u32(units).zeros(12).raw(&value));
        if deleted && let Some(window) = self.windows.get_mut(id) {
            window.properties.remove(property);
        }
        Ok(())
    }
}
