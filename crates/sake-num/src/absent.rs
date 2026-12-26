//! 値が無いときの代わりの値と、その理由。
//!
//! 無いのが正しい所 (呼ぶ側が省いた引数) と、起きてはならない所 (表が壊れている) は、どちらも `unwrap_or(0)` と書けて
//! しまい、読んでも見分けられない。代わりの値は、無い理由の種類を添えて [`OrAbsent::absent`] で書く。種類に
//! 「起こらないはず」は無い。そういう所は代わりの値を選べず、誤りとして `?` で返す。
//!
//! `Result` には付けない。失敗を値に替える所は、どの失敗をどの値にするかを `match` に書く。

/// 値が無くてよい理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Absent {
    /// 呼ぶ側が省いた (任意の引数、NULL を渡せる引数)。
    Omitted,
    /// まだ誰も設定していない。代わりの値は最初の状態。
    Unset,
    /// 読む所が、並びの終わりより後ろ。代わりの値は、終わりの後ろにあると決めた値。
    PastEnd,
    /// 並びが空で、最大・最小・先頭・末尾が無い。
    Empty,
    /// 探したものが無い (区切り・接尾辞・表の行)。代わりの値は、無いときの答え。あるはずのものには使わない。
    NotFound,
    /// 先に試した方法が受け持たない。代わりの値は、次の方法の答え。
    Declined,
    /// 値が、表せる範囲の外 (数でない浮動小数、収まらない大きさ)。代わりの値は、そのときの答えと決めた値。
    OutOfRange,
    /// 割る数が 0。代わりの値は、そのときの答えと決めた値 (0 になりえない数は `NonZero` で割る)。
    DividedByZero,
    /// Windows がその値を返す。中身は、それを確かめた記録の名前 (guest/ の `NAME.golden`)。
    Windows(&'static str),
}

/// 無い理由を添えて、代わりの値を選ぶ。
pub trait OrAbsent<T> {
    /// 値。無ければ `value`。
    #[must_use]
    fn absent(self, reason: Absent, value: T) -> T;

    /// 値。無ければ、空の並びや 0 などの既定の値。
    #[must_use]
    fn absent_default(self, reason: Absent) -> T
    where
        T: Default;

    /// 値。無ければ `value()`。
    #[must_use]
    fn absent_with(self, reason: Absent, value: impl FnOnce() -> T) -> T;
}

impl<T> OrAbsent<T> for Option<T> {
    #[inline]
    fn absent(self, _: Absent, value: T) -> T {
        self.unwrap_or(value)
    }

    #[inline]
    fn absent_default(self, _: Absent) -> T
    where
        T: Default,
    {
        self.unwrap_or_default()
    }

    #[inline]
    fn absent_with(self, _: Absent, value: impl FnOnce() -> T) -> T {
        self.unwrap_or_else(value)
    }
}

#[cfg(test)]
mod tests {
    use super::{Absent, OrAbsent as _};

    #[test]
    fn a_value_that_is_there_is_kept() {
        let bytes = [7_u8, 8];
        assert_eq!([bytes.get(1), bytes.get(2)].map(|byte| byte.copied().absent(Absent::PastEnd, 0)), [8, 0]);
        assert_eq!(Some(1).absent_with(Absent::Unset, || 9), 1);
        assert_eq!([Some(3), None].map(|value| value.absent_default(Absent::Empty)), [3, 0]);
        assert_eq!(None.absent_with(Absent::Windows("sample"), || 5), 5);
    }
}
