//! 定めたマクロの表。

use std::collections::BTreeMap;
use std::rc::Rc;

use super::state::Macro;

/// 定めたマクロを名前で引く表。
///
/// 表に名前があることと、`#ifdef` や `defined` でマクロがあるとみなすことは違う。後のほうは [`super::state::State::defined`] で調べる。
#[derive(Debug, Default)]
pub(super) struct Macros(BTreeMap<Vec<u8>, Rc<Macro>>);

impl Macros {
    /// 名前 `name` の中身。
    ///
    /// # 契約
    /// - 拒む: 定めていなければ `None`
    /// - 後: 最後に定めたもの
    ///
    /// 篩型で絞らない: 名前はどの並びでも
    #[flux_rs::spec(fn(&Self, &[u8]) -> Option<&Rc<Macro>>)]
    pub(super) fn body(&self, name: &[u8]) -> Option<&Rc<Macro>> {
        self.0.get(name)
    }

    /// 名前 `name` を `body` に定める。
    ///
    /// # 契約
    /// - 後: 前の中身は捨てる
    /// - 変える: self
    ///
    /// 篩型で絞らない: 名前はどの並びでも
    #[flux_rs::spec(fn(&mut Self, Vec<u8>, Macro))]
    pub(super) fn define(&mut self, name: Vec<u8>, body: Macro) {
        self.0.insert(name, Rc::new(body));
    }

    /// 名前 `name` を消す。
    ///
    /// # 契約
    /// - 後: 無い名前なら何もしない
    /// - 変える: self
    ///
    /// 篩型で絞らない: 名前はどの並びでも
    #[flux_rs::spec(fn(&mut Self, &[u8]))]
    pub(super) fn forget(&mut self, name: &[u8]) {
        self.0.remove(name);
    }
}
