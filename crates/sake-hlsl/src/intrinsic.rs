//! 組み込み関数とメソッドの呼び出し。

use sake_num::{Absent, OrAbsent as _};
use sake_shader::preprocess::Place;
use crate::kinds::{Kind, Label, Scalar, Shape, Type};
use crate::overload::{self, Answer, Entry, Match, Slot};
use crate::shapes::{self, Fit};
use crate::tree::{Expr, Node};
use crate::{Compiler, Maybe, table};

/// 要素の型を書かれなかったテクスチャの要素。
///
/// # 契約
/// - 後: 要素の型を書かれなかったテクスチャの要素 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
#[flux_rs::spec(fn(&Expr) -> Type)]
fn element(object: &Expr) -> Type {
    let own = object.kind.as_object().and_then(|own| own.element.clone());
    own.absent_with(Absent::Omitted, || Type::number(Scalar::Float, Shape::Vector(4)))
}

/// 答えの型。
///
/// # 契約
/// - 後: 答えの型 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
#[flux_rs::spec(fn(&Entry, Match, &[Expr], Option<&Expr>) -> Type)]
fn answer(entry: &Entry, found: Match, arguments: &[Expr], object: Option<&Expr>) -> Type {
    let kind = match entry.answer {
        Answer::Void => return Kind::Void.into(),
        Answer::Bits if arguments.len() > 1 => return Kind::Void.into(),
        Answer::Bits => Type::number(Scalar::Uint, found.shape),
        Answer::Like | Answer::Product => Type::number(found.scalar, found.shape),
        Answer::To(scalar) => Type::number(scalar, found.shape),
        Answer::Flat(scalar) => Type::number(scalar, if shapes::single(found.shape) { Shape::One } else { found.shape }),
        Answer::Single => Type::number(found.scalar, Shape::One),
        Answer::Wide(count) => Type::number(found.scalar, Shape::Vector(count)),
        Answer::Fixed(scalar, shape) => Type::number(scalar, shape),
        Answer::Flip => Type::number(
            found.scalar,
            match found.shape {
                Shape::Matrix(rows, columns) => Shape::Matrix(columns, rows),
                Shape::One | Shape::Vector(_) => Shape::Vector(1),
            },
        ),
        Answer::Element => object.map(element).absent_with(Absent::Omitted, || Kind::Void.into()),
        Answer::Four => {
            let scalar = object.map(element).and_then(|own| own.as_number()).map(|own| own.scalar).absent(Absent::Omitted, Scalar::Float);
            Type::number(scalar, Shape::Vector(4))
        }
    };
    let constant = !matches!(entry.answer, Answer::Element);
    Type { uniform: false, label: Label::Own, constant, ..kind }
}

impl Compiler {
    /// 組み込み関数 `entry` の呼び出し。
    ///
    /// # 契約
    /// - 後: 組み込み関数 `entry` の呼び出し @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self, &Entry, Vec<Maybe>, Place) -> Maybe)]
    pub(super) fn intrinsic(&mut self, entry: &'static Entry, arguments: Vec<Maybe>, place: Place) -> Maybe {
        let count = arguments.len();
        let given: Option<Vec<Expr>> = arguments.into_iter().collect();
        let Some(given) = given else {
            self.unmatched(entry, None, count, place);
            return None;
        };
        if entry.answer == Answer::Product
            && let [left, right] = given.as_slice()
            && let (Some(left), Some(right)) = (left.kind.as_number(), right.kind.as_number())
        {
            let mut own = given.into_iter();
            return self.product((own.next()?, left.scalar), (own.next()?, right.scalar), place);
        }
        self.chosen(entry, None, given, place)
    }

    /// `object.name(…)`
    ///
    /// # 契約
    /// - 後: 物の種類の持つメソッドの呼び出しの式。無い名前なら誤りを書いて無い @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self, Maybe, &[u8], Vec<Maybe>, Place) -> Maybe)]
    pub(super) fn method(&mut self, object: Maybe, name: &[u8], arguments: Vec<Maybe>, place: Place) -> Maybe {
        let object = object?;
        let Some(class) = object.kind.as_object().map(|own| own.class) else {
            if object.kind.as_struct().is_some() {
                return self.send(object, name, arguments, place);
            }
            self.wrong(place, "X3087", &[object.kind.to_string().as_bytes(), b" object does not have methods"]);
            return None;
        };
        let text = Type { constant: false, uniform: false, label: Label::Own, kind: object.kind.kind.clone() }.to_string();
        if !table::active(class) {
            self.wrong(place, "X3087", &[text.as_bytes(), b" object does not have methods"]);
            return None;
        }
        let Some(entry) = table::method(class, name) else {
            self.wrong(place, "X3088", &[text.as_bytes(), b" object does not have method '", name, b"'"]);
            return None;
        };
        let count = arguments.len();
        let given: Option<Vec<Expr>> = arguments.into_iter().collect();
        let Some(given) = given else {
            self.unmatched(entry, Some(&object), count, place);
            return None;
        };
        self.chosen(entry, Some(object), given, place)
    }

