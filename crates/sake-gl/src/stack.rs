//! 行列の積み場と、今の行列の逆行列の覚え方 (Windows 実機の guest/glcalc.golden の stale.*)。
//!
//! 逆行列は要るときに作り、積み場の行列ごとに覚える。逆の無い行列では、その場所で前に作った逆行列がそのまま使われる。

use sake_num::{Absent, OrAbsent};
use sake_save::Save;
use crate::error::GlError;
use crate::matrix::Matrix;

/// 積み場の一つの行列と、その場所で最後に作った逆行列。
#[derive(Clone, Copy, Debug, PartialEq, Save)]
struct Held {
    /// 行列。
    #[save(1)]
    matrix: Matrix,
    /// 最後に作った逆行列の転置。
    #[save(2)]
    inverse: Matrix,
    /// `inverse` を作った後に行列が変わったか。
    #[save(3)]
    changed: bool,
}

impl Held {
    /// 単位行列とその逆。
    const IDENTITY: Held = Held { matrix: Matrix::IDENTITY, inverse: Matrix::IDENTITY, changed: false };
}

/// 深さ `DEPTH` までの行列の積み場。今の行列がいつも一つある。
#[derive(Clone, Debug, PartialEq, Save)]
pub struct Stack<const DEPTH: usize> {
    /// 今の行列の下に積んだもの。
    #[save(1)]
    below: Vec<Held>,
    /// 今の行列。
    #[save(2)]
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
    ///
    /// 篩型で絞らない: 深さの上限は [`Stack::push`] が守る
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
    /// - 変える: self
    pub const fn load(&mut self, matrix: Matrix) {
        self.top.matrix = matrix;
        self.top.changed = true;
    }

    /// 今の行列を単位行列にする (glLoadIdentity)。
    ///
    /// # 契約
    /// - 後: 今の行列も覚えた逆行列も単位行列 @test(singular_matrices_keep_the_last_inverse)
    /// - 変える: self
    pub const fn reset(&mut self) {
        self.top = Held::IDENTITY;
    }

    /// 今の行列の逆行列の転置。
    ///
    /// # 契約
    /// - 後: [`Matrix::inverse_transposed`]。逆の無い行列なら、積み場のこの場所で最後に作った値 @test(singular_matrices_keep_the_last_inverse) @test(sake::guests glcalc::the_default_host_matches_windows)
    /// - 変える: self
    pub fn inverse_transposed(&mut self) -> Matrix {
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
    /// - 変える: self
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
    /// - 変える: self
    /// - 失敗: 何も変えない @test(stacks_hold_their_depth)
    pub fn pop(&mut self) -> Result<(), GlError> {
        self.top = self.below.pop().ok_or(GlError::StackUnderflow)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::Stack;
    use crate::error::GlError;
    use crate::matrix::Matrix;

    fn scale(by: f32) -> Matrix {
        Matrix::IDENTITY.scaled(by, by, by)
    }

    #[test]
    fn stacks_hold_their_depth() {
        let mut stack = Stack::<3>::default();
        assert_eq!(stack.pop(), Err(GlError::StackUnderflow));
        let moved = Matrix::translation(1.0, 2.0, 3.0);
        stack.push().unwrap();
        stack.load(moved);
        stack.push().unwrap();
        assert_eq!((stack.push(), stack.depth(), stack.top()), (Err(GlError::StackOverflow), 3, moved));
        stack.pop().unwrap();
        stack.pop().unwrap();
        assert_eq!((stack.depth(), stack.top()), (1, Matrix::IDENTITY));
    }

    /// guest/glcalc.c の stale と同じ順。
    #[test]
    fn singular_matrices_keep_the_last_inverse() {
        let mut stack = Stack::<4>::default();
        stack.load(scale(2.0));
        assert_eq!(stack.inverse_transposed(), scale(0.5));
        stack.load(scale(0.0));
        assert_eq!(stack.inverse_transposed(), scale(0.5));
        stack.reset();
        // 使わなかった行列の逆は作られない。
        stack.load(scale(4.0));
        stack.load(scale(0.0));
        assert_eq!(stack.inverse_transposed(), Matrix::IDENTITY);
        stack.load(scale(16.0));
        assert_eq!(stack.inverse_transposed(), scale(0.0625));
        stack.push().unwrap();
        stack.load(scale(0.0));
        assert_eq!(stack.inverse_transposed(), scale(0.0625));
        stack.load(scale(4.0));
        assert_eq!(stack.inverse_transposed(), scale(0.25));
        stack.pop().unwrap();
        stack.load(scale(0.0));
        assert_eq!(stack.inverse_transposed(), scale(0.0625));
    }
}
