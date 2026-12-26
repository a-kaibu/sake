//! 組み込み関数の引数の型と、呼び出しの引数との合わせ方。

use core::fmt::{self, Display, Formatter};

use sake_num::{Absent, OrAbsent as _};

use crate::kinds::{Class, Scalar, Shape, Type};
use crate::shapes::{self, Fit};

/// 引数に使える元の型の集まり。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Scalars(&'static [Scalar]);

/// double
pub(super) const DOUBLE: Scalars = Scalars(&[Scalar::Double]);
/// int
pub(super) const INT: Scalars = Scalars(&[Scalar::Int]);
/// uint
pub(super) const UINT: Scalars = Scalars(&[Scalar::Uint]);
/// 32ビットの整数。
pub(super) const WHOLE: Scalars = Scalars(&[Scalar::Int, Scalar::Uint]);
/// float と half。
pub(super) const FULL: Scalars = Scalars(&[Scalar::Float, Scalar::Half]);
/// 32ビットの数。
pub(super) const WORD: Scalars = Scalars(&[Scalar::Float, Scalar::Half, Scalar::Int, Scalar::Uint]);
/// double の他の小数。
pub(super) const REAL: Scalars = Scalars(&[Scalar::Float, Scalar::Half, Scalar::Min10Float, Scalar::Min16Float]);
/// 小数。
pub(super) const WIDE: Scalars =
    Scalars(&[Scalar::Float, Scalar::Half, Scalar::Double, Scalar::Min10Float, Scalar::Min16Float]);
/// bool の他の数。
pub(super) const ALL: Scalars = Scalars(&[
    Scalar::Float,
    Scalar::Half,
    Scalar::Double,
    Scalar::Min10Float,
    Scalar::Min16Float,
    Scalar::Int,
    Scalar::Uint,
    Scalar::Min12Int,
    Scalar::Min16Int,
    Scalar::Min16Uint,
]);
/// 数。
pub(super) const EVERY: Scalars = Scalars(&[
    Scalar::Float,
    Scalar::Half,
    Scalar::Double,
    Scalar::Min10Float,
    Scalar::Min16Float,
    Scalar::Int,
    Scalar::Uint,
    Scalar::Min12Int,
    Scalar::Min16Int,
    Scalar::Min16Uint,
    Scalar::Bool,
]);

/// 引数の形の決まり。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Form {
    /// 1つの数。
    One,
    /// 1つの数。長い並びは切り捨てる。
    Loose,
    /// 何でもよい。他の引数と揃える。
    Any,
    /// 並び。他の引数と揃える。
    Line,
    /// 正方の行列。
    Square,
    /// 行列。
    Grid,
    /// 長さの決まった並び。
    Exact(u8),
}

/// 引数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Slot {
    /// 渡す数。
    In(Scalars, Form),
    /// 元の型を変えずに渡す数。
    Same(Scalars, Form),
    /// 揃えた後の元の型がこれになる数。
    Mixed(Scalars, Form),
    /// 受け取る数と、その名前。
    Out(Scalars, Form, &'static str),
    /// 物。
    Object(Class),
    /// 物の要素。
    Element,
    /// 文字列。
    Text,
    /// 何でも、いくつでも。
    Rest,
}

/// 答えの型の決まり。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Answer {
    /// 無い。
    Void,
    /// `asuint`。2つに分けて受け取るなら無い。
    Bits,
    /// 引数と同じ。
    Like,
    /// 引数と同じ形の、決まった元の型。
    To(Scalar),
    /// 同じだが、1つの数で済めば1つの数。
    Flat(Scalar),
    /// 引数の元の型の、1つの数。
    Single,
    /// 引数の元の型の、決まった長さの並び。
    Wide(u8),
    /// 決まった型。
    Fixed(Scalar, Shape),
    /// 行と列を入れ替えた型。
    Flip,
    /// 行列の積。
    Product,
    /// 物の要素。
    Element,
    /// 物の要素の元の型の、4つの並び。
    Four,
}

/// 組み込み関数かメソッド。
#[derive(Clone, Copy, Debug)]
pub(super) struct Entry {
    /// 名前。
    pub(super) name: &'static str,
    /// 答え。
    pub(super) answer: Answer,
    /// 引数の並び。
    pub(super) overloads: &'static [&'static [Slot]],
}

/// 揃えた引数の型。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Match {
    /// 元の型。
    pub(super) scalar: Scalar,
    /// 形。
    pub(super) shape: Shape,
}

impl Scalars {
    /// `own` を渡せる元の型。
    ///
    /// # 契約
    /// - 拒む: 当てはまるものが無ければ `None`
    /// - 後: `own` を渡せる元の型 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(Self, Scalar) -> Option<Scalar>)]
    fn admit(self, own: Scalar) -> Option<Scalar> {
        if self.0.contains(&own) { Some(own) } else { self.0.first().copied() }
    }
}

