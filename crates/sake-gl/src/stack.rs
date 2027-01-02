//! 行列の積み場と、今の行列の逆行列の覚え方 (Windows 実機の guest/glcalc.golden の stale.*)。
//!
//! 逆行列は要るときに作り、積み場の行列ごとに覚える。逆の無い行列では、その場所で前に作った逆行列がそのまま使われる。

use sake_num::{Absent, OrAbsent};
use sake_save::Save;
use crate::error::GlError;
use crate::matrix::{Made, Matrix, Shape};

/// 積み場の一つの行列と、その場所で最後に作った逆行列。
#[derive(Clone, Copy, Debug, PartialEq, Save)]
struct Held {
    /// 行列。
    matrix: Matrix,
    /// 最後に作った逆行列の転置。
    inverse: Matrix,
    /// `inverse` を作った後に行列が変わったか。
    changed: bool,
    /// 互換パックが覚える、形と操作の種類。
    history: History,
}

/// 互換パックが行列ごとに覚える、`gl_NormalMatrix` の作り方を決めるもの。
#[derive(Clone, Copy, Debug, Default, PartialEq, Save)]
struct History {
    /// 掛けた操作の種類。
    made: Made,
    /// 最後に数えた形。
    shape: Shape,
    /// 最後に形を数えた後に行列が変わったか。
    stale: bool,
    /// 次に形を数えるときに、行列の中身から数えるか。
    unknown: bool,
}

impl Held {
    /// 単位行列とその逆。
    const IDENTITY: Held = Held { matrix: Matrix::IDENTITY, inverse: Matrix::IDENTITY, changed: false, history: History { made: Made::NONE, shape: Shape::Identity, stale: false, unknown: false } };
}

/// 深さ `DEPTH` までの行列の積み場。今の行列がいつも一つある。
#[derive(Clone, Debug, PartialEq, Save)]
pub struct Stack<const DEPTH: usize> {
    /// 今の行列の下に積んだもの。
    below: Vec<Held>,
    /// 今の行列。
    top: Held,
}

impl<const DEPTH: usize> Default for Stack<DEPTH> {
    fn default() -> Self {
        Stack { below: Vec::new(), top: Held::IDENTITY }
    }
}

impl<const DEPTH: usize> Stack<DEPTH> {
    /// 積んだ深さ (今の行列だけなら 1)。
    ///
    /// # 契約
    /// - 後: 1 から `DEPTH` @test(stacks_hold_their_depth)
    #[must_use]
    pub const fn depth(&self) -> usize {
        self.below.len().saturating_add(1)
    }

    /// 今の行列。
    ///
    /// # 契約
    /// - 後: 最後に [`Stack::load`] した行列。始めと [`Stack::reset`] の後は単位行列 @test(stacks_hold_their_depth)
    #[must_use]
    pub const fn top(&self) -> Matrix {
        self.top.matrix
    }

    /// 今の行列を `matrix` にする。
    ///
    /// # 契約
    /// - 後: 今の行列だけが変わる。覚えた逆行列は、次に要るときに作り直す @test(singular_matrices_keep_the_last_inverse)
    pub const fn load(&mut self, matrix: Matrix) {
        self.top.matrix = matrix;
        self.top.changed = true;
    }

    /// 今の行列を単位行列にする (glLoadIdentity)。
    ///
    /// # 契約
    /// - 後: 今の行列も覚えた逆行列も単位行列 @test(singular_matrices_keep_the_last_inverse)
    pub const fn reset(&mut self) {
        let made = self.top.history.made;
        self.top = Held::IDENTITY;
        self.top.history.made = made;
    }

    /// 種類 `made` の呼び出しを今の行列に掛けたことを覚える。
    ///
    /// # 契約
    /// - 後: 覚えた種類に `made` を足す @test(made_kinds_outlive_the_identity)
    pub const fn note(&mut self, made: Made) {
        self.top.history.made = self.top.history.made.with(made);
        self.top.history.stale = true;
    }

