//! 型の合わせ方: 揃える型と、変えられるか、失うものがあるか。

use sake_num::host_len;
use crate::kinds::{Kind, Scalar, Shape, Type};

/// 変換の可否。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Fit {
    /// 変えられる。後ろを切り捨てるか。
    Fits {
        /// 切り捨てる。
        cut: bool,
    },
    /// 書かれた変換でだけ変えられる。
    Explicit,
    /// 変えられない。
    Never,
}

/// 後ろに型の文字の付かない書かれた数を、元の型 `own` の相手と揃える型。
///
/// # 契約
/// - 後: 後ろに型の文字の付かない書かれた数を、元の型 `own` の相手と揃える型 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
#[flux_rs::spec(fn(Scalar, Scalar) -> Scalar)]
pub(super) const fn adapt(literal: Scalar, own: Scalar) -> Scalar {
    match (literal.floating(), own) {
        (true, _) if own.floating() => own,
        (true, _) => Scalar::Float,
        (false, Scalar::Bool) => Scalar::Int,
        (false, _) => own,
    }
}

/// 1つの数で済む形か。
///
/// # 契約
/// - 後: 1つの数で済む形なら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
#[flux_rs::spec(fn(Shape) -> bool)]
pub(super) const fn single(shape: Shape) -> bool {
    shape.size() == 1
}

/// 並びとみなせる形の長さ。
///
/// # 契約
/// - 拒む: 当てはまるものが無ければ `None`
/// - 後: 並びとみなせる形の長さ @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
#[flux_rs::spec(fn(Shape) -> Option<u8>)]
const fn line(shape: Shape) -> Option<u8> {
    match shape {
        Shape::Vector(count) | Shape::Matrix(1, count) | Shape::Matrix(count, 1) => Some(count),
        Shape::One | Shape::Matrix(..) => None,
    }
}

/// 形 `from` を形 `to` に変えられるか。
///
/// # 契約
/// - 後: 形 `from` を形 `to` に変えられるか @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
#[flux_rs::spec(fn(Shape, Shape) -> Fit)]
pub(super) const fn fit(from: Shape, to: Shape) -> Fit {
    if single(from) {
        return Fit::Fits { cut: false };
    }
    if single(to) {
        return Fit::Fits { cut: true };
    }
    let cut = from.size() > to.size();
    let fits = match (from, to) {
        (Shape::Matrix(rows, columns), Shape::Matrix(wanted, across)) => wanted <= rows && across <= columns,
        (_, _) => match (line(from), line(to)) {
            (Some(own), Some(wanted)) => own >= wanted,
            (_, _) => from.size() == to.size(),
        },
    };
    if fits { Fit::Fits { cut } } else { Fit::Never }
}

/// 形の行と列の数。並びは1行とみなす。
///
/// # 契約
/// - 後: 形の行と列の数。並びは1行とみなす @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
#[flux_rs::spec(fn(Shape) -> (u8, u8))]
const fn sides(shape: Shape) -> (u8, u8) {
    match shape {
        Shape::One => (1, 1),
        Shape::Vector(count) => (1, count),
        Shape::Matrix(rows, columns) => (rows, columns),
    }
}

/// 形 `outer` が、行でも列でも形 `inner` を覆うか。
///
/// # 契約
/// - 後: 形 `outer` が、行でも列でも形 `inner` を覆うなら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
#[flux_rs::spec(fn(Shape, Shape) -> bool)]
pub(super) const fn covers(outer: Shape, inner: Shape) -> bool {
    let (own, other) = (sides(outer), sides(inner));
    own.0 >= other.0 && own.1 >= other.1
}

