//! PSN_SETACTIVE とウィザードの戻る・次への答えが指すページ (guest/sheetactive.golden)。

use sake_save::Save;

/// 隣のページを指す答え (-1)。
const NEIGHBOUR: u32 = u32::MAX;

/// 進む向き。ウィザードの戻るだけが後ろ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Way {
    /// 戻る。
    Back,
    /// 次へ。
    Forward,
}

/// 0 でない答えを返したページ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Skipping<'a> {
    /// 答え。
    pub answer: u32,
    /// 答えたページの番号。
    pub asked: usize,
    /// 隣が無いときに戻るページの番号 (切り替えの前のページ。開くときは 0)。
    pub fallback: usize,
    /// 送る向き。
    pub way: Way,
    /// ページごとの pszTemplate (pResource)。
    pub templates: &'a [u32],
}

impl Skipping<'_> {
    /// 次に見せるページ。`None` は答えに当たるひな形が無い。
    ///
    /// -1 は向きの隣のページで、端を越えれば切り替えの前のページ。他の答えは pszTemplate がその値のページ。
    ///
    /// # 契約
    /// - 後: ページの番号か `None` @test(sake-comctl32-core::sheet tests::skipping_picks_the_named_or_neighbouring_page)
    #[must_use]
    pub fn target(self) -> Option<usize> {
        if self.answer == NEIGHBOUR {
            let beside = match self.way {
                Way::Back => self.asked.checked_sub(1),
                Way::Forward => self.asked.checked_add(1),
            };
            match beside.filter(|&index| index < self.templates.len()) {
                Some(index) => Some(index),
                None => Some(self.fallback),
            }
        } else {
            self.templates.iter().position(|&template| template == self.answer)
        }
    }
}
