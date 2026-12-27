//! user32 の表の番号: ウィンドウのクラスのアトムと、登録したメッセージ・クリップボードの形式の番号。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use sake_ordered::BTreeMap;
use sake_save::Save;

/// クラスのアトムと登録したメッセージの番号の始まり。
pub const FIRST_ATOM: u16 = 0xC000;

/// 登録したメッセージかクリップボードの形式。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
struct Registered {
    /// 番号。
    #[save(1)]
    atom: u16,
    /// 最初に登録したときの名前。
    #[save(2)]
    name: Vec<u8>,
}

/// user32 の表。クラスと登録したメッセージは、同じ番号の列から番号を取る。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Atoms {
    /// 次の番号 (0 はまだ一つも取っていない)。
    #[save(1)]
    next: u16,
    /// 名前の形 (大文字) から、登録したもの。
    #[save(2)]
    messages: BTreeMap<Vec<u8>, Registered>,
}

impl Atoms {
    /// 次の番号を取る。
    ///
    /// # 契約
    /// - 拒む: 0xFFFE の次は尽きて `None` (0xFFFF は返さない) @test(numbers_are_fresh_until_they_run_out)
    /// - 後: [`FIRST_ATOM`] から順の、前に返していない番号 @test(numbers_are_fresh_until_they_run_out) @kani(user_next_atom)
    /// - 失敗: 何も変えない @test(numbers_are_fresh_until_they_run_out)
    pub fn take(&mut self) -> Option<u16> {
        let (atom, next) = following(self.next)?;
        self.next = next;
        Some(atom)
    }

    /// 名前の形 `key` で登録した番号。
    ///
    /// # 契約
    /// - 拒む: 登録していなければ `None`
    /// - 後: 登録した番号 @test(a_name_keeps_its_number)
    #[must_use]
    pub fn message(&self, key: &[u8]) -> Option<u16> {
        self.messages.get(key).map(|registered| registered.atom)
    }

    /// 名前の形 `key` に、まだ無ければ新しい番号を付けて覚え、番号を返す。
    ///
    /// # 契約
    /// - 拒む: 番号が尽きていて、まだ無い名前なら `None`
    /// - 後: 同じ形の名前には同じ番号を返し、最初の名前 `name` を覚えたままにする @test(a_name_keeps_its_number)
    pub fn register(&mut self, key: Vec<u8>, name: Vec<u8>) -> Option<u16> {
        if let Some(atom) = self.message(&key) {
            return Some(atom);
        }
        let atom = self.take()?;
        self.messages.insert(key, Registered { atom, name });
        Some(atom)
    }

    /// 登録した番号 `atom` の名前。
    ///
    /// # 契約
    /// - 拒む: 登録していない番号なら `None`
    /// - 後: 最初に登録したときの名前 @test(a_name_keeps_its_number)
    #[must_use]
    pub fn name_of(&self, atom: u32) -> Option<&[u8]> {
        self.messages.values().find(|registered| u32::from(registered.atom) == atom).map(|registered| registered.name.as_slice())
    }
}

/// `next` を覚えているときに取る番号と、その次に覚える値。
///
/// # 契約
/// - 前: `next` は 0 か [`FIRST_ATOM`] 以上 @caller
/// - 拒む: 0xFFFF まで取り終えれば `None` @kani(user_next_atom)
/// - 後: 最初は [`FIRST_ATOM`]、次からは前の番号の次。覚える値はその番号の次 @kani(user_next_atom) @test(numbers_are_fresh_until_they_run_out)
const fn following(next: u16) -> Option<(u16, u16)> {
    let atom = if next == 0 { FIRST_ATOM } else { next };
    match atom.checked_add(1) {
        Some(following) => Some((atom, following)),
        None => None,
    }
}
