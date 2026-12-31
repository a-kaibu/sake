//! 引数の今の値の語と、書いた語の覚え。書き換える方法は [`Values::write`] だけなので、CommitChanges が送り直す状態を
//! 書き忘れから守る (guest/d3dxfxapply.golden)。

use core::ops::Range;

use sake_save::Save;

/// 値の語。
#[derive(Debug, Default, Save)]
pub struct Values {
    words: Vec<u32>,
    /// 送り直していない、書いた語の場所 ([始まり, 終わり]、最初に書いた順)。
    written: Vec<[usize; 2]>,
}

impl Values {
    /// 初めの値。
    ///
    /// @test(effect::written::tests::writes_are_remembered_until_settled)
    #[must_use]
    pub const fn new(words: Vec<u32>) -> Self {
        Self { words, written: Vec::new() }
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
        let range = [at.start, at.end];
        if !self.written.contains(&range) {
            self.written.push(range);
        }
        Some(slice)
    }

    /// 書いた語の場所 (最初に書いた順)。
    ///
    /// @test(effect::written::tests::writes_are_remembered_until_settled)
    pub fn written(&self) -> impl Iterator<Item = Range<usize>> {
        self.written.iter().map(|&[start, end]| start..end)
    }

    /// 全て送り直した。
    ///
    /// @test(effect::written::tests::writes_are_remembered_until_settled)
    pub fn settle(&mut self) {
        self.written = Vec::new();
    }
}

#[cfg(test)]
mod tests {
    use super::Values;

    #[test]
    fn writes_are_remembered_until_settled() {
        let mut values = Values::new(vec![1, 2, 3]);
        assert_eq!(values.written().count(), 0);
        for (at, held) in [(1..2, 2), (0..1, 1), (1..2, 2)] {
            assert_eq!(values.write(at).map(|slot| slot.to_vec()), Some(vec![held]));
        }
        assert_eq!(values.write(2..4), None);
        assert_eq!(values.written().collect::<Vec<_>>(), [1..2, 0..1]);
        assert_eq!((values.all(), values.get(0..1)), (&[1, 2, 3][..], Some(&[1][..])));
        values.settle();
        assert_eq!(values.written().count(), 0);
    }
}
