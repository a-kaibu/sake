//! 絵の記述子を読み終えて、絵を作る側。

use super::bytes::palette;
use super::{Found, Step, Walk, Want};

impl Walk {
    /// 絵の記述子を読んだ後。パレットの無い絵は符号の大きさを見る。
    ///
    /// # 契約
    /// - 拒む: 全体のパレットと符号の大きさが窓の切れ目にかかる形は `Unmeasured` @test(sake_windowscodecs_core::incoming::gif::tests::unmeasured_shapes_stop)
    /// - 後: 読み終え、または符号の大きさの読み足し @test(sake_windowscodecs_core::incoming::gif::tests::the_order_matches_windows)
    pub(super) fn described(&mut self) -> Step {
        let [_, _, _, _, _, _, _, _, flags] = self.descriptor;
        let local = palette(flags);
        if local == 0 {
            return self.look(Want::CodeSize);
        }
        let code = self.block.saturating_add(10).saturating_add(u64::from(local));
        if self.byte(code).is_none() {
            return Step::Unmeasured;
        }
        self.opened()
    }

    /// 読み終えた絵。
    ///
    /// # 契約
    /// - 後: 見出しと制御と記述子と位置 @test(sake_windowscodecs_core::incoming::gif::tests::the_order_matches_windows)
    pub(super) fn opened(&mut self) -> Step {
        let [_, _, _, _, _, _, _, _, flags] = self.descriptor;
        let local = u64::from(palette(flags));
        let table = self.block.saturating_add(10);
        let Some(colours) = self.bytes(table, local).map(<[u8]>::to_vec) else { return Step::Unmeasured };
        let Some(code) = self.byte(table.saturating_add(local)) else { return Step::Unmeasured };
        let blocks = if self.loading.is_none() { self.seen.shot(self.block) } else { Box::default() };
        let found = Found {
            blocks,
            screen: core::mem::take(&mut self.screen),
            control: self.control,
            descriptor: self.descriptor,
            local: colours,
            code,
            at: self.block,
            from: self.from,
            window: core::mem::take(&mut self.window),
        };
        match self.framed(found) {
            Ok(step) => step,
            Err(found) => Step::Found(found),
        }
    }
}