impl Slot {
    /// 数の引数の、元の型と形。
    ///
    /// # 契約
    /// - 拒む: 当てはまるものが無ければ `None`
    /// - 後: 数の引数の、元の型と形 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(Self) -> Option<(Scalars, Form)>)]
    const fn numeric(self) -> Option<(Scalars, Form)> {
        match self {
            Self::In(scalars, form) | Self::Same(scalars, form) | Self::Mixed(scalars, form) | Self::Out(scalars, form, _) => {
                Some((scalars, form))
            }
            Self::Element | Self::Object(_) | Self::Text | Self::Rest => None,
        }
    }

    /// この引数に渡す値の型。数でなければ無い。
    ///
    /// # 契約
    /// - 拒む: 数でなければ `None`
    /// - 後: この引数に渡す値の型 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(Self, Match, Option<Scalar>) -> Option<Type>)]
    pub(super) fn wanted(self, found: Match, own: Option<Scalar>) -> Option<Type> {
        let (scalars, form) = self.numeric()?;
        let scalar = match scalars.0 {
            [single] => *single,
            _ if scalars == WHOLE || scalars == WORD => scalars.admit(own?)?,
            _ => scalars.admit(found.scalar)?,
        };
        let shape = match form {
            Form::One | Form::Loose => Shape::One,
            Form::Exact(count) => Shape::Vector(count),
            Form::Any | Form::Line | Form::Square | Form::Grid => found.shape,
        };
        Some(Type::number(scalar, shape))
    }
}

/// 形の種類。
///
/// # 契約
/// - 後: 形の種類 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
#[flux_rs::spec(fn(Shape) -> bool)]
const fn grid(shape: Shape) -> bool {
    matches!(shape, Shape::Matrix(..))
}

/// 2つの引数の形を揃える。
///
/// # 契約
/// - 拒む: 当てはまるものが無ければ `None`
/// - 後: 2つの引数の形を揃える @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
#[flux_rs::spec(fn(Shape, Shape) -> Option<Shape>)]
fn meet(left: Shape, right: Shape) -> Option<Shape> {
    Some(match (left, right) {
        (Shape::One, other) | (other, Shape::One) => other,
        (Shape::Vector(own), Shape::Vector(other)) => Shape::Vector(own.min(other)),
        (Shape::Matrix(rows, columns), Shape::Matrix(own, across)) => Shape::Matrix(rows.min(own), columns.min(across)),
        (Shape::Vector(_), Shape::Matrix(..)) | (Shape::Matrix(..), Shape::Vector(_)) => return None,
    })
}

/// 形 `own` を `form` に渡せるか。
///
/// # 契約
/// - 後: 形 `own` を `form` に渡せるなら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
#[flux_rs::spec(fn(Shape, Form) -> bool)]
const fn passes(own: Shape, form: Form) -> bool {
    match form {
        Form::Any => true,
        Form::One => matches!(own, Shape::One),
        Form::Loose | Form::Line => !grid(own),
        Form::Square | Form::Grid => !matches!(own, Shape::Vector(_)),
        Form::Exact(count) => match own {
            Shape::One => true,
            Shape::Vector(wide) => wide >= count,
            Shape::Matrix(..) => false,
        },
    }
}

