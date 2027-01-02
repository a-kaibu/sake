//! `XIQueryPointer`。

use super::devices::POINTER;
use crate::server::{Client, Code, Fail, ROOT, Server, WindowId};
use crate::wire::Fields;

/// ボタンの旗の 4 バイトの数 (番号 0 から 255)。
const BUTTON_WORDS: u16 = 8;

impl Server {
    pub(super) fn xi_query_pointer(&mut self, client: Client, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let window = WindowId(fields.u32()?);
        let device = fields.u16()?;
        fields.skip(2)?;
        fields.done()?;
        // 中核のポインタだけが画面の位置を持つ。付いている装置と鍵盤は持たない。
        if device != POINTER {
            return Err(Fail::Error(Code::Device, u32::from(device)));
        }
        self.window(window)?;
        let at = self.pointer.at;
        let origin = self.windows.origin(window);
        let child = self.child_towards(window, self.windows.at(at));
        let fixed = |value: i32| i32::cast_unsigned(value.saturating_mul(1 << 16));
        self.reply(client, 40, |out| {
            out.u32(ROOT.0)
                .u32(WindowId::or_none(child))
                .u32(fixed(at.x))
                .u32(fixed(at.y))
                .u32(fixed(at.x.saturating_sub(origin.x)))
                .u32(fixed(at.y.saturating_sub(origin.y)))
                .u8(1)
                .u8(0)
                .u16(BUTTON_WORDS)
                // 修飾キーと、その組 (押しているキーは無い)。
                .zeros(20)
                .zeros(usize::from(BUTTON_WORDS).saturating_mul(4))
        });
        Ok(())
    }
}
