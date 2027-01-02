//! 選択の描き方 (glRenderMode の GL_SELECT): 名前の積み場と当たりの記録 (guest/glselect.golden、Windows 実機)。

use sake_save::Save;

use crate::error::GlError;

pub mod calls;
pub(crate) mod shapes;
mod state;

pub use state::{Buffer, Returned, Selection, Switched};

/// glFeedbackBuffer の引数。
#[derive(Clone, Copy, Debug)]
pub struct Offered {
    /// 語の数の限り。
    pub size: i32,
    /// 頂点の記録の形の語。
    pub kind: u32,
    /// ゲストの番地。
    pub at: u32,
}

/// 名前の積み場の深さ (GL_MAX_NAME_STACK_DEPTH)。
pub const MOST_NAMES: usize = 128;

/// 奥行き 1 の記録の値。
const FARTHEST: f32 = 4_294_964_992.0;

/// 窓の奥行き `depth` の記録の値。
///
/// # 契約
/// - 後: 単精度の積を 0 へ寄せた整数の、下の 32 ビット (切った頂点の、丸めで 0 より手前になった奥行きは大きい値になる) @test(depths_are_single_products) @test(recorded_wraps_below_zero)
#[must_use]
pub fn recorded(depth: f32) -> u32 {
    let value = f64::from(depth * FARTHEST);
    let [a, b, c, d, ..] = crate::number::wide(value.abs()).to_le_bytes();
    let size = u32::from_le_bytes([a, b, c, d]);
    if value < 0.0 { size.wrapping_neg() } else { size }
}

/// 名前の積み場を変える呼び出し。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum NameOp {
    /// glInitNames。
    Init,
    /// glLoadName。
    Load(u32),
    /// glPushName。
    Push(u32),
    /// glPopName。
    Pop,
}

/// 選択を終えて分かること。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Taken {
    /// バッファに書く語。
    pub words: Vec<u32>,
    /// glRenderMode の返す数。バッファに入り切らなければ -1。
    pub hits: i32,
}

/// 選択の間の状態。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Picking {
    /// 名前の積み場。
    names: Vec<u32>,
    /// まだ記録していない当たりの、奥行きの最も小さい値と大きい値。
    hit: Option<(u32, u32)>,
    /// 記録した語。
    words: Vec<u32>,
    /// 記録の数。
    records: u32,
    /// 語の数の限り。
    size: usize,
    /// 限りを超えたか。
    over: bool,
}

impl Picking {
    /// 語の数の限りが `size` のバッファへの選択を始める。
    ///
    /// # 契約
    /// - 後: 名前も記録も無い @test(records_are_cut_at_the_size)
    #[must_use]
    pub fn new(size: usize) -> Picking {
        Picking { size, ..Picking::default() }
    }

    /// 名前の数。
    ///
    /// # 契約
    /// - 後: 積んだ名前の数 @test(names_guard_their_ends)
    #[must_use]
    pub const fn depth(&self) -> usize {
        self.names.len()
    }

    /// 奥行きの値 `depth` の所が当たった。
    ///
    /// # 契約
    /// - 後: 当たりの範囲が `depth` を含む @test(records_are_cut_at_the_size)
    pub fn touch(&mut self, depth: u32) {
        if let Some((least, most)) = &mut self.hit {
            *least = (*least).min(depth);
            *most = (*most).max(depth);
        } else {
            self.hit = Some((depth, depth));
        }
    }

    /// 当たりがあれば、今の名前の記録を足す。
    fn record(&mut self) {
        let Some((least, most)) = self.hit.take() else { return };
        // 名前は MOST_NAMES 個までなので、変換はいつも通る。
        let count = u32::try_from(self.names.len()).ok();
        for word in count.into_iter().chain([least, most]).chain(self.names.iter().copied()) {
            if self.words.len() < self.size {
                self.words.push(word);
            } else {
                self.over = true;
            }
        }
        self.records = self.records.saturating_add(1);
    }

    /// 名前の積み場を変える。変える前の当たりは記録する。
    ///
    /// # Errors
    ///
    /// 空の積み場の読み替えと取り出し、一杯の積み場への積み込み。
    ///
    /// # 契約
    /// - 拒む: 空の積み場の [`NameOp::Load`] は [`GlError::InvalidOperation`]、[`NameOp::Pop`] は [`GlError::StackUnderflow`]、[`MOST_NAMES`] 個の積み場の [`NameOp::Push`] は [`GlError::StackOverflow`] @test(names_guard_their_ends)
    /// - 失敗: 何も変えない @test(names_guard_their_ends)
    pub fn name(&mut self, op: NameOp) -> Result<(), GlError> {
        match op {
            NameOp::Load(_) if self.names.is_empty() => return Err(GlError::InvalidOperation),
            NameOp::Pop if self.names.is_empty() => return Err(GlError::StackUnderflow),
            NameOp::Push(_) if self.names.len() >= MOST_NAMES => return Err(GlError::StackOverflow),
            NameOp::Init | NameOp::Load(_) | NameOp::Push(_) | NameOp::Pop => {}
        }
        self.record();
        match op {
            NameOp::Init => self.names.clear(),
            NameOp::Load(name) => self.names.iter_mut().next_back().into_iter().for_each(|top| *top = name),
            NameOp::Push(name) => self.names.push(name),
            NameOp::Pop => drop(self.names.pop()),
        }
        Ok(())
    }

    /// 選択を終える。
    ///
    /// # 契約
    /// - 後: 限りまでの語と、記録の数。語が限りを超えたら -1 @test(records_are_cut_at_the_size)
    #[must_use]
    pub fn finish(mut self) -> Taken {
        self.record();
        let hits = match i32::try_from(self.records) {
            Ok(records) if !self.over => records,
            Ok(_) | Err(_) => -1,
        };
        Taken { words: self.words, hits }
    }
}

#[cfg(test)]
mod tests;