    /// 任意の行列を読み込んだか掛けたことを覚える。
    ///
    /// # 契約
    /// - 後: 次の [`Stack::analyse`] は中身から数える @test(made_kinds_outlive_the_identity)
    pub const fn forget(&mut self) {
        self.top.history = History { made: Made::GENERAL, stale: true, unknown: true, ..self.top.history };
    }

    /// 描く前に、今の行列の形を数える。
    ///
    /// # 契約
    /// - 後: 形が最後の操作の後のもの @test(made_kinds_outlive_the_identity)
    pub fn analyse(&mut self) {
        let History { made, stale, unknown, .. } = self.top.history;
        if !stale {
            return;
        }
        let (shape, made) = if unknown { self.top.matrix.analysed() } else { (Matrix::shaped(made), made) };
        // 逆の無い行列を見たことは、次に逆を作れるまで残る。
        let made = if self.top.matrix.inverse_by_pack(shape, made).is_some() { made.without(Made::SINGULAR) } else { made.with(Made::SINGULAR) };
        self.top.history = History { made, shape, stale: false, unknown: false };
    }

    /// 最後に数えた形で作る、`gl_NormalMatrix` の行列。
    ///
    /// # 契約
    /// - 拒む: 逆の無い行列は `None` @test(made_kinds_outlive_the_identity)
    /// - 後: [`Matrix::inverse_by_pack`] @test(made_kinds_outlive_the_identity)
    #[must_use]
    pub fn normal_matrix(&self) -> Option<Matrix> {
        self.top.matrix.inverse_by_pack(self.top.history.shape, self.top.history.made)
    }

    /// 今の行列の逆行列の転置。`exact` なら互換パックの作り方。
    ///
    /// # 契約
    /// - 後: GDI Generic は [`Matrix::inverse_transposed`] で、逆の無い行列なら積み場のこの場所で最後に作った値。互換パックは
    ///   形を数え直して [`Matrix::inverse_by_pack`]、逆の無い行列なら単位行列 @test(singular_matrices_keep_the_last_inverse) @test(made_kinds_outlive_the_identity) @test(sake::guests glcalc::the_default_host_matches_windows) @test(sake::guests gl2plane::the_default_host_matches_windows)
    pub fn inverse_transposed(&mut self, exact: bool) -> Matrix {
        if exact {
            self.analyse();
            return self.normal_matrix().absent(Absent::DividedByZero, Matrix::IDENTITY);
        }
        if self.top.changed {
            self.top.inverse = self.top.matrix.inverse_transposed().absent(Absent::DividedByZero, self.top.inverse);
            self.top.changed = false;
        }
        self.top.inverse
    }

    /// 今の行列を写して積む (glPushMatrix)。
    ///
    /// # 契約
    /// - 拒む: 深さが `DEPTH` なら [`GlError::StackOverflow`] で何も変えない
    /// - 後: 深さが一つ増え、今の行列と覚えた逆行列は同じ @test(stacks_hold_their_depth)
    /// - 失敗: 何も変えない @test(stacks_hold_their_depth)
    pub fn push(&mut self) -> Result<(), GlError> {
        if self.depth() >= DEPTH {
            return Err(GlError::StackOverflow);
        }
        self.below.push(self.top);
        Ok(())
    }

    /// 今の行列を捨てて、下の行列に戻す (glPopMatrix)。
    ///
    /// # 契約
    /// - 拒む: 深さが 1 なら [`GlError::StackUnderflow`] で何も変えない
    /// - 後: 深さが一つ減り、積んだときの行列と逆行列が今のもの @test(stacks_hold_their_depth)
    /// - 失敗: 何も変えない @test(stacks_hold_their_depth)
    pub fn pop(&mut self) -> Result<(), GlError> {
        self.top = self.below.pop().ok_or(GlError::StackUnderflow)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests;
