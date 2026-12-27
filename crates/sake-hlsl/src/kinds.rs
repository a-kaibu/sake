//! 高水準シェーダー言語の型と、誤りの文に出るその書き方。

pub(super) use crate::class::Class;
use core::fmt::{self, Display, Formatter};
use std::rc::Rc;

use sake_num::{Absent, OrAbsent as _};
use sake_shader::preprocess::Place;
mod display;
mod types;

/// 数の元の型。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Scalar {
    /// bool
    Bool,
    /// int
    Int,
    /// uint
    Uint,
    /// half
    Half,
    /// float
    Float,
    /// double
    Double,
    /// min16float
    Min16Float,
    /// min10float
    Min10Float,
    /// min16int
    Min16Int,
    /// min12int
    Min12Int,
    /// min16uint
    Min16Uint,
}

/// 数の並び方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Shape {
    /// 1つの数。
    One,
    /// 並び。
    Vector(u8),
    /// 行の数と列の数。
    Matrix(u8, u8),
}

/// 数の読み方の指定。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Norm {
    /// 指定なし。
    Plain,
    /// snorm
    Signed,
    /// unorm
    Unsigned,
}

/// 行列の置き方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Major {
    /// 指定なし。
    Free,
    /// row_major
    Row,
    /// column_major
    Column,
}

/// 数の型。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Number {
    /// 元の型。
    pub(super) scalar: Scalar,
    /// 並び方。
    pub(super) shape: Shape,
    /// 読み方。
    pub(super) norm: Norm,
    /// 置き方。
    pub(super) major: Major,
}

/// 物の型。
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Object {
    /// 種類。
    pub(super) class: Class,
    /// 要素の型。
    pub(super) element: Option<Type>,
    /// 要素の数 (InputPatch・OutputPatch) か、標本の数 (Texture2DMS)。
    pub(super) count: Option<u32>,
}

/// 書かれた意味の名前。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Semantic {
    /// 名前。番号も付いたまま。
    pub(super) name: Vec<u8>,
    /// 番号を除いた名前。
    pub(super) stem: Vec<u8>,
    /// 名前の終わりの番号。無ければ 0。
    pub(super) number: u32,
    /// `:` から名前の終わりまでの位置。
    pub(super) place: Place,
}

impl Semantic {
    /// 位置 `place` に書かれた名前 `name` を、名前と番号に分ける。
    ///
    /// # 契約
    /// - 拒む: 番号が 32 ビットに収まらなければ `None`
    /// - 後: 終わりの数字が番号で、数字が無ければ 0 @test(sake::guests d3dcompile::the_default_host_matches_windows) @test(sake-hlsl::numbers a_number_beyond_32_bits_is_refused)
    #[flux_rs::spec(fn(Vec<u8>, Place) -> Option<Self>)]
    pub(super) fn read(name: Vec<u8>, place: Place) -> Option<Self> {
        let mut stem = name.as_slice();
        while let Some((last, rest)) = stem.split_last()
            && last.is_ascii_digit()
        {
            stem = rest;
        }
        let written = name.get(stem.len()..)?;
        let number = if written.is_empty() { 0 } else { core::str::from_utf8(written).ok()?.parse().ok()? };
        Some(Self { stem: stem.to_vec(), number, name, place })
    }
}

/// 構造体の要素。
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Member {
    /// 名前。
    pub(super) name: Vec<u8>,
    /// 型。
    pub(super) kind: Type,
    /// 意味の名前。
    pub(super) semantic: Option<Semantic>,
    /// 補間の指定。
    pub(super) usage: crate::usage::Usage,
}

/// 構造体の型。
#[derive(Debug)]
pub(super) struct Struct {
    /// 名前。無ければ空。
    pub(super) name: Vec<u8>,
    /// 継いだ構造体。
    pub(super) bases: Vec<Rc<Struct>>,
    /// 宣言の番号。同じ番号なら同じ宣言。
    pub(super) number: usize,
    /// 中身。`{` の中では、まだ何も持たない。
    pub(super) body: Body,
    /// 書き方の頭の語。
    pub(super) word: &'static str,
}

/// 構造体の波括弧の中。
#[derive(Debug, Default)]
pub(super) struct Body {
    /// 要素。継いだものを先に置く。
    pub(super) members: Vec<Member>,
    /// `static` の変数の名前と番号。
    pub(super) statics: Vec<(Vec<u8>, usize)>,
    /// 関数の名前と番号。
    pub(super) functions: Vec<(Vec<u8>, usize)>,
}

impl Body {
    /// 名前 `name` の関数の番号。
    ///
    /// # 契約
    /// - 後: 書かれた順の番号 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self, &[u8]) -> Vec<usize>)]
    pub(super) fn named(&self, name: &[u8]) -> Vec<usize> {
        let mut all = Vec::new();
        for (own, number) in &self.functions {
            if own == name {
                all.push(*number);
            }
        }
        all
    }
}

impl Struct {
    /// 要素。閉じるまでは空。
    ///
    /// # 契約
    /// - 後: 要素。閉じるまでは空 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self) -> &[Member])]
    pub(super) fn members(&self) -> &[Member] {
        &self.body.members
    }

    /// `static` の変数。
    ///
    /// # 契約
    /// - 後: `static` の変数 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self) -> &[(Vec<u8>, usize)])]
    pub(super) fn statics(&self) -> &[(Vec<u8>, usize)] {
        &self.body.statics
    }

    /// 関数。
    ///
    /// # 契約
    /// - 後: 構造体の本体に書かれた順の、関数の名前と番号 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self) -> &[(Vec<u8>, usize)])]
    pub(super) fn functions(&self) -> &[(Vec<u8>, usize)] {
        &self.body.functions
    }
}

/// 型の中身。
#[derive(Clone, Debug)]
pub(super) enum Kind {
    /// void
    Void,
    /// NULL
    Null,
    /// string
    Text,
    /// 数。
    Number(Number),
    /// 物。
    Object(Rc<Object>),
    /// 構造体。
    Struct(Rc<Struct>),
    /// 並び。長さ 0 は書かれなかった長さ。
    Array(Rc<Type>, u32),
}

/// 型の名付け方。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Label {
    /// 型そのものの名前。
    Own,
    /// `vector<>` か `matrix<>`。
    Generic,
    /// typedef の名前。
    Alias(Rc<[u8]>),
}

/// 式や変数の型。
#[derive(Clone, Debug)]
pub(super) struct Type {
    /// 書き換えられない。
    pub(super) constant: bool,
    /// 呼び出し側の決める値から来た。
    pub(super) uniform: bool,
    /// 名付け方。
    pub(super) label: Label,
    /// 中身。
    pub(super) kind: Kind,
}