    /// 引数に合う並びを選んで呼び出す。
    ///
    /// # 契約
    /// - 後: 引数に合う並びを選んで呼び出す @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self, &Entry, Option<Expr>, Vec<Expr>, Place) -> Maybe)]
    fn chosen(&mut self, entry: &'static Entry, object: Option<Expr>, given: Vec<Expr>, place: Place) -> Maybe {
        let kinds: Vec<(&Type, bool)> = given.iter().map(|own| (&own.kind, own.loose())).collect();
        if object.is_some() && kinds.len() > 9 {
            let text = format!("': intrinsic methods are limited to no more than 9 parameters ({} given)", kinds.len());
            self.wrong(place, "X3013", &[b"'", entry.name.as_bytes(), text.as_bytes()]);
            return None;
        }
        let part = object.as_ref().map(element);
        let picked = entry.overloads.iter().find_map(|slots| overload::matches(slots, part.as_ref(), &kinds).map(|found| (*slots, found)));
        let Some((slots, found)) = picked else {
            self.unmatched(entry, object.as_ref(), given.len(), place);
            return None;
        };
        let kind = answer(entry, found, &given, object.as_ref());
        let mut passed = Vec::new();
        for (index, own) in given.into_iter().enumerate() {
            let slot = slots.get(index).copied().absent(Absent::PastEnd, Slot::Rest);
            let scalar = own.kind.as_number().map(|number| number.scalar);
            let wanted = if slot == Slot::Element { part.clone() } else { slot.wanted(found, scalar) };
            let steady = own.kind.constant || own.kind.uniform || own.written();
            if steady && matches!(slot, Slot::Out(..)) && matches!(entry.name, "modf" | "frexp") {
                if let Some(wanted) = &wanted {
                    self.reaches(&own, wanted, &[b"'", entry.name.as_bytes(), b"': "].concat(), place)?;
                }
                self.unmatched(entry, object.as_ref(), slots.len(), place);
                return None;
            }
            passed.push(match (slot, wanted) {
                (Slot::Out(..), Some(wanted)) => self.received(own, &wanted, place, entry.name.as_bytes())?,
                (_, Some(wanted)) => self.implicit(own, &wanted, place, Some(entry.name.as_bytes()))?,
                (_, None) => own,
            });
        }
        let node = match object {
            Some(own) => Node::Method(Box::new(own), entry.name, passed),
            None => Node::Intrinsic(entry.name, passed),
        };
        Some(Expr { node, kind, place })
    }

    /// 合う並びが無いと書く。
    ///
    /// # 契約
    /// - 後: 合う並びが無いと書く @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self, &Entry, Option<&Expr>, usize, Place) -> ())]
    fn unmatched(&mut self, entry: &Entry, object: Option<&Expr>, count: usize, place: Place) {
        let word = if object.is_some() { "method" } else { "function" };
        let text = format!("'{}': no matching {count} parameter intrinsic {word}", entry.name);
        self.wrong(place, "X3013", &[text.as_bytes()]);
        self.wrong(place, "X3013", &[format!("Possible intrinsic {word}s are:").as_bytes()]);
        let owner = object.map(|own| {
            format!("{}.", Type { constant: false, uniform: false, label: Label::Own, kind: own.kind.kind.clone() })
        }).absent_with(Absent::Omitted, String::new);
        for line in entry.listed() {
            self.wrong(place, "X3013", &[format!("    {owner}{line}").as_bytes()]);
        }
    }

