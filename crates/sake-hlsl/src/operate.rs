//! 演算の型: 揃え方と、警告と、誤り。

use sake_num::{Absent, OrAbsent as _};
use sake_shader::preprocess::Place;
use crate::kinds::{Kind, Label, Number, Scalar, Shape, Type};
use crate::reader::span;
use crate::shapes::{self, Fit};
use crate::tree::{Binary, Expr, Node, Unary};
use crate::{Compiler, Maybe};
mod assigning;

/// 演算の答えの型。左右の型の印を継ぐ。
///
/// # 契約
/// - 後: 演算の答えの型。左右の型の印を継ぐ @test(sake::guests d3dcompile::the_default_host_matches_windows)
#[flux_rs::spec(fn(&Type, &Type, Scalar, Shape) -> Type)]
fn answer(left: &Type, right: &Type, scalar: Scalar, shape: Shape) -> Type {
    Type { uniform: left.uniform || right.uniform, ..Type::number(scalar, shape).constant() }
}

impl Compiler {
    /// 数の式を、元の型 `scalar` と形 `shape` にする。
    ///
    /// # 契約
    /// - 後: 数の式を、元の型 `scalar` と形 `shape` にする @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(Expr, Scalar, Shape) -> Expr)]
    pub(super) fn shaped(expr: Expr, scalar: Scalar, shape: Shape) -> Expr {
        let same = expr.kind.as_number().is_some_and(|own| own.scalar == scalar && own.shape == shape);
        if same {
            return expr;
        }
        let place = expr.place;
        Expr { node: Node::Convert(Box::new(expr)), kind: Type::number(scalar, shape), place }
    }

    /// 1つの数で済む型なら 0 と比べ、そうでなければ成分ごとに bool にする。
    ///
    /// # 契約
    /// - 後: 1つの数で済む型なら 0 と比べ、そうでなければ成分ごとに bool にする @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(Expr) -> Expr)]
    pub(super) fn truth(expr: Expr) -> Expr {
        let shape = expr.kind.as_number().map(|own| own.shape).absent(Absent::Omitted, Shape::One);
        Self::shaped(expr, Scalar::Bool, shape)
    }

    /// 頭に付く演算。
    ///
    /// # 契約
    /// - 後: 頭に付く演算 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, Unary, Maybe, Place) -> Maybe)]
    pub(super) fn single(&mut self, operator: Unary, inner: Maybe, place: Place) -> Maybe {
        let inner = inner?;
        let Some(own) = inner.kind.as_number() else {
            self.wrong(place, "X3022", &[b"scalar, vector, or matrix expected"]);
            return None;
        };
        let scalar = match operator {
            Unary::Not => Scalar::Bool,
            Unary::Plus | Unary::Minus | Unary::Invert if own.scalar == Scalar::Bool => Scalar::Int,
            Unary::Plus | Unary::Minus | Unary::Invert => own.scalar,
        };
        if operator == Unary::Invert && scalar.floating() {
            self.wrong(place, "X3082", &[b"int or unsigned int type required"]);
            return None;
        }
        if operator == Unary::Minus && scalar.unsigned() {
            self.warn(place, "X3092", &[b"unary negate of unsigned value is still unsigned"]);
        }
        let uniform = inner.kind.uniform && operator != Unary::Not;
        let kind = Type { uniform, ..Type::number(scalar, own.shape).constant() };
        Some(Expr { node: Node::Unary(operator, Box::new(Self::shaped(inner, scalar, own.shape))), kind, place })
    }

    /// 書き換えられるか。書き換えられなければ誤りを書く。
    ///
    /// # 契約
    /// - 後: 書き換えられるか。書き換えられなければ誤りを書く @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &Expr, Place) -> bool)]
    pub(super) fn writable(&mut self, target: &Expr, place: Place) -> bool {
        if target.kind.uniform {
            let text = b"global variables are implicitly constant, enable compatibility mode to allow modification";
            self.wrong(place, "X3025", &[text]);
            return false;
        }
        let literal = target.written();
        if target.kind.constant || literal {
            self.wrong(place, "X3025", &[b"l-value specifies const object"]);
            return false;
        }
        true
    }

    /// `++` と `--`。
    ///
    /// # 契約
    /// - 後: 1 を足すか引いて書き戻す式。書き換えられない式なら誤りを書いて無い @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, bool, bool, Maybe, Place) -> Maybe)]
    pub(super) fn step(&mut self, grow: bool, after: bool, inner: Maybe, place: Place) -> Maybe {
        let inner = inner?;
        if !self.writable(&inner, place) {
            return after.then_some(inner);
        }
        let Some(own) = inner.kind.as_number() else {
            self.broken = true;
            return None;
        };
        if own.scalar == Scalar::Bool {
            self.wrong(place, "X3020", &[b"operator cannot be used with a bool lvalue"]);
            return None;
        }
        let kind = if after { inner.kind.clone().constant() } else { inner.kind.clone() };
        Some(Expr { node: Node::Step { grow, after, target: Box::new(inner) }, kind, place })
    }

