//! 名前の表。

use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;

use crate::kinds::Type;

/// 名前の指すもの。
#[derive(Clone, Debug)]
pub(super) enum Symbol {
    /// 変数の番号。
    Variable(usize),
    /// 型。
    Type(Type),
    /// 同じ名前の関数の番号。
    Function(Vec<usize>),
    /// 今の構造体の要素。
    Member,
    /// 使えない名前: technique や名前空間。
    Other,
}

/// 名前の表の重なり。
#[derive(Debug)]
pub(super) struct Scopes {
    global: BTreeMap<Vec<u8>, Symbol>,
    inner: Vec<BTreeMap<Vec<u8>, Symbol>>,
}

impl Default for Scopes {
    /// 大域の範囲だけを開いた名前の表。
    ///
    /// # 契約
    /// - 後: 大域の範囲だけを開いた名前の表 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn() -> Self)]
    fn default() -> Self {
        Self { global: BTreeMap::new(), inner: Vec::new() }
    }
}

impl Scopes {
    /// 一番内側の範囲の `name` を `symbol` にし、前の物を返す。`symbol` が無ければ名前を消す。
    ///
    /// # 契約
    /// - 拒む: 当てはまるものが無ければ `None`
    /// - 後: 一番内側の範囲の `name` を `symbol` にし、前の物を返す。`symbol` が無ければ名前を消す @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self, &[u8], Option<Symbol>) -> Option<Symbol>)]
    pub(super) fn swap(&mut self, name: &[u8], symbol: Option<Symbol>) -> Option<Symbol> {
        let scope = self.inner.last_mut().absent(Absent::Empty, &mut self.global);
        match symbol {
            Some(symbol) => scope.insert(name.to_vec(), symbol),
            None => scope.remove(name),
        }
    }

    /// 大域の範囲にいるか。
    ///
    /// # 契約
    /// - 後: 大域の範囲にいるなら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&Self) -> bool)]
    pub(super) const fn outermost(&self) -> bool {
        self.inner.is_empty()
    }

    /// 新しい範囲を開く。
    ///
    /// # 契約
    /// - 後: 新しい範囲を開く @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self) -> ())]
    pub(super) fn open(&mut self) {
        self.inner.push(BTreeMap::new());
    }

    /// 一番内側の範囲を閉じる。
    ///
    /// # 契約
    /// - 後: 一番内側の範囲を閉じる @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self) -> ())]
    pub(super) fn close(&mut self) {
        self.inner.pop();
    }

    /// 名前 `name` の指すもの。
    ///
    /// # 契約
    /// - 拒む: 当てはまるものが無ければ `None`
    /// - 後: 名前 `name` の指すもの @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&Self, &[u8]) -> Option<&Symbol>)]
    pub(super) fn find(&self, name: &[u8]) -> Option<&Symbol> {
        self.inner.iter().rev().find_map(|scope| scope.get(name)).or_else(|| self.global.get(name))
    }

    /// 一番内側の範囲で `name` の指すもの。
    ///
    /// # 契約
    /// - 拒む: 当てはまるものが無ければ `None`
    /// - 後: 一番内側の範囲で `name` の指すもの @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&Self, &[u8]) -> Option<&Symbol>)]
    pub(super) fn own(&self, name: &[u8]) -> Option<&Symbol> {
        self.inner.last().absent(Absent::Empty, &self.global).get(name)
    }

    /// 一番内側の範囲に置く。
    ///
    /// # 契約
    /// - 後: 一番内側の範囲に置く @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self, Vec<u8>, Symbol) -> ())]
    pub(super) fn put(&mut self, name: Vec<u8>, symbol: Symbol) {
        self.inner.last_mut().absent(Absent::Empty, &mut self.global).insert(name, symbol);
    }
}

impl Scopes {
    /// 大域で `name` の指すもの。
    ///
    /// # 契約
    /// - 拒む: 当てはまるものが無ければ `None`
    /// - 後: 大域で `name` の指すもの @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&Self, &[u8]) -> Option<&Symbol>)]
    pub(super) fn global(&self, name: &[u8]) -> Option<&Symbol> {
        self.global.get(name)
    }

    /// 大域に置く。
    ///
    /// # 契約
    /// - 後: 大域に置く @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self, Vec<u8>, Symbol) -> ())]
    pub(super) fn put_global(&mut self, name: Vec<u8>, symbol: Symbol) {
        self.global.insert(name, symbol);
    }
}
