//! 代入と選び。
use super::*;

impl Compiler {
    /// 数の型 `own` と `other` を揃える型。
    ///
    /// # 契約
    /// - 拒む: 当てはまるものが無ければ `None`
    /// - 後: 数の型 `own` と `other` を揃える型 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    #[flux_rs::spec(fn(&mut Self, Binary, Number, Number, (bool, bool), Place) -> Option<(Scalar, Shape)>)]
    pub(super) fn blended(&mut self, operator: Binary, own: Number, other: Number, loose: (bool, bool), place: Place) -> Option<(Scalar, Shape)> {
        if operator.integral() && (own.scalar.floating() || other.scalar.floating()) {
            self.wrong(place, "X3082", &[b"int or unsigned int type required"]);
            return None;
        }
        let Some((shape, cut)) = shapes::common(own.shape, other.shape) else {
            self.wrong(place, "X3020", &[b"type mismatch"]);
            return None;
        };
        if operator.logical()
            && let (Shape::Matrix(rows, columns), Shape::Matrix(others, across)) = (own.shape, other.shape)
            && (rows == 1) != (others == 1)
            && columns.max(rows) > 1
            && across.max(others) > 1
        {
            self.wrong(place, "X3020", &[b"couldn't cast expression to boolean for logical operator"]);
            return None;
        }
        if cut {
            self.warn(place, "X3206", &[b"implicit truncation of vector type"]);
        }
        if operator.logical() {
            return Some((Scalar::Bool, if shapes::single(shape) { Shape::One } else { shape }));
        }
        let bare = shapes::single(shape);
        let literal = loose.0 || loose.1;
        let shape = if bare && (operator.compares() || (literal && own.scalar != other.scalar)) { Shape::One } else { shape };
        let first = if own.scalar == Scalar::Bool && !operator.compares() { Scalar::Int } else { own.scalar };
        let scalar = match loose {
            (_, _) if operator.shifts() => first,
            (true, false) => shapes::adapt(own.scalar, other.scalar),
            (false, true) => shapes::adapt(other.scalar, own.scalar),
            (_, _) => shapes::blend(first, other.scalar),
        };
        if operator.compares() && !literal && own.scalar.unsigned() != other.scalar.unsigned() {
            self.warn(place, "X3203", &[b"signed/unsigned mismatch, unsigned assumed"]);
        }
        if !literal && (shapes::loses(first, scalar) || shapes::loses(other.scalar, scalar)) {
            self.warn(place, "X3205", &[b"conversion from larger type to smaller, possible loss of data"]);
        }
        Some((scalar, shape))
    }

    /// 読点の式。
    ///
    /// # 契約
    /// - 後: 読点の式 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, Maybe, Maybe) -> Maybe)]
    pub(crate) fn comma(&mut self, left: Maybe, right: Maybe) -> Maybe {
        let (left, right) = (left?, right?);
        let place = span(left.place, right.place);
        if !Self::acts(&left.node) {
            self.warn(place, "X3081", &[b"comma expression used where a vector constructor may have been intended"]);
        }
        let kind = right.kind.clone().constant();
        if left.written() && right.written() {
            return Some(Expr { kind, place, ..right });
        }
        Some(Expr { node: Node::Comma(Box::new(left), Box::new(right)), kind, place })
    }

    /// 値の他に働きのある式か。
    ///
    /// # 契約
    /// - 後: 値の他に働きのある式なら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Node) -> bool)]
    pub(super) const fn acts(node: &Node) -> bool {
        matches!(
            node,
            Node::Step { .. }
                | Node::Assign(..)
                | Node::Modify(..)
                | Node::Call(..)
                | Node::Send(..)
                | Node::Method(..)
                | Node::Intrinsic(..)
                | Node::Comma(..)
        )
    }

    /// 代入。
    ///
    /// # 契約
    /// - 後: 右の値を左の型に変えて書く式。書き換えられない式なら誤りを書いて無い @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, Maybe, Maybe) -> Maybe)]
    pub(crate) fn assign(&mut self, left: Maybe, right: Maybe) -> Maybe {
        let (left, right) = (left?, right?);
        let place = span(left.place, right.place);
        if !self.writable(&left, place) {
            return None;
        }
        let kind = left.kind.clone();
        let right = self.implicit(right, &kind, place, None)?;
        Some(Expr { node: Node::Assign(Box::new(left), Box::new(right)), kind, place })
    }

