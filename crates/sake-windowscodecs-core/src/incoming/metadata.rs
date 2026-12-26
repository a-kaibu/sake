//! WICDecodeMetadataCacheOnLoad でゲームの流れの PNG のデコーダーを作るときの、塊をたどった後のメタデータの読み方。
//!
//! Windows は塊ごとに、今の位置を聞き、読む所へ移り、読んで、元の位置へ戻る。読み方と失敗の扱いは塊の種類で決まる
//! (docs/measured/windowscodecs.md の「ゲストの作った流れの PNG」)。

use sake_save::Save;

use super::{Answer, Ask};

#[cfg(test)]
mod tests;

/// テキストに区切りが無いときの答え。
const E_INVALIDARG: u32 = 0x8007_0057;

/// 初めの読みの大きさの上限。
const FIRST: u32 = 33;

/// たどって見つけた、メタデータを読む塊。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Block {
    /// 名前。
    #[save(1)]
    pub name: [u8; 4],
    /// 塊の位置。
    #[save(2)]
    pub at: u64,
    /// 中身の長さ。
    #[save(3)]
    pub len: u32,
}

impl Block {
    /// この塊の `index` 番目の読み。
    ///
    /// # 契約
    /// - 後: 塊の種類ごとの読みの並び @test(sake_windowscodecs_core::incoming::metadata::tests::each_kind_is_read_in_its_own_way)
    ///
    /// 篩型で絞らない: 塊と色の種類はどの値でも
    fn piece(self, index: u32, colour: u8) -> Piece {
        if index == 0 {
            return Piece::Take(0, self.len.saturating_add(8).min(FIRST));
        }
        let data: &[u32] = match &self.name {
            b"tEXt" | b"iTXt" | b"iCCP" => return split(index, &[self.len]),
            b"gAMA" => fixed(self.len == 4, &[4]),
            b"cHRM" => fixed(self.len == 32, &[4; 8]),
            b"sRGB" => fixed(self.len == 1, &[1]),
            b"tIME" => fixed(self.len == 7, &[2, 1, 1, 1, 1, 1]),
            b"bKGD" if colour == 2 => {
                let fields: &[u32] = match self.len {
                    6 => &[2, 2, 2],
                    1 => &[1],
                    2 => &[2],
                    _ => &[],
                };
                return split(index, fields);
            }
            b"bKGD" | b"hIST" => return Piece::Unmeasured,
            _ if index == 1 => return Piece::Take(0, self.len.saturating_add(8)),
            _ => return Piece::End,
        };
        if data.is_empty() {
            // 長さの違う塊は、長さを読み直すだけ。
            return if index == 1 { Piece::Take(0, 4) } else { Piece::End };
        }
        split(index, data)
    }

    /// どの呼び出しの失敗も作成を失敗させる塊か。ほかの塊は初めの読みの後の失敗を、その塊を読むのをやめて無視する。
    ///
    /// # 契約
    /// - 後: tEXt と、読み手の決まっていない塊なら真 @test(sake_windowscodecs_core::incoming::metadata::tests::failures_follow_the_kind)
    ///
    /// 篩型で絞らない: 名前はどの値でも
    const fn strict(self) -> bool {
        !matches!(&self.name, b"iTXt" | b"iCCP" | b"gAMA" | b"cHRM" | b"sRGB" | b"tIME" | b"bKGD")
    }

    /// 読んだ中身 `data` で、作成が続けられるか。
    ///
    /// # 契約
    /// - 拒む: 区切りの無い tEXt は E_INVALIDARG、区切りの欠けた iTXt と iCCP、縮めた iTXt は測っていない @test(sake_windowscodecs_core::incoming::metadata::tests::broken_text_stops)
    ///
    /// 篩型で絞らない: バイト列はどれでも (拒む)
    fn checked(self, data: &[u8]) -> Checked {
        let mut parts = data.splitn(2, |&byte| byte == 0);
        let (_, rest) = (parts.next(), parts.next());
        match (&self.name, rest) {
            (b"tEXt", None) => Checked::Refused(E_INVALIDARG),
            (b"iCCP", Some(method)) if method.starts_with(&[0]) => Checked::Fine,
            // 縮めない印の後に、言語と訳した言葉の区切りがある。
            (b"iTXt", Some(flags)) if flags.starts_with(&[0, 0]) && flags.iter().skip(2).filter(|&&byte| byte == 0).count() >= 2 => Checked::Fine,
            (b"iCCP" | b"iTXt", _) => Checked::Unmeasured,
            _ => Checked::Fine,
        }
    }
}

/// 長さと名前の後に、中身を `fields` の大きさで順に読むときの `index` 番目 (1 から) の読み。
///
/// # 契約
/// - 後: 長さ、名前、中身の順で、並びの後は `End` @test(sake_windowscodecs_core::incoming::metadata::tests::each_kind_is_read_in_its_own_way)
///
/// 篩型で絞らない: 番目と並びはどの値でも
fn split(index: u32, fields: &[u32]) -> Piece {
    match index {
        1 => Piece::Take(0, 4),
        2 => Piece::Take(4, 4),
        _ => {
            let Some(skip) = index.checked_sub(3).and_then(|skip| usize::try_from(skip).ok()) else { return Piece::End };
            let Some(&len) = fields.get(skip) else { return Piece::End };
            let before = fields.iter().take(skip).fold(8_u32, |sum, &field| sum.saturating_add(field));
            Piece::Take(before, len)
        }
    }
}

/// 決まった長さの塊なら中身の読みの並び `fields`、長さが違えば空。
///
/// # 契約
/// - 後: `fits` なら `fields`、ほかは空 @test(sake_windowscodecs_core::incoming::metadata::tests::each_kind_is_read_in_its_own_way)
///
/// 篩型で絞らない: どの並びでも
const fn fixed(fits: bool, fields: &'static [u32]) -> &'static [u32] {
    if fits { fields } else { &[] }
}

/// 塊の一つの読み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Piece {
    /// 塊の中の位置と大きさ。
    Take(u32, u32),
    /// 読み終えた。
    End,
    /// 読み方を測っていない。
    Unmeasured,
}

/// 読んだ中身の調べ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
enum Checked {
    /// 続ける。
    #[save(1)]
    Fine,
    /// この HRESULT で作成を失敗させる。
    #[save(2)]
    Refused(#[save(1)] u32),
    /// Windows の答えを測っていない。
    #[save(3)]
    Unmeasured,
}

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
    ///
    /// 篩型で絞らない: 塊と色の種類はどの値でも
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
    /// - 変える: self
    ///
    /// 篩型で絞らない: 答えはどの値でも (流れの答えはゲームが決める)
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
    /// - 変える: self
    ///
    /// 篩型で絞らない: どの呼び出しでも
    const fn ask(&mut self, stage: Stage, ask: Ask) -> Taken {
        self.stage = stage;
        Taken::Ask(ask)
    }

    /// 呼び出しが `result` で失敗した。
    ///
    /// # 契約
    /// - 後: 初めの読みか [`Block::strict`] の塊なら `Failed`、ほかは次の塊へ @test(sake_windowscodecs_core::incoming::metadata::tests::failures_follow_the_kind)
    /// - 変える: self
    ///
    /// 篩型で絞らない: HRESULT はどの値でも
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
    /// - 変える: self
    ///
    /// 篩型で絞らない: 状態はどれでも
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
