//! 答えを書く場所と、答えと重なる入力の見分け。

use sake_mem::guest::{Extent, overlaps};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::Halt;

use super::{read_words, refused};
use crate::cases::D3dx9Case;

/// `N` 語の答えを書く場所。入力はここを通して読むので、答えと重なる入力を見落とさない。
#[derive(Clone, Copy)]
pub struct Target<const N: usize> {
    /// 答えの番地。
    at: Va,
}

impl<const N: usize> Target<N> {
    /// 答えの場所 `at`。
    pub(super) const fn new(at: Va) -> Self {
        Target { at }
    }

    /// 答えの番地。
    #[must_use]
    pub const fn at(self) -> Va {
        self.at
    }

    /// 番地 `other` からの `W` 語が、答えの場所と重なるか。
    ///
    /// # 契約
    /// - 後: 重なる番地が在れば真 @test(crate::calls::tests::inputs_that_overlap_the_answer_stop)
    pub(super) fn covers<const W: usize>(self, other: Va) -> bool {
        overlaps(Extent { at: self.at.get(), len: size_of::<[u32; N]>() }, Extent { at: other.get(), len: size_of::<[u32; W]>() })
    }

    /// 番地 `from` から入力を読む。答えと始まりが同じ入力は、実機でも読み終えてから書いたのと同じ答えになる。
    ///
    /// # 契約
    /// - 拒む: 始まりが違うまま答えと重なる使い方 ([`D3dx9Case::OverlappedOut`]) なら止まる。触れられなければ access violation
    /// - 後: 番地に在る語 @test(crate::calls::tests::inputs_that_overlap_the_answer_stop)
    pub(super) fn read<const W: usize>(self, guest: &mut Guest<'_>, from: Va) -> Result<[u32; W], Halt> {
        if from == self.at { read_words(guest, from) } else { self.read_alone(guest, from) }
    }

    /// 番地 `from` から、実機が答えを書く途中で読み直す入力を読む。
    ///
    /// # 契約
    /// - 拒む: 答えと重なる使い方 ([`D3dx9Case::OverlappedOut`]) なら止まる。触れられなければ access violation
    /// - 後: 番地に在る語 @test(crate::calls::tests::inputs_that_overlap_the_answer_stop)
    pub(super) fn read_alone<const W: usize>(self, guest: &mut Guest<'_>, from: Va) -> Result<[u32; W], Halt> {
        let words = read_words(guest, from)?;
        if self.covers::<W>(from) {
            return Err(refused(D3dx9Case::OverlappedOut));
        }
        Ok(words)
    }

    /// `from` が NULL でなければ [`Target::read_alone`]、NULL なら `None`。
    ///
    /// # 契約
    /// - 拒む: [`Target::read_alone`] の拒むもの
    /// - 後: 番地に在る語か、NULL なら `None` @test(sake::guests dxmath::the_default_host_matches_windows)
    pub(super) fn read_alone_or_none<const W: usize>(self, guest: &mut Guest<'_>, from: Va) -> Result<Option<[u32; W]>, Halt> {
        if from.get() == 0 { Ok(None) } else { self.read_alone(guest, from).map(Some) }
    }

    /// `from` が NULL でなければ [`Target::read`]、NULL なら `None`。
    ///
    /// # 契約
    /// - 拒む: [`Target::read`] の拒むもの
    /// - 後: 番地に在る語か、NULL なら `None` @test(sake::guests dxnear::the_default_host_matches_windows)
    pub(super) fn read_or_none<const W: usize>(self, guest: &mut Guest<'_>, from: Va) -> Result<Option<[u32; W]>, Halt> {
        if from.get() == 0 { Ok(None) } else { self.read(guest, from).map(Some) }
    }
}
