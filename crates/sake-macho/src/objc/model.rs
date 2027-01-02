//! Objective-C の表から読んだもの: クラス・カテゴリ・セレクタ・文字列の定数と、読めない理由。

#[cfg(doc)]
use crate::linking::Linking;
use crate::linking::Unlinkable;

/// 番地を持つ欄の指す先。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    /// このファイルの番地。
    Local(u64),
    /// 取り込む名前 ([`Linking::imports`] の位置) の番地に `addend` を足した所。
    Import {
        /// [`Linking::imports`] の位置。
        import: usize,
        /// 足す数。
        addend: u64,
    },
}

/// メソッド。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Method<'a> {
    /// セレクタの名前。
    pub name: &'a [u8],
    /// 引数と戻り値の型の文字列。
    pub types: &'a [u8],
    /// 実装の番地。
    pub imp: u64,
}

/// インスタンス変数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ivar<'a> {
    /// 位置を持つ 4 バイトの番地。上のクラスが大きくなれば、ランタイムがここを書き換える。
    pub slot: u64,
    /// ファイルの決めた、インスタンスの先頭からの位置。
    pub offset: u32,
    /// 名前。
    pub name: &'a [u8],
    /// 位置の揃え (2 の冪の指数。全てのビットが 1 なら番地の大きさ)。
    pub alignment: u32,
    /// バイト数。
    pub size: u32,
}

/// このファイルが定めるクラス。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Class<'a> {
    /// クラスの構造体の番地。
    pub at: u64,
    /// メタクラスの構造体の番地。
    pub meta: u64,
    /// 上のクラス。根のクラスは `None`。
    pub superclass: Option<Target>,
    /// 名前。
    pub name: &'a [u8],
    /// 自分のインスタンス変数の始まりの位置。
    pub instance_start: u32,
    /// インスタンスのバイト数。
    pub instance_size: u32,
    /// インスタンスメソッド。
    pub methods: Vec<Method<'a>>,
    /// クラスメソッド。
    pub class_methods: Vec<Method<'a>>,
    /// インスタンス変数 (名前の無いビットの詰め物は含まない)。
    pub ivars: Vec<Ivar<'a>>,
}

/// クラスに後から足すメソッドの組。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Category<'a> {
    /// 名前。
    pub name: &'a [u8],
    /// 足す先のクラス。
    pub class: Target,
    /// インスタンスメソッド。
    pub methods: Vec<Method<'a>>,
    /// クラスメソッド。
    pub class_methods: Vec<Method<'a>>,
}

/// 使うセレクタ。ランタイムは `at` の番地を、同じ名前のただ一つの番地へ書き換える。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Selector<'a> {
    /// 番地を持つ欄の番地。
    pub at: u64,
    /// 名前。
    pub name: &'a [u8],
}

/// 使うクラスを指す欄。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reference {
    /// 欄の番地。
    pub at: u64,
    /// 指す先。
    pub target: Target,
}

/// 文字列の中身。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Text<'a> {
    /// 1 バイトの文字 (ASCII)。
    Eight(&'a [u8]),
    /// UTF-16。
    Sixteen(Vec<u16>),
}

/// `@"…"` の定数。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Constant<'a> {
    /// 構造体の番地。
    pub at: u64,
    /// 中身。
    pub text: Text<'a>,
}

/// `+load` を持つ、後回しにしないクラスかカテゴリ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Load {
    /// クラスの番地。
    Class(u64),
    /// [`Objc::categories`] の番号。
    Category(usize),
}

/// 実行ファイルの Objective-C の表。どれもファイルの順。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Objc<'a> {
    /// 定めるクラス。
    pub classes: Vec<Class<'a>>,
    /// 定めるカテゴリ。
    pub categories: Vec<Category<'a>>,
    /// 使うセレクタ。
    pub selectors: Vec<Selector<'a>>,
    /// 使うクラス。
    pub class_references: Vec<Reference>,
    /// `super` へ送るときのクラス。
    pub super_references: Vec<Reference>,
    /// 文字列の定数。
    pub constants: Vec<Constant<'a>>,
    /// 始める前に `+load` を呼ぶクラスとカテゴリの番地。
    pub loads: Vec<Load>,
}

/// 読めない理由。番地は読めなかった所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unreadable {
    /// ファイルか書き換えの表が読めない。
    Linking(Unlinkable),
    /// ファイルに無い番地。
    Outside(u64),
    /// 番地を持つはずの欄が空か、書き換えの無い数。
    Pointer(u64),
    /// 一覧の大きさや形が合わない。
    List(u64),
    /// Swift のクラス。
    Swift(u64),
    /// 知らない旗の文字列の定数。
    Constant(u64),
}
