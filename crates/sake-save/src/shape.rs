//! 保存の形: 型ごとの、欄と種類の番号と、値の並べ方。
//!
//! 形は型から作る ([`crate::Save::shape`]) ので、書き方と食い違わない。前のビルドの形を書き留めた台帳 ([`Ledger`]) を今の形と比べると、前の保存を読めなくする変更が分かる。

use alloc::borrow::ToOwned;
use alloc::boxed::Box;
use sake_ordered::BTreeMap;
use alloc::string::String;
use core::cell::RefCell;
use core::fmt;

mod compare;
mod fit;
mod text;

/// 一つの数の書き方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Number {
    /// 符号の無い数のビット数。
    Unsigned(u32),
    /// 符号のある数のビット数。
    Signed(u32),
    /// 並びの中の位置と数。32 ビットの数は全て入り、入る大きさはホストで変わる。
    Size,
    /// 浮動小数点の数のビット数。
    Float(u32),
    /// 真偽。
    Bool,
}

/// 構造体の一つの番号。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Field {
    /// いつもある欄。
    Always(Shape),
    /// 無い保存も読む欄。
    Optional(Shape),
    /// やめた欄。
    Retired,
}

/// 名前の付いた状態の集まりの、一つの名前。どの名前も、無い保存を読める。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    /// 今も持つ状態。
    Kept(Shape),
    /// やめた状態。
    Retired,
}

/// 値の並べ方。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Shape {
    /// 一つの数。
    Number(Number),
    /// 0 にならない数。
    NonZero(Number),
    /// UTF-8 の文字列。
    Text,
    /// 区切らずに詰めた数の並び。
    Packed(Number),
    /// 区切った並び。
    List(Box<Shape>),
    /// 長さの決まった並び。
    Array(usize, Box<Shape>),
    /// 番号の付いた欄の集まり。
    Fields(BTreeMap<u64, Field>),
    /// 番号の付いた種類のどれか一つ。
    Kinds(BTreeMap<u64, Shape>),
    /// 名前の付いた状態の集まり。
    Named(BTreeMap<String, State>),
    /// 別に作った保存の全体を、中身にしたもの。
    Nested(Box<Shape>),
    /// 名前の付いた型。
    Type(String),
}

impl Shape {
    /// 前から 1 番、2 番の欄にした組。
    #[must_use]
    pub fn tuple<const N: usize>(parts: [Shape; N]) -> Shape {
        Shape::Fields((1..).zip(parts.into_iter().map(Field::Always)).collect())
    }

    /// 名前の付いた状態 `states` と、やめた名前 `retired`。
    #[must_use]
    pub fn named<const N: usize>(states: [(&str, Shape); N], retired: &[&str]) -> Shape {
        let kept = states.into_iter().map(|(name, shape)| (name.to_owned(), State::Kept(shape)));
        Shape::Named(kept.chain(retired.iter().map(|name| ((*name).to_owned(), State::Retired))).collect())
    }

    /// 番号の付いた欄 `fields` と、やめた番号 `retired`。
    #[must_use]
    pub fn fields<const N: usize>(fields: [(u64, Field); N], retired: &[u64]) -> Shape {
        Shape::Fields(fields.into_iter().chain(retired.iter().map(|number| (*number, Field::Retired))).collect())
    }

    /// 番号の付いた種類。
    #[must_use]
    pub fn kinds<const N: usize>(kinds: [(u64, Shape); N]) -> Shape {
        Shape::Kinds(kinds.into_iter().collect())
    }

    /// 区切った並び。
    #[must_use]
    pub fn list(item: Shape) -> Shape {
        Shape::List(Box::new(item))
    }
}

/// 作っている間の、名前の付いた型の形。
#[derive(Debug, Default)]
pub struct Shapes {
    types: RefCell<BTreeMap<String, Option<Shape>>>,
}

impl Shapes {
    /// 型 `T` を指す形。まだ作っていなければ、これから作る印を付けて `None`。自分を含む型も、二度目はここで止まる。
    #[must_use]
    pub fn known<T>(&self) -> Option<Shape> {
        let name = core::any::type_name::<T>();
        let mut types = self.types.borrow_mut();
        if types.contains_key(name) {
            return Some(Shape::Type(name.to_owned()));
        }
        types.insert(name.to_owned(), None);
        None
    }

    /// 状態の集まり `T` の、`field` の指す欄の形。
    pub fn of<T, S: crate::Save>(&self, _field: fn(&T) -> &S) -> Shape {
        S::shape(self)
    }

    /// 型 `T` の形を、構造体 `Base` の欄をどれも無くてもよいものにして、`extra` の番号と形の欄を足したものにする。前は `Base` だった所を、
    /// 後から「`Base` か別の物」にした型に使う。
    #[must_use]
    pub fn widened<T, Base: crate::Save>(&self, extra: &[(u64, fn(&Shapes) -> Shape)]) -> Shape {
        if let Some(known) = self.known::<T>() {
            return known;
        }
        let base = Base::shape(self);
        let extra: alloc::vec::Vec<(u64, Shape)> = extra.iter().map(|(number, shape)| (*number, shape(self))).collect();
        let Shape::Type(name) = base.clone() else { return base };
        let Some(Some(Shape::Fields(mut fields))) = self.types.borrow().get(&name).cloned() else { return base };
        for field in fields.values_mut() {
            if let Field::Always(shape) = field {
                *field = Field::Optional(shape.clone());
            }
        }
        for (number, shape) in extra {
            fields.insert(number, Field::Optional(shape));
        }
        self.define::<T>(Shape::Fields(fields))
    }

    /// 型 `T` の形を `shape` にして、`T` を指す形を返す。
    #[must_use]
    pub fn define<T>(&self, shape: Shape) -> Shape {
        let name = core::any::type_name::<T>();
        self.types.borrow_mut().insert(name.to_owned(), Some(shape));
        Shape::Type(name.to_owned())
    }
}

/// 台帳: 保存の入口ごとの形と、そこから届く全ての型の形。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Ledger {
    /// 入口。
    roots: BTreeMap<String, Shape>,
    /// 名前の付いた型。
    types: BTreeMap<String, Shape>,
}

impl Ledger {
    /// 入口 `roots` と、作りながら集めた型 `shapes` の台帳。
    #[must_use]
    pub fn new(roots: BTreeMap<String, Shape>, shapes: Shapes) -> Ledger {
        Ledger { roots, types: shapes.types.into_inner().into_iter().filter_map(|(name, shape)| Some((name, shape?))).collect() }
    }
}

/// 台帳を読めない理由。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unreadable(String);

impl fmt::Display for Unreadable {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str(&self.0)
    }
}
