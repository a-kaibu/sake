//! 名乗りの後の、読み手を調べる戻しと GIF の塊のたどり。

use super::*;

impl Opening {
    /// 名乗りを読んだ後。PNG でもほかの形式でもない中身は、読み手を調べた後で読み手が見つからない。
    ///
    /// # 契約
    /// - 拒む: 頼んだ大きさより 2 バイト以上短い読みと、ほかの形式の名乗りは `Unmeasured` @test(sake_windowscodecs_core::incoming::tests::the_sniff_is_told_apart)
    /// - 後: 読み手を調べる最初の戻し @test(sake_windowscodecs_core::incoming::tests::the_sniff_is_told_apart)
    pub(super) fn sniffed(&mut self, bytes: &[u8]) -> Next {
        let short = match u64::try_from(bytes.len()) {
            Ok(read) => read.saturating_add(1) < u64::from(self.sniff),
            Err(core::num::TryFromIntError { .. }) => false,
        };
        self.animated = GIF.iter().any(|magic| bytes.starts_with(magic));
        if short || (!self.animated && OTHERS.iter().any(|magic| bytes.starts_with(magic))) {
            return Next::Unmeasured;
        }
        self.bitmapped = bytes.starts_with(b"BM");
        self.photographic = bytes.starts_with(JPEG);
        self.unmatched = !(self.bitmapped || self.photographic || self.animated || bytes.starts_with(&SIGNATURE));
        self.ask(Stage::Probe(0), Ask::Back { at: self.base })
    }

    /// 読み手を調べる `number` 番目の戻しの後。
    ///
    /// # 契約
    /// - 後: 次の戻しか、位置の問い合わせ。最後の戻しの失敗はそのまま断る @test(sake_windowscodecs_core::incoming::tests::failures_and_short_reads_follow_windows)
    pub(super) const fn probed(&mut self, number: u32, failed: bool, result: u32) -> Next {
        let next = number.saturating_add(1);
        if failed && next >= PROBES {
            return self.refuse(result);
        }
        let own = if self.bitmapped {
            BMP_PROBE
        } else if self.photographic {
            JPEG_PROBE
        } else if self.animated {
            GIF_PROBE
        } else {
            PNG_PROBE
        };
        self.unmatched |= failed && number == own;
        if next < PROBES { self.ask(Stage::Probe(next), Ask::Back { at: self.base }) } else { self.ask(Stage::Probed, Ask::Here) }
    }

    /// GIF の塊をたどる呼び出しの答えの後。
    ///
    /// # 契約
    /// - 後: 次の呼び出し、最初の絵、流れを返してからの断りのどれか @test(sake_windowscodecs_core::incoming::tests::an_animation_is_walked_to_its_first_picture)
    pub(super) fn animation(&mut self, answer: &Answer) -> Next {
        let Some(walk) = self.walk.as_mut() else { return Next::Unmeasured };
        match walk.step(answer) {
            gif::Step::Ask(ask) => self.ask(Stage::Gif, ask),
            gif::Step::Found(found) => Next::Gif { base: self.base, found },
            gif::Step::Loaded(loaded) => Next::Animated { base: self.base, loaded },
            gif::Step::Failed(result) => self.leave(result),
            gif::Step::Ended | gif::Step::Cut | gif::Step::Unmeasured => Next::Unmeasured,
        }
    }
}