/// 2つの形を揃える形と、切り捨てがあるか。
///
/// # 契約
/// - 拒む: 当てはまるものが無ければ `None`
/// - 後: 2つの形を揃える形と、切り捨てがあるか @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
#[flux_rs::spec(fn(Shape, Shape) -> Option<(Shape, bool)>)]
pub(super) const fn common(left: Shape, right: Shape) -> Option<(Shape, bool)> {
    if single(left) {
        return Some((if single(right) { left } else { right }, false));
    }
    if single(right) {
        return Some((left, false));
    }
    let cut = left.size() != right.size();
    match (left, right) {
        (Shape::Matrix(rows, columns), Shape::Matrix(own, across)) => {
            if own <= rows && across <= columns {
                Some((right, cut))
            } else if rows <= own && columns <= across {
                Some((left, cut))
            } else {
                None
            }
        }
        (_, _) => match (line(left), line(right)) {
            (Some(own), Some(other)) => Some((if other < own { right } else { left }, cut)),
            (_, _) => {
                if cut {
                    None
                } else {
                    Some((left, false))
                }
            }
        },
    }
}

/// 2つの元の型を揃える型。
///
/// # 契約
/// - 後: 2つの元の型を揃える型 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
#[flux_rs::spec(fn(Scalar, Scalar) -> Scalar)]
pub(super) const fn blend(left: Scalar, right: Scalar) -> Scalar {
    /// 元の型の、揃える時の強さ。
    ///
    /// # 契約
    /// - 後: 元の型の、揃える時の強さ @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(Scalar) -> u8)]
    const fn rank(scalar: Scalar) -> u8 {
        match scalar {
            Scalar::Bool => 0,
            Scalar::Min12Int => 1,
            Scalar::Min16Int => 2,
            Scalar::Min16Uint => 3,
            Scalar::Int => 4,
            Scalar::Uint => 5,
            Scalar::Min10Float => 6,
            Scalar::Min16Float => 7,
            Scalar::Half => 8,
            Scalar::Float => 9,
            Scalar::Double => 10,
        }
    }
    match (left, right) {
        (Scalar::Half, Scalar::Half) => Scalar::Half,
        (Scalar::Double, _) | (_, Scalar::Double) => Scalar::Double,
        (Scalar::Half, _) | (_, Scalar::Half) => Scalar::Float,
        (Scalar::Int, Scalar::Min16Uint) | (Scalar::Min16Uint, Scalar::Int) => Scalar::Uint,
        (_, _) => {
            if rank(left) < rank(right) {
                right
            } else {
                left
            }
        }
    }
}

/// `from` から `to` への変換で、失うものがあるか。
///
/// # 契約
/// - 後: `from` から `to` への変換で、失うものがあるなら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
#[flux_rs::spec(fn(Scalar, Scalar) -> bool)]
pub(super) const fn loses(from: Scalar, to: Scalar) -> bool {
    /// 元の型のバイト数。
    ///
    /// # 契約
    /// - 後: 元の型のバイト数 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(Scalar) -> u8)]
    const fn size(scalar: Scalar) -> u8 {
        match scalar {
            Scalar::Bool => 1,
            Scalar::Min10Float => 10,
            Scalar::Min12Int => 12,
            Scalar::Min16Float | Scalar::Min16Int | Scalar::Min16Uint => 16,
            Scalar::Int | Scalar::Uint | Scalar::Half | Scalar::Float => 32,
            Scalar::Double => 64,
        }
    }
    !matches!(to, Scalar::Bool) && size(from) > size(to)
}

/// 型の葉を順に渡す。
///
/// # 契約
/// - 後: 型の葉を順に渡す @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
#[flux_rs::spec(fn(&Type) -> Vec<Kind>)]
fn leaves(own: &Type) -> Vec<Kind> {
    match &own.kind {
        Kind::Struct(shape) => shape.members().iter().flat_map(|member| leaves(&member.kind)).collect(),
        Kind::Array(element, count) => vec![leaves(element); host_len(*count)].concat(),
        Kind::Void | Kind::Null | Kind::Text | Kind::Number(_) | Kind::Object(_) => vec![own.kind.clone()],
    }
}

