//! WICDecodeMetadataCacheOnLoad でゲームの流れの PNG のデコーダーを作るときの、塊をたどった後のメタデータの読み方。
//!
//! Windows は塊ごとに、今の位置を聞き、読む所へ移り、読んで、元の位置へ戻る。読み方と失敗の扱いは塊の種類で決まる
//! (docs/measured/windowscodecs.md の「ゲストの作った流れの PNG」)。

use sake_save::Save;

use super::{Answer, Ask};

mod block;

use block::{Checked, Piece};
pub use block::Block;
#[cfg(test)]
mod tests;

/// テキストに区切りが無いときの答え。
const E_INVALIDARG: u32 = 0x8007_0057;

/// 初めの読みの大きさの上限。
const FIRST: u32 = 33;

/// 直前の呼び出し。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
enum Stage {
    /// 今の位置を聞いた。
    #[save(1)]
    Asked,
    /// 読む所へ移った。
    #[save(2)]
    Moved,
    /// 読んだ。
    #[save(3)]
    Read {
        /// 読みの失敗。
        #[save(1)]
        failed: Option<u32>,
        /// 中身の調べ。
        #[save(2)]
        checked: Checked,
    },
    /// 元の位置へ戻した。
    #[save(4)]
    Returned {
        /// 読みの失敗。
        #[save(1)]
        failed: Option<u32>,
        /// 中身の調べ。
        #[save(2)]
        checked: Checked,
    },
}

/// 次にすること。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Taken {
    /// 流れを呼ぶ。
    Ask(Ask),
    /// 読み終えた。
    Done,
    /// この HRESULT で作成を失敗させる。
    Failed(u32),
    /// Windows の答えを測っていない。
    Unmeasured,
}

/// メタデータを読む途中。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Reading {
    /// 読む塊。
    #[save(1)]
    blocks: Vec<Block>,
    /// 絵の色の種類。
    #[save(2)]
    colour: u8,
    /// 今の塊の番目。
    #[save(3)]
    block: u32,
    /// 今の塊の中の読みの番目。
    #[save(4)]
    index: u32,
    /// 直前の呼び出し。
    #[save(5)]
    stage: Stage,
    /// 読む前の位置。
    #[save(6)]
    here: u64,
}

impl Reading {
    /// 色の種類が `colour` の絵の、塊 `blocks` のメタデータを読み始める。
    ///
    /// # 契約
    /// - 後: 塊があれば位置の問い合わせ、無ければ `Done` @test(sake_windowscodecs_core::incoming::metadata::tests::each_kind_is_read_in_its_own_way)
    #[must_use]
    pub fn new(blocks: Vec<Block>, colour: u8) -> (Self, Taken) {
        let mut reading = Self { blocks, colour, block: 0, index: 0, stage: Stage::Asked, here: 0 };
        let taken = reading.piece_or_next();
        (reading, taken)
    }

    /// 直前の呼び出しの答えを受けて、次にすることを返す。
    ///
    /// # 契約
    /// - 拒む: 頼んだより短い読みは `Unmeasured` @test(sake_windowscodecs_core::incoming::metadata::tests::failures_follow_the_kind)
    /// - 後: 次の呼び出しか、終わりか、失敗 @test(sake_windowscodecs_core::incoming::metadata::tests::each_kind_is_read_in_its_own_way) @test(sake_windowscodecs_core::incoming::metadata::tests::failures_follow_the_kind)
    pub fn step(&mut self, answer: &Answer) -> Taken {
        let failed = (answer.result & 0x8000_0000 != 0).then_some(answer.result);
        let Some(&block) = usize::try_from(self.block).ok().and_then(|at| self.blocks.get(at)) else { return Taken::Done };
        let Piece::Take(offset, len) = block.piece(self.index, self.colour) else { return Taken::Unmeasured };
        let target = block.at.saturating_add(u64::from(offset));
        match self.stage {
            Stage::Asked => match failed {
                Some(result) => self.abandon(block, result),
                None if answer.value == target => {
                    self.here = answer.value;
                    self.ask(Stage::Read { failed: None, checked: Checked::Fine }, Ask::Read { len })
                }
                None => {
                    self.here = answer.value;
                    self.ask(Stage::Moved, Ask::Back { at: target })
                }
            },
            Stage::Moved => match failed {
                Some(result) => self.abandon(block, result),
                None => self.ask(Stage::Read { failed: None, checked: Checked::Fine }, Ask::Read { len }),
            },
            Stage::Read { .. } => {
                if failed.is_none() && u32::try_from(answer.bytes.len()) != Ok(len) {
                    return Taken::Unmeasured;
                }
                let checked = if failed.is_none() && offset == 8 { block.checked(&answer.bytes) } else { Checked::Fine };
                let at = self.here;
                self.ask(Stage::Returned { failed, checked }, Ask::Back { at })
            }
            Stage::Returned { failed: before, checked } => match before.or(failed) {
                Some(result) => self.abandon(block, result),
                None => match checked {
                    Checked::Fine => {
                        self.index = self.index.saturating_add(1);
                        self.piece_or_next()
                    }
                    Checked::Refused(result) => Taken::Failed(result),
                    Checked::Unmeasured => Taken::Unmeasured,
                },
            },
        }
    }

    /// 次の呼び出しを出して、`stage` で待つ。
    ///
    /// # 契約
    /// - 後: 呼び出し @test(sake_windowscodecs_core::incoming::metadata::tests::each_kind_is_read_in_its_own_way)
    const fn ask(&mut self, stage: Stage, ask: Ask) -> Taken {
        self.stage = stage;
        Taken::Ask(ask)
    }

    /// 呼び出しが `result` で失敗した。
    ///
    /// # 契約
    /// - 後: 初めの読みか [`Block::strict`] の塊なら `Failed`、ほかは次の塊へ @test(sake_windowscodecs_core::incoming::metadata::tests::failures_follow_the_kind)
    fn abandon(&mut self, block: Block, result: u32) -> Taken {
        if self.index == 0 || block.strict() {
            return Taken::Failed(result);
        }
        self.block = self.block.saturating_add(1);
        self.index = 0;
        self.piece_or_next()
    }

    /// 次の読みの前に位置を聞く。今の塊を読み終えていれば次の塊へ。
    ///
    /// # 契約
    /// - 拒む: 読み方を測っていない塊は `Unmeasured` @test(sake_windowscodecs_core::incoming::metadata::tests::broken_text_stops)
    /// - 後: 位置の問い合わせか `Done` @test(sake_windowscodecs_core::incoming::metadata::tests::each_kind_is_read_in_its_own_way)
    fn piece_or_next(&mut self) -> Taken {
        while let Some(&block) = usize::try_from(self.block).ok().and_then(|at| self.blocks.get(at)) {
            match block.piece(self.index, self.colour) {
                Piece::Unmeasured => return Taken::Unmeasured,
                Piece::Take(..) => return self.ask(Stage::Asked, Ask::Here),
                Piece::End => {
                    self.block = self.block.saturating_add(1);
                    self.index = 0;
                }
            }
        }
        Taken::Done
    }
}
