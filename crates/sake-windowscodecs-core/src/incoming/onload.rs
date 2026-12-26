//! WICDecodeMetadataCacheOnLoad でゲームの流れの PNG のデコーダーを作るときの、見出しを読んだ後の呼び順。
//!
//! Windows はシグネチャの後の塊を終わりまで順にたどる: 塊の位置へ移って見出しを 8 バイト読み、画素とパレットのほかの塊は中身と
//! 検査の数も読む。見出しの失敗はそこでたどるのをやめ、中身の失敗はその塊を飛ばす。どちらもデコーダーは作れる
//! (docs/measured/windowscodecs.md の「ゲストの作った流れの PNG」)。

use sake_save::Save;

use super::metadata::Block;
use super::{Answer, Ask, Chunk};

#[cfg(test)]
mod tests;

/// 直前の呼び出し。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
enum Stage {
    /// 見出しで読んだ色の情報の中身へ移った。
    #[save(5)]
    AtColor,
    /// 色の情報の中身を読み直した。
    #[save(6)]
    Color,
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
    /// 途中で切れた、メタデータを読む塊がある。Windows の答えは測っていない。
    Unmeasured,
}

/// たどる流れの範囲。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Within {
    /// PNG の始まる位置。
    pub base: u64,
    /// 流れの大きさ。
    pub size: u64,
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
    /// 見つけた、メタデータを読む塊。
    #[save(5, absent = Vec::new())]
    blocks: Vec<Block>,
    /// 中身を読んでいる、メタデータを読む塊。読めれば覚える。
    #[save(6, absent = None)]
    pending: Option<Block>,
}

impl Walk {
    /// `stream` の PNG の塊をたどり始める。見出しで読んだ画素より前の iCCP `color` があれば、
    /// 先にその中身を読み直す。
    ///
    /// # 契約
    /// - 後: iCCP の中身か、最初の塊 (シグネチャの後) へ移る @test(sake_windowscodecs_core::incoming::onload::tests::every_chunk_is_visited) @test(sake_windowscodecs_core::incoming::onload::tests::metadata_chunks_are_collected)
    ///
    /// 篩型で絞らない: 位置と大きさはどの値でも
    #[must_use]
    pub fn new(stream: Within, color: Option<&Chunk>) -> (Self, Ask) {
        let Within { base, size } = stream;
        let at = base.saturating_add(8);
        let mut walk = Self { stage: Stage::AtHeader, at, size, len: 0, blocks: Vec::new(), pending: None };
        let Some(color) = color else { return (walk, Ask::Go { at }) };
        let [a, b, c, d, ..] = color.header;
        walk.len = u32::from_be_bytes([a, b, c, d]);
        // Windows は色の情報を、ファイルの順で読む前にもう一度読む。
        walk.blocks.push(Block { name: *b"iCCP", at: color.at, len: walk.len });
        walk.stage = Stage::AtColor;
        (walk, Ask::Go { at: color.at.saturating_add(8) })
    }

    /// 直前の呼び出しの答えを受けて、次にすることを返す。
    ///
    /// # 契約
    /// - 後: 次の呼び出しか、終わり @test(sake_windowscodecs_core::incoming::onload::tests::every_chunk_is_visited) @test(sake_windowscodecs_core::incoming::onload::tests::failures_stop_or_skip)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 答えはどの値でも (流れの答えはゲームが決める)
    pub fn step(&mut self, answer: &Answer) -> Walked {
        let failed = answer.result & 0x8000_0000 != 0;
        match self.stage {
            Stage::AtColor if !failed => self.ask(Stage::Color, Ask::Read { len: self.len.saturating_add(4) }),
            Stage::Color if !failed => {
                let at = self.at;
                self.ask(Stage::AtHeader, Ask::Go { at })
            }
            // 色の情報の読み直しの失敗は測っていない。
            Stage::AtColor | Stage::Color => Walked::Unmeasured,
            Stage::AtHeader if !failed => self.ask(Stage::Header, Ask::Read { len: 8 }),
            Stage::Header if !failed => self.headed(&answer.bytes),
            Stage::AtHeader | Stage::Header => Walked::Done,
            Stage::AtBody if !failed => self.ask(Stage::Body, Ask::Read { len: self.len.saturating_add(4) }),
            Stage::Body if !failed => {
                self.keep();
                self.following()
            }
            Stage::AtBody | Stage::Body => self.following(),
        }
    }

    /// 見つけた、メタデータを読む塊。画素より前の iCCP は、初めにも一つ入る。
    ///
    /// # 契約
    /// - 後: ファイルの順 @test(sake_windowscodecs_core::incoming::onload::tests::metadata_chunks_are_collected)
    ///
    /// 篩型で絞らない: 状態はどれでも
    #[must_use]
    pub fn blocks(&self) -> &[Block] {
        &self.blocks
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
    /// - 後: 画素とパレットの塊は次の塊へ、ほかは中身へ移る。メタデータを読む塊は覚える @test(sake_windowscodecs_core::incoming::onload::tests::every_chunk_is_visited)
    /// - 変える: self
    ///
    /// 篩型で絞らない: バイト列はどれでも (拒む)
    fn headed(&mut self, bytes: &[u8]) -> Walked {
        let Some(&[a, b, c, d, e, f, g, h]) = bytes.first_chunk::<8>() else { return Walked::Done };
        self.len = u32::from_be_bytes([a, b, c, d]);
        // 中身が流れに収まらない塊の中身は読まない。
        let whole = self.at.saturating_add(u64::from(self.len)).saturating_add(12) <= self.size;
        let name = [e, f, g, h];
        match &name {
            b"IEND" => Walked::Done,
            b"IHDR" | b"IDAT" | b"PLTE" | b"tRNS" | b"pHYs" if !whole => Walked::Done,
            _ if !whole => Walked::Unmeasured,
            b"IDAT" | b"PLTE" => self.following(),
            b"IHDR" | b"tRNS" | b"pHYs" => self.body(),
            _ => {
                self.pending = Some(Block { name, at: self.at, len: self.len });
                self.body()
            }
        }
    }

    /// 中身を読めた塊を覚える。
    ///
    /// # 契約
    /// - 後: ファイルの順に足す @test(sake_windowscodecs_core::incoming::onload::tests::metadata_chunks_are_collected)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 状態はどれでも
    fn keep(&mut self) {
        self.blocks.extend(self.pending.take());
    }

    /// 塊の中身へ移る。
    ///
    /// # 契約
    /// - 後: 中身の位置への移動 @test(sake_windowscodecs_core::incoming::onload::tests::every_chunk_is_visited)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 状態はどれでも
    const fn body(&mut self) -> Walked {
        let at = self.at.saturating_add(8);
        self.ask(Stage::AtBody, Ask::Go { at })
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