    /// 2つの式の演算。
    ///
    /// # 契約
    /// - 後: 2つの式の演算 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, Binary, Maybe, Maybe) -> Maybe)]
    pub(super) fn operate(&mut self, operator: Binary, left: Maybe, right: Maybe) -> Maybe {
        let (left, right) = (left?, right?);
        let place = span(left.place, right.place);
        let loose = (left.loose(), right.loose());
        let (scalar, shape) = self.agree(operator, &left.kind, &right.kind, loose, place)?;
        if operator.logical() {
            let (left, right) = (Self::shaped(Self::truth(left), Scalar::Bool, shape), Self::shaped(Self::truth(right), Scalar::Bool, shape));
            let kind = Type::number(Scalar::Bool, shape).constant();
            return Some(Expr { node: Node::Binary(operator, Box::new(left), Box::new(right)), kind, place });
        }
        let kind = if operator.compares() {
            Type::number(Scalar::Bool, shape).constant()
        } else {
            answer(&left.kind, &right.kind, scalar, shape)
        };
        if left.kind.as_object().is_some() {
            return Some(Expr { node: Node::Binary(operator, Box::new(left), Box::new(right)), kind, place });
        }
        let (left, right) = (Self::shaped(left, scalar, shape), Self::shaped(right, scalar, shape));
        Some(Expr { node: Node::Binary(operator, Box::new(left), Box::new(right)), kind, place })
    }

    /// 演算の左右を揃える型。
    ///
    /// # 契約
    /// - 拒む: 当てはまるものが無ければ `None`
    /// - 後: 演算の左右を揃える型 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    #[flux_rs::spec(fn(&mut Self, Binary, &Type, &Type, (bool, bool), Place) -> Option<(Scalar, Shape)>)]
    fn agree(&mut self, operator: Binary, left: &Type, right: &Type, loose: (bool, bool), place: Place) -> Option<(Scalar, Shape)> {
        let (Some(own), Some(other)) = (left.as_number(), right.as_number()) else {
            if matches!(operator, Binary::Same | Binary::Differ) {
                if (left.as_object().is_some() || matches!(left.kind, Kind::Text)) && left == right {
                    return Some((Scalar::Bool, Shape::One));
                }
                self.wrong(place, "X3020", &[b"type mismatch"]);
            } else {
                self.wrong(place, "X3022", &[b"scalar, vector, or matrix expected"]);
            }
            return None;
        };
        self.blended(operator, own, other, loose, place)
    }

    /// 書かれた変換。
    ///
    /// # 契約
    /// - 後: 書かれた変換 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, Expr, &Type, Place) -> Maybe)]
    pub(super) fn convert_to(&mut self, inner: Expr, wanted: &Type, place: Place) -> Maybe {
        if shapes::convert(&inner.kind, wanted) == Fit::Never {
            self.unfit(&inner.kind, wanted, true, place, None);
            return None;
        }
        let constant = inner.kind.constant || inner.written();
        let kind = Type { constant, uniform: inner.kind.uniform, label: Label::Own, kind: wanted.kind.clone() };
        Some(Expr { node: Node::Convert(Box::new(inner)), kind, place })
    }

    /// 書かれない変換。`owner` は誤りの文の頭に付く名前。
    ///
    /// # 契約
    /// - 後: 書かれない変換。`owner` は誤りの文の頭に付く名前 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, Expr, &Type, Place, Option<&[u8]>) -> Maybe)]
    pub(super) fn implicit(&mut self, inner: Expr, wanted: &Type, place: Place, owner: Option<&[u8]>) -> Maybe {
        match shapes::convert(&inner.kind, wanted) {
            Fit::Fits { cut } => {
                let head = owner.map(|name| [b"'", name, b"': "].concat()).absent_with(Absent::Omitted, Vec::new);
                let (own, target) = (inner.kind.as_number(), wanted.as_number());
                if let (Some(own), Some(target)) = (own, target)
                    && shapes::loses(own.scalar, target.scalar)
                {
                    self.warn(place, "X3205", &[&head, b"conversion from larger type to smaller, possible loss of data"]);
                }
                if cut {
                    self.warn(place, "X3206", &[&head, b"implicit truncation of vector type"]);
                }
                if inner.kind == *wanted {
                    return Some(inner);
                }
                let kind = Type { constant: false, uniform: false, label: Label::Own, kind: wanted.kind.clone() };
                let at = inner.place;
                Some(Expr { node: Node::Convert(Box::new(inner)), kind, place: at })
            }
            Fit::Explicit | Fit::Never => {
                self.unfit(&inner.kind, wanted, false, place, owner);
                None
            }
        }
    }

    /// 変えられないと書く。
    ///
    /// # 契約
    /// - 後: 変えられないと書く @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &Type, &Type, bool, Place, Option<&[u8]>) -> ())]
    pub(super) fn unfit(&mut self, from: &Type, to: &Type, cast: bool, place: Place, owner: Option<&[u8]>) {
        let head = owner.map(|name| [b"'", name, b"': "].concat()).absent_with(Absent::Omitted, Vec::new);
        let hopeful = cast || matches!(from.kind, Kind::Void) || shapes::convert(from, to) == Fit::Explicit;
        let way = if hopeful { "cannot convert" } else { "cannot implicitly convert" };
        self.wrong(place, "X3017", &[&head, format!("{way} from '{from}' to '{to}'").as_bytes()]);
    }
}
