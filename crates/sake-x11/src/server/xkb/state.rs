//! 修飾とボタンの状態。`XkbGetState` と `XkbStateNotify`。

use super::*;
use crate::keyboard::Motion;
use crate::keyboard::xkb::MODIFIER_MAP;
use crate::wire::Writer;

/// 修飾のキーが変える、状態の欄 (`XkbStateNotify` の変化の旗)。状態・押している修飾・中核との互換・掴みと引きの修飾。
const MODIFIER_PARTS: u16 = 0x1F03;
/// ボタンの状態の旗。
const BUTTON_PARTS: u16 = 0x2000;

/// `XkbStateNotify` の原因。
#[derive(Clone, Copy)]
pub(in crate::server) enum Cause {
    Key { motion: Motion, code: u8 },
    Button { motion: Motion, button: u8 },
}

/// 修飾の状態の組。固定とラッチを掛けるキーは打たないので、押している修飾がそのまま状態。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::server) struct Held {
    pub(in crate::server) modifiers: u8,
    pub(in crate::server) buttons: u16,
}

impl Held {
    /// キー `code` を押す・放した後の状態。修飾のキーでなければ変わらない。
    ///
    /// # 契約
    /// - 後: 同じキーを押して放すと、その前に押していなければ元に戻る @test(a_press_and_release_restores_the_state)
    fn after(self, motion: Motion, code: u8) -> Held {
        let flag = MODIFIER_MAP.iter().find(|&&(key, _)| key == code).map_or(0, |&(_, flag)| flag);
        let modifiers = match motion {
            Motion::Down => self.modifiers | flag,
            Motion::Up => self.modifiers & !flag,
        };
        Held { modifiers, ..self }
    }
}

impl Server {
    /// キーを打った後の修飾を覚え、変わっていれば知らせる。
    pub(in crate::server) fn xkb_key(&mut self, motion: Motion, code: u8) {
        let next = self.held.after(motion, code);
        if next != self.held {
            self.held = next;
            self.xkb_state_notify(Cause::Key { motion, code }, MODIFIER_PARTS);
        }
    }

    /// ボタンの状態の旗 `buttons` を覚え、変わっていれば知らせる。
    pub(in crate::server) fn xkb_buttons(&mut self, motion: Motion, button: u8, buttons: u16) {
        if buttons != self.held.buttons {
            self.held.buttons = buttons;
            self.xkb_state_notify(Cause::Button { motion, button }, BUTTON_PARTS);
        }
    }

    /// 状態が変わらなくても、ボタンの状態を知らせる。
    pub(in crate::server) fn xkb_buttons_again(&mut self, motion: Motion, button: u8) {
        self.xkb_state_notify(Cause::Button { motion, button }, BUTTON_PARTS);
    }

    fn xkb_state_notify(&mut self, cause: Cause, changed: u16) {
        let (held, time) = (self.held, self.time);
        let (code, kind) = match cause {
            Cause::Key { motion: Motion::Down, code } => (code, 2),
            Cause::Key { motion: Motion::Up, code } => (code, 3),
            Cause::Button { motion: Motion::Down, button } => (button, 4),
            Cause::Button { motion: Motion::Up, button } => (button, 5),
        };
        for connection in self.clients.values_mut() {
            let reported = connection.xkb.state_details & changed;
            let Some(order) = connection.order() else { continue };
            if reported == 0 {
                continue;
            }
            let mods = held.modifiers;
            let event = Writer::new(order).u8(EVENT).u8(2).u16(connection.sequence).u32(time).u8(MASTER_KEYBOARD);
            let event = event.u8(mods).u8(mods).u8(0).u8(0).u8(0).u16(0).u16(0).u8(0).u8(mods);
            let event = event.u8(mods).u8(mods).u8(mods).u8(mods).u16(held.buttons).u16(changed).u8(code).u8(kind).u8(0).u8(0);
            connection.core_message(event.finish());
        }
    }

    pub(super) fn xkb_get_state(&mut self, client: Client, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let spec = fields.u16()?;
        fields.skip(2)?;
        fields.done()?;
        let device = keyboard(spec)?;
        let held = self.held;
        self.reply(client, device, |out| {
            let out = out.u8(held.modifiers).u8(held.modifiers).u8(0).u8(0).u8(0).u8(0).u16(0).u16(0);
            out.u8(held.modifiers).zeros(5).u16(held.buttons)
        });
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    proptest! {
        #[test]
        fn a_press_and_release_restores_the_state(code in any::<u8>(), buttons in any::<u16>()) {
            let before = Held { modifiers: 0, buttons };
            prop_assert_eq!(before.after(Motion::Down, code).after(Motion::Up, code), before);
        }
    }
}
