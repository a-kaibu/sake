//! 窓の中の塊を見て、次に要るバイトを決める側。

use super::super::{Answer, Ask};
use super::bytes::{palette, span};
use super::{Walk, Found, Inside, Stage, Step, Want, APPLICATION, DESCRIPTOR, SCREEN, WINDOW};

impl Walk {
    /// 次の呼び出しを出して、`stage` で待つ。
    ///
    /// # 契約
    /// - 後: 呼び出し @test(sake_windowscodecs_core::incoming::gif::tests::the_order_matches_windows)
    pub(super) const fn ask(&mut self, stage: Stage, ask: Ask) -> Step {
        self.stage = stage;
        Step::Ask(ask)
    }

    /// 読みの答えだけ流れの位置を進める。
    ///
    /// # 契約
    /// - 後: 読めた長さを足す @test(sake_windowscodecs_core::incoming::gif::tests::the_order_matches_windows)
    pub(super) fn advance(&mut self, answer: &Answer) {
        let read = match u64::try_from(answer.bytes.len()) {
            Ok(read) => read,
            Err(core::num::TryFromIntError { .. }) => u64::MAX,
        };
        self.position = self.position.saturating_add(read);
    }

    /// 窓に持つバイト数。
    ///
    /// # 契約
    /// - 後: 窓の長さ @test(sake_windowscodecs_core::incoming::gif::tests::the_order_matches_windows)
    pub(super) fn held(&self) -> u64 {
        match u64::try_from(self.window.len()) {
            Ok(held) => held,
            Err(core::num::TryFromIntError { .. }) => u64::MAX,
        }
    }

    /// 窓の中の `at` のバイト。
    ///
    /// # 契約
    /// - 拒む: 窓の外は `None` @test(sake_windowscodecs_core::incoming::gif::tests::the_order_matches_windows)
    pub(super) fn byte(&self, at: u64) -> Option<u8> {
        let inside = usize::try_from(at.checked_sub(self.from)?).ok()?;
        self.window.get(inside).copied()
    }

    /// 窓の `at` から `len` バイト。
    ///
    /// # 契約
    /// - 拒む: 窓に足りなければ `None` @test(sake_windowscodecs_core::incoming::gif::tests::the_order_matches_windows)
    pub(super) fn bytes(&self, at: u64, len: u64) -> Option<&[u8]> {
        span(&self.window, self.from, at..at.checked_add(len)?)
    }

    /// 要るものの始まりの位置。
    ///
    /// # 契約
    /// - 後: 塊の区切りからの決まった所か、小塊の位置 @test(sake_windowscodecs_core::incoming::gif::tests::the_order_matches_windows)
    pub(super) const fn wanted(&self, want: Want) -> u64 {
        match want {
            Want::Introducer => self.block,
            Want::Label | Want::Descriptor => self.block.saturating_add(1),
            Want::Length { at, label: _ } => at,
            Want::Name { at } => at.saturating_add(1),
            Want::Terminator => self.block.saturating_add(7),
            Want::CodeSize => self.block.saturating_add(10),
        }
    }

    /// 要るものの終わりの位置。
    ///
    /// # 契約
    /// - 後: 記述子は 9 バイト、アプリの名前は 11 バイト、ほかは 1 バイト @test(sake_windowscodecs_core::incoming::gif::tests::the_order_matches_windows)
    pub(super) const fn wanted_end(&self, want: Want) -> u64 {
        let len = match want {
            Want::Descriptor => DESCRIPTOR,
            Want::Name { .. } => 11,
            Want::Introducer | Want::Label | Want::Length { .. } | Want::Terminator | Want::CodeSize => 1,
        };
        self.wanted(want).saturating_add(len)
    }

    /// 最初の塊へ進む。
    ///
    /// # 契約
    /// - 後: 最初の塊の区切り @test(sake_windowscodecs_core::incoming::gif::tests::the_order_matches_windows)
    pub(super) fn begin(&mut self) -> Step {
        let Some(&flags) = self.window.get(10) else { return Step::Unmeasured };
        let Ok(len) = usize::try_from(SCREEN.saturating_add(palette(flags))) else { return Step::Unmeasured };
        let Some(screen) = self.window.get(..len) else { return Step::Unmeasured };
        self.screen = screen.to_vec();
        self.enter(u64::from(SCREEN.saturating_add(palette(flags))))
    }

    /// 位置 `block` の塊へ進む。
    ///
    /// # 契約
    /// - 後: 区切りを見るか、読み足す @test(sake_windowscodecs_core::incoming::gif::tests::the_order_matches_windows)
    pub(super) fn enter(&mut self, block: u64) -> Step {
        self.block = block;
        self.forget();
        self.look(Want::Introducer)
    }

    /// 要るものが窓にあれば先へ進み、無ければ読み足す。記述子とアプリの名前は、窓の残りを前に詰めて残りを読む。
    ///
    /// # 契約
    /// - 拒む: 測っていない形は `Unmeasured` @test(sake_windowscodecs_core::incoming::gif::tests::unmeasured_shapes_stop)
    /// - 後: 流れの呼び出しか、読み終え @test(sake_windowscodecs_core::incoming::gif::tests::the_order_matches_windows)
    pub(super) fn look(&mut self, want: Want) -> Step {
        let at = self.wanted(want);
        match want {
            Want::Descriptor | Want::Name { .. } => {
                let end = self.from.saturating_add(self.held());
                let needed = self.wanted_end(want);
                if end < needed && end >= at {
                    return self.gather(want, at, end);
                }
            }
            Want::Introducer | Want::Label | Want::Length { .. } | Want::Terminator | Want::CodeSize => {}
        }
        if self.byte(at).is_none() {
            if at == self.position {
                return self.ask(Stage::Fill(want), Ask::Read { len: WINDOW });
            }
            return self.ask(Stage::Seek(want), Ask::Go { at });
        }
        self.found(want, at)
    }

