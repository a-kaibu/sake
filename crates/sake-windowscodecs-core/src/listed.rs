//! 読んだ部品の表。

use sake_save::Save;

#[cfg(test)]
mod tests;

/// 読んだ部品の表。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Save)]
pub enum Listed {
    /// まだ読んでいない。
    #[default]
    Nothing,
    /// CanConvert が、知っている形式の間の変換器を探した。
    Converters,
    /// 知らない形式を探して、全てを読んだ。
    Everything,
}

impl Listed {
    /// `to` まで読む。まだ読んでいなかったら真。
    #[must_use]
    pub fn reach(&mut self, to: Self) -> bool {
        let first = *self < to;
        if first {
            *self = to;
        }
        first
    }
}
