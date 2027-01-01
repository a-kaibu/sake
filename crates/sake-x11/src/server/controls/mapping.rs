//! ポインタのボタンの割り当て。決まりは Xorg の `dix/devices.c`。

use super::super::{Client, Code, Fail, Server};
use crate::wire::Fields;

/// Xorg の仮想のポインタのボタンの数。
const BUTTONS: usize = 10;

/// 物理のボタン 1 から順の、届けるボタンの番号 (0 は届けない)。
#[derive(Clone, Copy, Debug)]
pub(in super::super) struct ButtonMap([u8; BUTTONS]);

impl Default for ButtonMap {
    fn default() -> ButtonMap {
        ButtonMap([1, 2, 3, 4, 5, 6, 7, 8, 9, 10])
    }
}

impl ButtonMap {
    /// 左のボタンを押したときに届ける番号。
    pub(in super::super) const fn first(self) -> u8 {
        let [first, ..] = self.0;
        first
    }
}

impl Server {
    pub(in super::super) fn get_pointer_mapping(&mut self, client: Client, fields: &Fields<'_>) -> Result<(), Fail> {
        fields.done()?;
        let map = self.controls.buttons.0;
        // ボタンの数は 2 バイト目。
        self.reply(client, 10, |out| out.zeros(24).raw(&map).zeros(2));
        Ok(())
    }

    pub(in super::super) fn set_pointer_mapping(&mut self, client: Client, count: u8, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let given = fields.bytes(usize::from(count))?;
        fields.end()?;
        let map = <[u8; BUTTONS]>::try_from(given).map_err(|_| Fail::Error(Code::Value, u32::from(count)))?;
        let mut seen = [false; 256];
        for button in map {
            let Some(seen) = seen.get_mut(usize::from(button)) else { continue };
            if button != 0 && *seen {
                return Err(Fail::Error(Code::Value, u32::from(button)));
            }
            *seen = true;
        }
        self.controls.buttons = ButtonMap(map);
        // 返事の前に、すべての接続へ MappingNotify (ポインタ)。
        let clients: Vec<Client> = self.clients.keys().copied().collect();
        for other in clients {
            self.event(other, 34, 0, |out| out.u8(2));
        }
        // MappingSuccess。
        self.reply(client, 0, |out| out);
        Ok(())
    }
}
