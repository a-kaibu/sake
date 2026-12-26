//! WICDecodeMetadataCacheOnLoad でゲームの流れの PNG のデコーダーを作るときの、見出しを読んだ後の呼び順。
//!
//! Windows はシグネチャの後の塊を終わりまで順にたどる: 塊の位置へ移って見出しを 8 バイト読み、画素とパレットのほかの塊は中身と
//! 検査の数も読む。見出しの失敗はそこでたどるのをやめ、中身の失敗はその塊を飛ばす。どちらもデコーダーは作れる
//! (docs/measured/windowscodecs.md の「ゲストの作った流れの PNG」)。

use sake_save::Save;

use super::{Answer, Ask};

#[cfg(test)]
mod tests;

/// 直前の呼び出し。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
enum Stage {
    /// 塊の位置へ移った。
    #[save(1)]
    AtHeader,
    /// 見出しを読んだ。
    #[save(2)]
    Header,
    /// 中身の位置へ移った。
    #[save(3)]
    AtBody,
    /// 中身を読んだ。
    #[save(4)]
    Body,
}

/// 次にすること。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Walked {
    /// 流れを呼ぶ。
    Ask(Ask),
    /// たどり終えた。
    Done,
    /// メタデータを読む塊がある。その読み方は測り終えていない。
    Metadata,
}

/// 塊をたどる途中。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Walk {
    /// 直前の呼び出し。
    #[save(1)]
    stage: Stage,
    /// 今の塊の位置。
    #[save(2)]
    at: u64,
    /// 流れの大きさ。
    #[save(3)]
    size: u64,
    /// 今の塊の中身の長さ。
    #[save(4)]
    len: u32,
}

impl Walk {
    /// 位置 `base` から始まる、大きさ `size` の流れの PNG の塊をたどり始める。
    ///
    /// # 契約
    /// - 後: 最初の塊 (シグネチャの後) へ移る @test(sake_windowscodecs_core::incoming::onload::tests::every_chunk_is_visited)
    ///
    /// 篩型で絞らない: 位置と大きさはどの値でも
    #[must_use]
    pub const fn new(base: u64, size: u64) -> (Self, Ask) {
        let at = base.saturating_add(8);
        (Self { stage: Stage::AtHeader, at, size, len: 0 }, Ask::Go { at })
    }

    /// 直前の呼び出しの答えを受けて、次にすることを返す。
    ///
    /// # 契約
    /// - 後: 次の呼び出しか、終わりか、メタデータの塊 @test(sake_windowscodecs_core::incoming::onload::tests::every_chunk_is_visited) @test(sake_windowscodecs_core::incoming::onload::tests::failures_stop_or_skip)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 答えはどの値でも (流れの答えはゲームが決める)
    pub fn step(&mut self, answer: &Answer) -> Walked {
        let failed = answer.result & 0x8000_0000 != 0;
        match self.stage {
            Stage::AtHeader if !failed => self.ask(Stage::Header, Ask::Read { len: 8 }),
            Stage::Header if !failed => self.headed(&answer.bytes),
            Stage::AtHeader | Stage::Header => Walked::Done,
            Stage::AtBody if !failed => self.ask(Stage::Body, Ask::Read { len: self.len.saturating_add(4) }),
            Stage::AtBody | Stage::Body => self.following(),
        }
    }

    /// 次の呼び出しを出して、`stage` で待つ。
    ///
    /// # 契約
    /// - 後: 呼び出し @test(sake_windowscodecs_core::incoming::onload::tests::every_chunk_is_visited)
    /// - 変える: self
    ///
    /// 篩型で絞らない: どの呼び出しでも
    const fn ask(&mut self, stage: Stage, ask: Ask) -> Walked {
        self.stage = stage;
        Walked::Ask(ask)
    }

    /// 塊の見出しを読んだ後。
    ///
    /// # 契約
    /// - 拒む: 短い見出し、終わりの塊、流れに収まらない塊はそこで終わり @test(sake_windowscodecs_core::incoming::onload::tests::every_chunk_is_visited)
    /// - 後: 画素とパレットの塊は次の塊へ、メタデータを持たない塊は中身へ移り、ほかは `Metadata` @test(sake_windowscodecs_core::incoming::onload::tests::every_chunk_is_visited)
    /// - 変える: self
    ///
    /// 篩型で絞らない: バイト列はどれでも (拒む)
    fn headed(&mut self, bytes: &[u8]) -> Walked {
        let Some(&[a, b, c, d, e, f, g, h]) = bytes.first_chunk::<8>() else { return Walked::Done };
        self.len = u32::from_be_bytes([a, b, c, d]);
        // 中身が流れに収まらない塊の中身は読まない。
        let whole = self.at.saturating_add(u64::from(self.len)).saturating_add(12) <= self.size;
        match &[e, f, g, h] {
            b"IEND" => Walked::Done,
            _ if !whole => Walked::Done,
            b"IDAT" | b"PLTE" => self.following(),
            b"IHDR" | b"tRNS" | b"pHYs" => self.ask(Stage::AtBody, Ask::Go { at: self.at.saturating_add(8) }),
            _ => Walked::Metadata,
        }
    }

    /// 次の塊へ移る。見出しと検査の数が流れに収まらなければ終わり。
    ///
    /// # 契約
    /// - 後: 次の塊の位置か `Done` @test(sake_windowscodecs_core::incoming::onload::tests::every_chunk_is_visited)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 長さはどの値でも
    fn following(&mut self) -> Walked {
        self.at = self.at.saturating_add(u64::from(self.len)).saturating_add(12);
        if self.at.saturating_add(12) > self.size {
            return Walked::Done;
        }
        let at = self.at;
        self.ask(Stage::AtHeader, Ask::Go { at })
    }
}