/// 型の持つ数の元の型を順に渡す。物があれば `None` が混じる。
///
/// # 契約
/// - 後: 型の持つ数の元の型を順に渡す。物があれば `None` が混じる @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
#[flux_rs::spec(fn(&Type) -> Vec<Option<Scalar>>)]
fn parts(own: &Type) -> Vec<Option<Scalar>> {
    let mut all = Vec::new();
    for leaf in leaves(own) {
        match leaf {
            Kind::Number(number) => all.resize(all.len().saturating_add(usize::from(number.shape.size())), Some(number.scalar)),
            Kind::Void | Kind::Null | Kind::Text | Kind::Object(_) | Kind::Struct(_) | Kind::Array(..) => all.push(None),
        }
    }
    all
}

/// 型 `from` の値を型 `to` に変えられるか。
///
/// # 契約
/// - 後: 型 `from` の値を型 `to` に変えられるか @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
#[flux_rs::spec(fn(&Type, &Type) -> Fit)]
pub(super) fn convert(from: &Type, to: &Type) -> Fit {
    if let Some(fit) = crate::method::upward(from, to) {
        return fit;
    }
    match (&from.kind, &to.kind) {
        (Kind::Number(own), Kind::Number(wanted)) => fit(own.shape, wanted.shape),
        (Kind::Object(own), Kind::Object(wanted)) => {
            if own.class.accepts(wanted.class) && own.element == wanted.element {
                Fit::Fits { cut: false }
            } else {
                Fit::Never
            }
        }
        (Kind::Null, Kind::Object(_)) | (Kind::Text, Kind::Text) | (Kind::Void, Kind::Void) => Fit::Fits { cut: false },
        (Kind::Struct(_) | Kind::Array(..), Kind::Struct(_) | Kind::Array(..)) => {
            if from.kind == to.kind || leaves(from) == leaves(to) { Fit::Fits { cut: false } } else { gather(from, to) }
        }
        (Kind::Number(own), Kind::Struct(_) | Kind::Array(..)) => {
            if single(own.shape) {
                if parts(to).iter().all(Option::is_some) { Fit::Explicit } else { Fit::Never }
            } else if matches!(own.shape, Shape::Matrix(..)) {
                Fit::Never
            } else {
                gather(from, to)
            }
        }
        (Kind::Struct(_) | Kind::Array(..), Kind::Number(_) | Kind::Object(_)) | (Kind::Object(_), Kind::Struct(_) | Kind::Array(..)) => {
            gather(from, to)
        }
        (Kind::Void | Kind::Null | Kind::Text | Kind::Number(_) | Kind::Object(_) | Kind::Struct(_) | Kind::Array(..), _) => Fit::Never,
    }
}

/// 並びや構造体の頭から値を集めれば足りるか。
///
/// # 契約
/// - 後: 並びや構造体の頭から値を集めれば足りるか @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
#[flux_rs::spec(fn(&Type, &Type) -> Fit)]
fn gather(from: &Type, to: &Type) -> Fit {
    if from.as_object().is_some() && leaves(to).is_empty() {
        return Fit::Never;
    }
    if to.as_number().is_some_and(|number| matches!(number.shape, Shape::One)) && parts(from).is_empty() {
        return Fit::Explicit;
    }
    let (from, to) = (leaves(from), leaves(to));
    let mut own = from.iter().flat_map(pieces);
    let enough = to.iter().flat_map(pieces).all(|wanted| match (own.next(), wanted) {
        (Some(Piece::Number), Piece::Number) => true,
        (Some(Piece::Other(kind)), Piece::Other(wanted)) => kind == wanted,
        (_, _) => false,
    });
    if enough { Fit::Explicit } else { Fit::Never }
}

/// 葉のかけら。
#[derive(Clone, Copy)]
enum Piece<'a> {
    /// 数1つ。
    Number,
    /// 物など。
    Other(&'a Kind),
}

/// 葉をかけらに分ける。
///
/// # 契約
/// - 後: 葉をかけらに分ける @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
#[flux_rs::spec(fn(&Kind) -> Vec<Piece>)]
fn pieces(leaf: &Kind) -> Vec<Piece<'_>> {
    match leaf {
        Kind::Number(number) => vec![Piece::Number; usize::from(number.shape.size())],
        Kind::Void | Kind::Null | Kind::Text | Kind::Object(_) | Kind::Struct(_) | Kind::Array(..) => vec![Piece::Other(leaf)],
    }
}
