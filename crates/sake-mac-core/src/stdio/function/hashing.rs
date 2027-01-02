//! `hash_create`・`hash_search` のホストの呼び出し。

/// libSystem の文字列の表の呼び出し。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hashing {
    /// `hash_create`
    Create,
    /// `hash_search` の探しと追加。置き換えの関数を呼ぶなら、その番地を返す。
    Find,
    /// `hash_search` の、置き換えの関数の後の書き込み。
    Store,
}
