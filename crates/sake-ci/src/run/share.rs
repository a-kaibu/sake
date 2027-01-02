//! 試験と証明を、いくつかの runner に分ける組。

/// 組: 全体を `count` 個に分けたうちの `at` 番目 (1 から)。
#[derive(Clone, Copy)]
pub struct Share {
    pub(super) at: usize,
    pub(super) count: usize,
}

impl Share {
    /// `番目/数`。
    pub fn read(text: &str) -> Result<Self, String> {
        let parts = text.split_once('/').and_then(|(at, count)| Some(Self { at: at.parse().ok()?, count: count.parse().ok()? }));
        parts.filter(|share| (1..=share.count).contains(&share.at)).ok_or_else(|| format!("組は `番目/数`: {text}"))
    }

    /// 並び `all` のうち、この組のもの。重いものは同じ部品に固まっているので、順に一つずつ配る。
    pub(super) fn of<T>(self, all: impl IntoIterator<Item = T>) -> Vec<T> {
        all.into_iter().skip(self.at.saturating_sub(1)).step_by(self.count).collect()
    }
}
