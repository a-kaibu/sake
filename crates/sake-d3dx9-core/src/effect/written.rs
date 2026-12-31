//! 引数の今の値の語と、書いた語の覚え。書き換える方法は [`Values::write`] だけなので、CommitChanges が送り直す状態を
//! 書き忘れから守る (guest/d3dxfxapply.golden)。

use core::ops::Range;

use sake_ordered::BTreeSet;
use sake_save::Save;

/// 値の語。
#[derive(Debug, Default, Save)]
pub struct Values {
    words: Vec<u32>,
    /// 送り直していない、書いた語の場所。
    written: BTreeSet<usize>,
}

impl Values {
    /// 初めの値。
    ///
    /// @test(effect::written::tests::writes_are_remembered_until_settled)
    #[must_use]
    pub const fn new(words: Vec<u32>) -> Self {
        Self { words, written: BTreeSet::new() }
    }

    /// 全ての語。
    ///
    /// @test(effect::written::tests::writes_are_remembered_until_settled)
    #[must_use]
    pub fn all(&self) -> &[u32] {
        &self.words
    }

    /// `at` の語。
    ///
    /// @test(effect::written::tests::writes_are_remembered_until_settled)
    #[must_use]
    pub fn get(&self, at: Range<usize>) -> Option<&[u32]> {
        self.words.get(at)
    }

    /// `at` の語を書く。値が変わらなくても、書いた語として覚える。
    ///
    /// @test(effect::written::tests::writes_are_remembered_until_settled)
    pub fn write(&mut self, at: Range<usize>) -> Option<&mut [u32]> {
        let slice = self.words.get_mut(at.clone())?;
        for index in at {
            self.written.insert(index);
        }
        Some(slice)
    }

    /// `at` のどれかを書いてから送り直していないか。
    ///
    /// @test(effect::written::tests::writes_are_remembered_until_settled)
    #[must_use]
    pub fn changed(&self, at: Range<usize>) -> bool {
        self.written.range(at).next().is_some()
    }

    /// 全て送り直した。
    ///
    /// @test(effect::written::tests::writes_are_remembered_until_settled)
    pub fn settle(&mut self) {
        self.written = BTreeSet::new();
    }
}

#[cfg(test)]
mod tests {
    use super::Values;

    #[test]
    fn writes_are_remembered_until_settled() {
        let mut values = Values::new(vec![1, 2, 3]);
        assert!(!values.changed(0..3));
        assert_eq!(values.write(1..2).map(|slot| slot.to_vec()), Some(vec![2]));
        assert_eq!(values.write(2..4), None);
        assert!(values.changed(0..3) && !values.changed(2..3));
        assert_eq!((values.all(), values.get(0..1)), (&[1, 2, 3][..], Some(&[1][..])));
        values.settle();
        assert!(!values.changed(0..3));
    }
}
