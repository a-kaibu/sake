//! `XIGrabDevice`・`XIUngrabDevice`。中核の掴みと同じ掴みを、XInput2 の出来事を受ける形で持つ。

use super::select::read_mask;
use super::{XINPUT, devices, events};
use crate::server::grab::{Held, Wants};
use crate::server::input::Device;
use crate::server::{Client, Code, Fail, Server, Unsupported, WindowId};
use crate::wire::Fields;

/// 掴める装置 (中核のポインタとキーボード) の種類。
fn master(id: u16) -> Result<Device, Fail> {
    match id {
        events::POINTER => Ok(Device::Pointer),
        events::KEYBOARD => Ok(Device::Keyboard),
        // 装置一つの掴みは、中核の装置からその装置を外すので、別の決まりになる。
        other if devices::exists(other) => Err(Fail::Unsupported(Unsupported::Request(XINPUT))),
        other => Err(Fail::Error(Code::Device, u32::from(other))),
    }
}

impl Server {
    pub(super) fn xi_grab_device(&mut self, client: Client, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let window = WindowId(fields.u32()?);
        let time = fields.u32()?;
        let cursor = fields.u32()?;
        let id = fields.u16()?;
        let mode = fields.u8()?;
        let paired = fields.u8()?;
        let owner_events = fields.u8()?;
        fields.skip(1)?;
        let length = usize::from(fields.u16()?).saturating_mul(4);
        let bytes = fields.bytes(length)?.to_vec();
        fields.done()?;
        let device = master(id)?;
        let (chosen, unknown) = read_mask(&bytes);
        if let Some(event) = unknown {
            return Err(Fail::Error(Code::Value, event));
        }
        let modes = match device {
            Device::Pointer => [mode, paired],
            Device::Keyboard => [paired, mode],
        };
        let held = Held { client, window, owner_events: owner_events == 1, wants: Wants::Xi(chosen) };
        let wanted = self.wanted(held, owner_events, modes, time)?;
        if cursor != 0 && !self.resources.cursor(cursor) {
            return Err(Fail::Error(Code::Cursor, cursor));
        }
        // 止めて掴むことは起こせない。
        if modes != [1, 1] {
            return Err(Fail::Unsupported(Unsupported::Argument(XINPUT)));
        }
        let status = match device {
            Device::Pointer => self.hold_pointer(&wanted),
            Device::Keyboard => self.hold_keyboard(&wanted),
        };
        self.reply(client, 51, |out| out.u8(status).zeros(23));
        Ok(())
    }

    pub(super) fn xi_ungrab_device(&mut self, client: Client, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let time = fields.u32()?;
        let id = fields.u16()?;
        fields.skip(2)?;
        fields.done()?;
        let device = master(id)?;
        self.ungrab_xi(client, device, time);
        Ok(())
    }
}