    /// 演算して代入。
    ///
    /// # 契約
    /// - 後: 演算して代入 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, Binary, Maybe, Maybe) -> Maybe)]
    pub(crate) fn modify(&mut self, operator: Binary, left: Maybe, right: Maybe) -> Maybe {
        let (left, right) = (left?, right?);
        let place = span(left.place, right.place);
        if !self.writable(&left, place) {
            return None;
        }
        let (Some(own), Some(other)) = (left.kind.as_number(), right.kind.as_number()) else {
            self.wrong(place, "X3022", &[b"scalar, vector, or matrix expected"]);
            return None;
        };
        if operator.integral() && (own.scalar.floating() || other.scalar.floating()) {
            self.wrong(place, "X3082", &[b"int or unsigned int type required"]);
            return None;
        }
        if own.scalar == Scalar::Bool {
            self.wrong(place, "X3020", &[b"operator cannot be used with a bool lvalue"]);
            return None;
        }
        let Some((shape, cut)) = shapes::common(own.shape, other.shape) else {
            self.wrong(place, "X3020", &[b"type mismatch"]);
            return None;
        };
        if cut {
            self.warn(place, "X3206", &[b"implicit truncation of vector type"]);
        }
        let scalar = if operator.shifts() { own.scalar } else { shapes::blend(own.scalar, other.scalar) };
        let fit = shapes::fit(shape, own.shape);
        if fit == (Fit::Fits { cut: true }) {
            self.warn(place, "X3206", &[b"implicit truncation of vector type"]);
        }
        if let Fit::Explicit | Fit::Never = fit {
            self.unfit(&Type::number(scalar, shape).constant(), &left.kind, false, place, None);
            return None;
        }
        if shapes::loses(own.scalar, scalar) || shapes::loses(other.scalar, scalar) || shapes::loses(scalar, own.scalar) {
            self.warn(place, "X3205", &[b"conversion from larger type to smaller, possible loss of data"]);
        }
        let kind = left.kind.clone();
        let right = Self::shaped(right, scalar, shape);
        Some(Expr { node: Node::Modify(operator, Box::new(left), Box::new(right), Type::number(scalar, shape)), kind, place })
    }

    /// `? :`
    ///
    /// # 契約
    /// - 後: 二つの値を共通の型に揃え、条件で選ぶ式。揃えられなければ誤りを書いて無い @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, Maybe, Maybe, Maybe) -> Maybe)]
    pub(crate) fn choose(&mut self, choice: Maybe, left: Maybe, right: Maybe) -> Maybe {
        let (choice, left, right) = (choice?, left?, right?);
        let place = span(choice.place, right.place);
        let Some(test) = choice.kind.as_number() else {
            let text: &[u8] = match choice.kind.innermost().kind {
                Kind::Number(_) | Kind::Struct(_) => b"type mismatch between conditional values",
                Kind::Void | Kind::Null | Kind::Text | Kind::Object(_) | Kind::Array(..) => b"conditional must be numeric",
            };
            self.wrong(place, "X3020", &[text]);
            return None;
        };
        let (Some(own), Some(other)) = (left.kind.as_number(), right.kind.as_number()) else {
            if left.kind == right.kind && left.kind.as_object().is_some() && shapes::single(test.shape) {
                let kind = Type { uniform: false, ..left.kind.clone() }.constant();
                let parts = (Box::new(Self::truth(choice)), Box::new(left), Box::new(right));
                return Some(Expr { node: Node::Choose(parts.0, parts.1, parts.2), kind, place });
            }
            self.wrong(place, "X3020", &[b"type mismatch between conditional values"]);
            return None;
        };
        let Some((shape, cut)) = shapes::common(own.shape, other.shape) else {
            self.wrong(place, "X3020", &[b"type mismatch between conditional values"]);
            return None;
        };
        let loose = (left.loose(), right.loose());
        let scalar = match loose {
            (true, false) => shapes::adapt(own.scalar, other.scalar),
            (false, true) => shapes::adapt(other.scalar, own.scalar),
            (_, _) => shapes::blend(own.scalar, other.scalar),
        };
        let wide = if shapes::single(test.shape) { shape } else { test.shape };
        if !shapes::covers(wide, shape) {
            self.wrong(place, "X3020", &[b"dimension of conditional does not match value"]);
            return None;
        }
        let short = matches!(shapes::fit(shape, wide), Fit::Explicit | Fit::Never);
        for (given, number) in [(&left, own), (&right, other)] {
            if short && let Fit::Explicit | Fit::Never = shapes::fit(number.shape, wide) {
                self.unfit(&given.kind, &Type::number(scalar, wide), false, place, None);
                return None;
            }
        }
        if cut {
            self.warn(place, "X3206", &[b"implicit truncation of vector type"]);
        }
        if !loose.0 && !loose.1 && (shapes::loses(own.scalar, scalar) || shapes::loses(other.scalar, scalar)) {
            self.warn(place, "X3205", &[b"conversion from larger type to smaller, possible loss of data"]);
        }
        let kind = answer(&left.kind, &right.kind, scalar, wide);
        let (left, right) = (Self::shaped(left, scalar, wide), Self::shaped(right, scalar, wide));
        let choice = Self::truth(choice);
        Some(Expr { node: Node::Choose(Box::new(choice), Box::new(left), Box::new(right)), kind, place })
    }
}