    /// 型 `wanted` の答えを `own` に入れられる型か調べる。
    ///
    /// # 契約
    /// - 拒む: 当てはまるものが無ければ `None`
    /// - 後: 型 `wanted` の答えを `own` に入れられる型か調べる @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self, &Expr, &Type, &[u8], Place) -> Option<()>)]
    fn reaches(&mut self, own: &Expr, wanted: &Type, head: &[u8], place: Place) -> Option<()> {
        let fits = match (own.kind.as_number(), wanted.as_number()) {
            (Some(own), Some(wanted)) => own.shape.flat() == wanted.shape.flat() || (shapes::single(own.shape) && shapes::single(wanted.shape)),
            (_, _) => own.kind == *wanted,
        };
        if !fits {
            let way = match shapes::convert(wanted, &own.kind) {
                Fit::Fits { .. } | Fit::Explicit => "cannot convert",
                Fit::Never => "cannot implicitly convert",
            };
            let text = format!("{way} output parameter from '{wanted}' to '{}'", own.kind);
            self.wrong(place, "X3017", &[head, text.as_bytes()]);
            return None;
        }
        Some(())
    }

    /// 答えを受け取る引数。型 `wanted` の値を `own` に入れられるか調べる。
    ///
    /// # 契約
    /// - 後: 答えを受け取る引数。型 `wanted` の値を `own` に入れられるか調べる @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self, Expr, &Type, Place, &[u8]) -> Maybe)]
    pub(super) fn received(&mut self, own: Expr, wanted: &Type, place: Place, owner: &[u8]) -> Maybe {
        let head = [b"'", owner, b"': "].concat();
        self.reaches(&own, wanted, &head, place)?;
        if own.kind.constant || own.kind.uniform || own.written() {
            let text: &[u8] = if own.kind.uniform {
                b"out parameters require l-value arguments (given argument is implicitly const, such as a global)"
            } else if own.written() {
                b"l-value specifies const object"
            } else {
                b"out parameters require l-value arguments"
            };
            self.wrong(place, "X3025", &[text]);
            return None;
        }
        if let (Some(target), Some(from)) = (own.kind.as_number(), wanted.as_number())
            && shapes::loses(from.scalar, target.scalar)
        {
            self.warn(place, "X3205", &[&head, b"conversion from larger type to smaller, possible loss of data"]);
        }
        Some(own)
    }

    /// `mul`
    ///
    /// # 契約
    /// - 後: 左と右の形 (数・ベクトル・行列) で決まる形の `mul` の式。大きさが合わなければ誤りを書いて無い @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self, (Expr, Scalar), (Expr, Scalar), Place) -> Maybe)]
    fn product(&mut self, left: (Expr, Scalar), right: (Expr, Scalar), place: Place) -> Maybe {
        let shape = |own: &Expr| own.kind.as_number().map(|number| number.shape).absent(Absent::Omitted, Shape::One);
        let (first, second) = (shape(&left.0), shape(&right.0));
        let (one, other, result) = match (first, second) {
            (Shape::One, own) => (Shape::One, own, own),
            (own, Shape::One) => (own, Shape::One, own),
            (Shape::Vector(own), Shape::Vector(other)) => {
                let inner = Shape::Vector(own.min(other));
                (inner, inner, Shape::One)
            }
            (Shape::Vector(own), Shape::Matrix(rows, columns)) => {
                let inner = own.min(rows);
                (Shape::Vector(inner), Shape::Matrix(inner, columns), Shape::Vector(columns))
            }
            (Shape::Matrix(rows, columns), Shape::Vector(own)) => {
                let inner = own.min(columns);
                (Shape::Matrix(rows, inner), Shape::Vector(inner), Shape::Vector(rows))
            }
            (Shape::Matrix(rows, columns), Shape::Matrix(own, across)) => {
                let inner = columns.min(own);
                (Shape::Matrix(rows, inner), Shape::Matrix(inner, across), Shape::Matrix(rows, across))
            }
        };
        let scalar = match (left.1, right.1) {
            (Scalar::Bool, Scalar::Bool) => Scalar::Float,
            (Scalar::Bool, own) | (own, Scalar::Bool) => own,
            (own, other) => shapes::blend(own, other),
        };
        let mixed = scalar == Scalar::Half && left.1 != right.1;
        let scalar = if mixed { Scalar::Float } else { scalar };
        let owner = Some(&b"mul"[..]);
        let left = self.implicit(left.0, &Type::number(scalar, one), place, owner)?;
        let right = self.implicit(right.0, &Type::number(scalar, other), place, owner)?;
        let kind = Type::number(scalar, result).constant();
        Some(Expr { node: Node::Intrinsic("mul", vec![left, right]), kind, place })
    }
}
