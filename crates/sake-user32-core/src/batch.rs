//! BeginDeferWindowPos の束: ハンドルごとに覚えた置き場所。`E` は覚える一つの置き場所。

use std::collections::BTreeMap;

use sake_save::Save;

#[cfg(test)]
mod tests;

/// 束のハンドルの始め。ハンドルは束の関数だけが読むので、番号はここから順に渡す。
pub const FIRST_HANDLE: u32 = 0x00df_0001;

/// まだ終えていない束。
#[derive(Debug, Save)]
pub struct Batches<E> {
    /// ハンドルから覚えた置き場所 (覚えた順) へ。
    #[save(1)]
    open: BTreeMap<u32, Vec<E>>,
    /// これまでに渡したハンドルの数。
    #[save(2)]
    made: u32,
}

impl<E> Default for Batches<E> {
    fn default() -> Self {
        Batches { open: BTreeMap::new(), made: 0 }
    }
}

impl<E> Batches<E> {
    /// 空の束を作る。番号が尽きたら `None`。
    ///
    /// # 契約
    /// - 拒む: ハンドルの番号が 32 ビットを超えれば `None`
    /// - 後: 前に渡していないハンドルの空の束 @test(batches_answer_like_a_model)
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 束はいくつでも (足すだけ)
    pub fn begin(&mut self) -> Option<u32> {
        let handle = FIRST_HANDLE.checked_add(self.made)?;
        self.made = self.made.checked_add(1)?;
        self.open.insert(handle, Vec::new());
        Some(handle)
    }

    /// 束 `handle` が開いているか。
    ///
    /// # 契約
    /// - 後: 作って終えていない束なら真 @test(batches_answer_like_a_model)
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
    #[must_use]
    pub fn is_open(&self, handle: u32) -> bool {
        self.open.contains_key(&handle)
    }

    /// 束 `handle` に `entry` を覚える。束が無ければ偽。
    ///
    /// # 契約
    /// - 拒む: 無い束は偽
    /// - 後: 覚えた順の終わりに足す @test(batches_answer_like_a_model)
    /// - 変える: self.open
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
    pub fn add(&mut self, handle: u32, entry: E) -> bool {
        let Some(entries) = self.open.get_mut(&handle) else { return false };
        entries.push(entry);
        true
    }

    /// 束 `handle` を終えて、覚えた置き場所を取り出す。
    ///
    /// # 契約
    /// - 拒む: 無い束は `None`
    /// - 後: 束は消える @test(batches_answer_like_a_model)
    /// - 変える: self.open
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
    pub fn end(&mut self, handle: u32) -> Option<Vec<E>> {
        self.open.remove(&handle)
    }
}

/// 覚えた窓の親が、全て同じか。`parents` は今もある窓の親 (最上位は `None`)。
///
/// # 契約
/// - 後: 親が二つ以上に分かれれば偽、空か一つの親だけなら真 @test(siblings_share_one_parent)
///
/// 篩型で絞らない: 並びはどの長さでも (比べるだけ)
pub fn one_parent<P: PartialEq>(mut parents: impl Iterator<Item = P>) -> bool {
    let Some(first) = parents.next() else { return true };
    parents.all(|parent| parent == first)
}
