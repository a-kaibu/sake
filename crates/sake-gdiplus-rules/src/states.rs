//! 描く先の設定の保存と入れ物の積み方。
//!
//! 保存 (`GdipSaveGraphics`) と入れ物 (`GdipBeginContainer2`) は一つの列に積む。番号を指して戻すと、
//! 指した積みとその上の全てが消え、指した積みの設定が返る。番号が違う種類の積みのものや、もう無いものなら何も起きない
//! (guest/gdipstate.golden)。

use sake_save::Save;

/// 積んだ訳。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Kind {
    /// 保存。
    #[save(1)]
    Saved,
    /// 入れ物。
    #[save(2)]
    Contained,
}

/// 積んだ一つ。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
struct Entry<T> {
    /// 戻すときに指す番号。
    #[save(1)]
    id: u32,
    /// 積んだ訳。
    #[save(2)]
    kind: Kind,
    /// 積んだときの設定。
    #[save(3)]
    held: T,
}

/// 保存した設定の列。下が先。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Stack<T> {
    /// 積んだもの。
    #[save(1)]
    entries: Vec<Entry<T>>,
}

impl<T> Default for Stack<T> {
    fn default() -> Self {
        Stack::new()
    }
}

impl<T> Stack<T> {
    /// 何も積んでいない列。
    #[must_use]
    pub const fn new() -> Self {
        Stack { entries: Vec::new() }
    }

    /// 設定 `held` を番号 `id` の `kind` の積みにする。
    ///
    /// # 契約
    /// - 後: 同じ `id` と `kind` の [`Stack::pop`] が `held` を返す @test(sake_gdiplus_rules::states::tests::a_pop_returns_what_was_pushed)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 整数はどの値でも (比べるだけ)
    pub fn push(&mut self, id: u32, kind: Kind, held: T) {
        self.entries.push(Entry { id, kind, held });
    }

    /// 番号 `id` の `kind` の積みから上を消して、その積みの設定を返す。
    ///
    /// # 契約
    /// - 後: 当てはまる積みが無ければ `None` で何も変えない。あれば一番上の当てはまるものの下だけが残る @test(sake_gdiplus_rules::states::tests::a_pop_keeps_only_what_lies_below)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番号はゲストの値でどの値でも
    pub fn pop(&mut self, id: u32, kind: Kind) -> Option<T> {
        let at = self.entries.iter().rposition(|entry| entry.id == id && entry.kind == kind)?;
        self.entries.drain(at..).next().map(|entry| entry.held)
    }

    /// 積んだ数。
    #[must_use]
    pub const fn depth(&self) -> usize {
        self.entries.len()
    }
}

#[cfg(test)]
mod tests;