/// 引数の型 `given` を `slots` に合わせる。
///
/// # 契約
/// - 拒む: 当てはまるものが無ければ `None`
/// - 後: 引数の型 `given` を `slots` に合わせる @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
#[flux_rs::spec(fn(&[Slot], Option<&Type>, &[(&Type, bool)]) -> Option<Match>)]
pub(super) fn matches(slots: &[Slot], element: Option<&Type>, given: &[(&Type, bool)]) -> Option<Match> {
    let open = matches!(slots.last(), Some(Slot::Rest));
    let fixed = if open { slots.len().checked_sub(1)? } else { slots.len() };
    if given.len() < fixed || (!open && given.len() != fixed) {
        return None;
    }
    let mut scalar: Option<Scalar> = None;
    let mut shape = Shape::One;
    let (mut line, mut square, mut plain) = (false, false, false);
    let mut allowed: Option<Scalars> = None;
    let mut strict: Option<Scalars> = None;
    for (slot, (kind, loose)) in slots.iter().take(fixed).zip(given) {
        let (scalars, form) = match slot {
            Slot::Object(class) => {
                if kind.as_object().is_some_and(|object| object.class.accepts(*class)) {
                    continue;
                }
                return None;
            }
            Slot::Text | Slot::Rest => {
                if matches!(kind.kind, crate::kinds::Kind::Text) {
                    continue;
                }
                return None;
            }
            Slot::Same(scalars, form) => {
                let own = kind.as_number()?.scalar;
                let whole = *loose && !own.floating() && scalars.0.iter().any(|one| !one.floating());
                if !whole && !scalars.0.contains(&own) {
                    return None;
                }
                (*scalars, *form)
            }
            Slot::Mixed(scalars, form) => {
                strict = Some(*scalars);
                (*scalars, *form)
            }
            Slot::Element => {
                if matches!(shapes::convert(kind, element?), Fit::Fits { .. }) {
                    continue;
                }
                return None;
            }
            Slot::Out(..) if kind.constant => return None,
            Slot::In(scalars, form) | Slot::Out(scalars, form, _) => (*scalars, *form),
        };
        let own = kind.as_number()?;
        if !passes(own.shape, form) {
            return None;
        }
        if matches!(form, Form::Any | Form::Line | Form::Square | Form::Grid) {
            shape = meet(shape, own.shape)?;
        }
        line |= form == Form::Line;
        square |= form == Form::Square;
        if (scalars.0.len() > 1 || strict.is_some()) && allowed.is_none_or(|all| all == scalars) {
            plain |= own.scalar == Scalar::Bool;
            allowed = Some(scalars);
            let next = (own.scalar != Scalar::Bool).then_some(own.scalar);
            scalar = match (scalar, next) {
                (Some(known), Some(next)) => Some(shapes::blend(known, next)),
                (known, next) => known.or(next),
            };
        }
    }
    if line && shape == Shape::One {
        shape = Shape::Vector(1);
    }
    if square && let Shape::Matrix(rows, columns) = shape {
        let side = rows.min(columns);
        shape = Shape::Matrix(side, side);
    }
    if strict.is_some_and(|all| scalar.is_none_or(|own| !all.0.contains(&own))) {
        return None;
    }
    let scalar = match scalar {
        Some(Scalar::Half) if plain => Scalar::Float,
        Some(own) => allowed.and_then(|all| all.admit(own)).absent(Absent::Declined, own),
        None => Scalar::Float,
    };
    Some(Match { scalar, shape })
}

impl Form {
    /// 誤りの文での書き方。
    ///
    /// # 契約
    /// - 拒む: 当てはまるものが無ければ `None`
    /// - 後: 誤りの文での書き方 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(Self) -> Option<&str>)]
    const fn suffix(self) -> Option<&'static str> {
        match self {
            Self::One | Self::Loose | Self::Any => Some(""),
            Self::Line => Some("M"),
            Self::Square => Some("NxN"),
            Self::Grid => Some("NxM"),
            Self::Exact(_) => None,
        }
    }
}

impl Display for Slot {
    /// 誤りの文での書き方。
    ///
    /// # 契約
    /// - 拒む: 読めない形なら `Err`
    /// - 後: 誤りの文での書き方 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: out
    /// - 失敗: 変えうる out — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&Self, &mut Formatter) -> fmt::Result)]
    fn fmt(&self, out: &mut Formatter<'_>) -> fmt::Result {
        let (scalars, form) = match self {
            Self::Object(class) => return out.write_str(class.name()),
            Self::Text => return out.write_str("string"),
            Self::Rest | Self::Element => return out.write_str("<unknown>"),
            Self::In(scalars, form) | Self::Same(scalars, form) | Self::Mixed(scalars, form) => (scalars, form),
            Self::Out(scalars, form, _) => {
                out.write_str("out ")?;
                (scalars, form)
            }
        };
        for (index, scalar) in scalars.0.iter().enumerate() {
            if index > 0 {
                out.write_str("|")?;
            }
            out.write_str(scalar.name())?;
            match (form.suffix(), form) {
                (None, Form::Exact(count)) => write!(out, "{count}")?,
                (suffix, _) => out.write_str(suffix.absent_default(Absent::Omitted))?,
            }
        }
        if let Self::Out(_, _, name) = self { write!(out, " {name}") } else { Ok(()) }
    }
}

/// `mul` の、行列の大きさを名前で書いた引数の並び。
const PRODUCTS: [(&str, &str); 9] =
    [("", ""), ("", "K"), ("", "LxK"), ("M", ""), ("M", "M"), ("M", "MxK"), ("NxM", ""), ("NxM", "M"), ("NxM", "MxK")];

impl Entry {
    /// 誤りの文に並べる、引数の書き方。
    ///
    /// # 契約
    /// - 後: 誤りの文に並べる、引数の書き方 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&Self) -> Vec<String>)]
    pub(super) fn listed(&self) -> Vec<String> {
        if self.answer == Answer::Product {
            let side = |suffix: &str| ALL.0.iter().map(|scalar| format!("{}{suffix}", scalar.name())).collect::<Vec<_>>().join("|");
            return PRODUCTS.iter().map(|(left, right)| format!("{}({}, {})", self.name, side(left), side(right))).collect();
        }
        let one = |slots: &&[Slot]| slots.iter().map(ToString::to_string).collect::<Vec<_>>().join(", ");
        self.overloads.iter().map(|slots| format!("{}({})", self.name, one(slots))).collect()
    }
}