    /// 窓の `at` から `end` までを前に詰めて、残りを読み足す。
    ///
    /// # 契約
    /// - 後: 窓の残りを引いた大きさの読み @test(sake_windowscodecs_core::incoming::gif::tests::the_order_matches_windows)
    pub(super) fn gather(&mut self, want: Want, at: u64, end: u64) -> Step {
        let Some(rest) = self.bytes(at, end.saturating_sub(at)) else { return Step::Unmeasured };
        let rest = rest.to_vec();
        let Ok(kept) = u32::try_from(rest.len()) else { return Step::Unmeasured };
        self.window = rest;
        self.from = at;
        if self.position != end {
            return Step::Unmeasured;
        }
        self.ask(Stage::Gather(want), Ask::Read { len: WINDOW.saturating_sub(kept) })
    }

    /// 窓にある要るものを見て、次にする。
    ///
    /// # 契約
    /// - 後: 次の要るものか、塊を見る呼び出し @test(sake_windowscodecs_core::incoming::gif::tests::the_order_matches_windows)
    pub(super) fn found(&mut self, want: Want, at: u64) -> Step {
        let Some(byte) = self.byte(at) else { return Step::Unmeasured };
        match want {
            Want::Introducer => match byte {
                0x3b if self.loading.is_some() => self.finish(true),
                0x3b if self.skipping => Step::Ended,
                0x21 => self.look(Want::Label),
                0x2c => self.ask(Stage::Here(Inside::Image), Ask::Here),
                _ => Step::Unmeasured,
            },
            Want::Label => match byte {
                label if self.labelled(label) => self.finish(true),
                0xf9 => self.ask(Stage::Here(Inside::Control), Ask::Here),
                label => self.look(Want::Length { at: self.block.saturating_add(2), label }),
            },
            Want::Length { at, label } => self.lengthened(at, label, byte),
            Want::Name { at } => {
                let next = at.saturating_add(12);
                self.look(Want::Length { at: next, label: 0xff })
            }
            Want::Terminator => {
                if byte != 0 {
                    return Step::Unmeasured;
                }
                self.enter(at.saturating_add(1))
            }
            Want::Descriptor => {
                let Some(descriptor) = self.bytes(at, DESCRIPTOR).and_then(<[u8]>::first_chunk).copied() else {
                    return Step::Unmeasured;
                };
                self.descriptor = descriptor;
                self.described()
            }
            Want::CodeSize => self.opened(),
        }
    }

    /// 小塊の長さを読んだ後。
    ///
    /// # 契約
    /// - 拒む: アプリの一つ目の小塊が 11 バイトでなく窓の切れ目にかかる形は `Unmeasured` @test(sake_windowscodecs_core::incoming::gif::tests::unmeasured_shapes_stop)
    /// - 後: 次の小塊か、塊を見る呼び出し @test(sake_windowscodecs_core::incoming::gif::tests::the_order_matches_windows)
    pub(super) fn lengthened(&mut self, at: u64, label: u8, len: u8) -> Step {
        let next = at.saturating_add(1).saturating_add(u64::from(len));
        if let Some(step) = self.measured(at, label, len) {
            return step;
        }
        if len == 0 {
            return match label {
                // コメントとアプリの拡張と文字の拡張は塊を見る。ほかの種類は飛ばすだけ。
                0xfe | 0xff => self.ask(Stage::Here(Inside::Skip { next }), Ask::Here),
                0x01 => self.ask(Stage::Here(Inside::Text { next }), Ask::Here),
                _ => self.enter(next),
            };
        }
        if label == 0xff && at == self.block.saturating_add(2) {
            if len == APPLICATION {
                return self.look(Want::Name { at });
            }
            if self.bytes(at, next.saturating_sub(at)).is_none() {
                return Step::Unmeasured;
            }
        }
        self.look(Want::Length { at: next, label })
    }

    /// 塊を見て元の位置へ戻った後。
    ///
    /// # 契約
    /// - 後: 次の塊、図形の制御の残り、絵の記述子のどれか @test(sake_windowscodecs_core::incoming::gif::tests::the_order_matches_windows)
    pub(super) fn visited(&mut self, inside: Inside) -> Step {
        match inside {
            Inside::Skip { next } | Inside::Text { next } => self.enter(next),
            Inside::Control => self.ask(Stage::ControlPlace, Ask::Here),
            Inside::Image => self.look(Want::Descriptor),
        }
    }

    /// 図形の制御の中身を読んだ後、元の位置へ戻す。
    ///
    /// # 契約
    /// - 後: 戻しの呼び出し @test(sake_windowscodecs_core::incoming::gif::tests::the_order_matches_windows)
    pub(super) const fn restore_control(&mut self) -> Step {
        self.ask(Stage::ControlBack, Ask::Back { at: self.saved })
    }

    /// 図形の制御の中身の後、終わりの 0 を見る。
    ///
    /// # 契約
    /// - 後: 終わりの 0 を見るか、読み足す @test(sake_windowscodecs_core::incoming::gif::tests::the_order_matches_windows)
    pub(super) fn skipped_control(&mut self) -> Step {
        self.look(Want::Terminator)
    }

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
        let found = Found {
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
