//! 書かれた値だけで決まる式の値。

use crate::Compiler;
use crate::kinds::Scalar;
use crate::tree::{Binary, Expr, Initial, Node, Unary, Value};
use crate::usage::Word;

/// 値を元の型 `scalar` にする。
///
/// # 契約
/// - 後: 値を元の型 `scalar` にする @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
#[flux_rs::spec(fn(Value, Scalar) -> Value)]
pub(super) fn cast(value: Value, scalar: Scalar) -> Value {
    let real = match value {
        Value::Bool(own) => f64::from(u8::from(own)),
        Value::Int(own) => f64::from(own),
        Value::Uint(own) => f64::from(own),
        Value::Real(own) => own,
    };
    match scalar {
        Scalar::Bool => Value::Bool(real != 0.0),
        Scalar::Int | Scalar::Min16Int | Scalar::Min12Int => match value {
            Value::Uint(own) => Value::Int(own.cast_signed()),
            Value::Bool(_) | Value::Int(_) | Value::Real(_) => Value::Int(crate::numbers::truncate(real)),
        },
        Scalar::Uint | Scalar::Min16Uint => match value {
            Value::Int(own) => Value::Uint(own.cast_unsigned()),
            Value::Bool(_) | Value::Uint(_) | Value::Real(_) => Value::Uint(crate::numbers::truncate_unsigned(real)),
        },
        Scalar::Half | Scalar::Float | Scalar::Min16Float | Scalar::Min10Float | Scalar::Double => Value::Real(real),
    }
}

/// 整数の演算。
///
/// # 契約
/// - 拒む: 当てはまるものが無ければ `None`
/// - 後: 整数の演算 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
#[flux_rs::spec(fn(Binary, i64, i64) -> Option<i64>)]
fn whole(operator: Binary, left: i64, right: i64) -> Option<i64> {
    Some(match operator {
        Binary::Multiply => left.checked_mul(right)?,
        Binary::Divide => left.checked_div(right)?,
        Binary::Modulo => left.checked_rem(right)?,
        Binary::Add => left.checked_add(right)?,
        Binary::Subtract => left.checked_sub(right)?,
        Binary::Left => left.checked_shl(u32::try_from(right & 31).ok()?)?,
        Binary::Right => left.checked_shr(u32::try_from(right & 31).ok()?)?,
        Binary::And => left & right,
        Binary::Exclusive => left ^ right,
        Binary::Or => left | right,
        Binary::Less
        | Binary::More
        | Binary::AtMost
        | Binary::AtLeast
        | Binary::Same
        | Binary::Differ
        | Binary::Both
        | Binary::Either => return None,
    })
}

impl Compiler {
    /// 並びの長さや名札に使える、書かれた値だけの式の値。
    ///
    /// # 契約
    /// - 拒む: 当てはまるものが無ければ `None`
    /// - 後: 並びの長さや名札に使える、書かれた値だけの式の値 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&Self, &Expr) -> Option<i64>)]
    pub(super) fn constant(&self, expr: &Expr) -> Option<i64> {
        match self.value(expr, 64)? {
            Value::Bool(own) => Some(i64::from(own)),
            Value::Int(own) => Some(i64::from(own)),
            Value::Uint(own) => Some(i64::from(own)),
            Value::Real(own) => Some(i64::from(crate::numbers::truncate(own))),
        }
    }

    /// 1つの数の式の値。`depth` は入れ子の残り。
    ///
    /// # 契約
    /// - 拒む: 当てはまるものが無ければ `None`
    /// - 後: 1つの数の式の値。`depth` は入れ子の残り @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&Self, &Expr, u8) -> Option<Value>)]
    fn value(&self, expr: &Expr, depth: u8) -> Option<Value> {
        let deeper = depth.checked_sub(1)?;
        let scalar = expr.kind.as_number().filter(|number| crate::shapes::single(number.shape))?.scalar;
        match &expr.node {
            Node::Literal(value) | Node::Loose(value) => Some(cast(*value, scalar)),
            Node::Convert(inner) => Some(cast(self.value(inner, deeper)?, scalar)),
            Node::Variable(number) => {
                let own = self.program.variables.get(*number)?;
                if !own.usage.has(Word::Const) || own.kind.uniform {
                    return None;
                }
                match own.initial.as_deref()? {
                    Initial::One(inner) => Some(cast(self.value(inner, deeper)?, scalar)),
                    Initial::List(all) => all.first().and_then(|inner| self.value(inner, deeper)).map(|value| cast(value, scalar)),
                    Initial::States => None,
                }
            }
            Node::Index(array, at) => {
                let Node::Variable(number) = &array.node else { return None };
                let own = self.program.variables.get(*number)?;
                if !own.usage.has(Word::Const) || own.kind.uniform || !crate::shapes::single(own.kind.innermost().as_number()?.shape) {
                    return None;
                }
                let Initial::List(all) = own.initial.as_deref()? else { return None };
                let at = usize::try_from(self.constant(at)?).ok()?;
                all.get(at).and_then(|inner| self.value(inner, deeper)).map(|value| cast(value, scalar))
            }
            Node::Pick(array, cells) => {
                let Node::Variable(number) = &array.node else { return None };
                let own = self.program.variables.get(*number)?;
                if !own.usage.has(Word::Const) || own.kind.uniform {
                    return None;
                }
                let Initial::List(all) = own.initial.as_deref()? else { return None };
                let at = usize::from(*cells.first()?);
                all.get(at).and_then(|inner| self.value(inner, deeper)).map(|value| cast(value, scalar))
            }
            Node::Unary(operator, inner) => {
                let value = cast(self.value(inner, deeper)?, scalar);
                Some(match (operator, value) {
                    (Unary::Plus, own) => own,
                    (Unary::Minus, Value::Int(own)) => Value::Int(own.wrapping_neg()),
                    (Unary::Minus, Value::Uint(own)) => Value::Uint(own.wrapping_neg()),
                    (Unary::Minus, Value::Real(own)) => Value::Real(-own),
                    (Unary::Invert, Value::Int(own)) => Value::Int(!own),
                    (Unary::Invert, Value::Uint(own)) => Value::Uint(!own),
                    (Unary::Not, Value::Bool(own)) => Value::Bool(!own),
                    (_, _) => return None,
                })
            }
            Node::Binary(operator, left, right) => {
                let (own, other) = (self.value(left, deeper)?, self.value(right, deeper)?);
                match (own, other) {
                    (Value::Int(own), Value::Int(other)) => {
                        let value = whole(*operator, i64::from(own), i64::from(other))?;
                        Some(Value::Int(i32::try_from(value).ok()?))
                    }
                    (Value::Uint(own), Value::Uint(other)) => {
                        let value = whole(*operator, i64::from(own), i64::from(other))?;
                        Some(Value::Uint(u32::try_from(value).ok()?))
                    }
                    (Value::Real(own), Value::Real(other)) => match operator {
                        Binary::Add => Some(Value::Real(own + other)),
                        Binary::Subtract => Some(Value::Real(own - other)),
                        Binary::Multiply => Some(Value::Real(own * other)),
                        Binary::Divide => Some(Value::Real(own / other)),
                        Binary::Modulo | Binary::Left | Binary::Right | Binary::Less | Binary::More | Binary::AtMost | Binary::AtLeast | Binary::Same | Binary::Differ | Binary::And | Binary::Exclusive | Binary::Or | Binary::Both | Binary::Either => None,
                    },
                    (_, _) => None,
                }
            }
            Node::Text | Node::Null | Node::Member(..) | Node::Mips(_) | Node::Level(..) | Node::Step { .. } | Node::Assign(..) | Node::Modify(..) | Node::Choose(..) | Node::Comma(..) | Node::Build(_) | Node::Call(..) | Node::Send(..) | Node::Intrinsic(..) | Node::Method(..) => None,
        }
    }

    /// 書かれた値と、固定の変数だけの式か。
    ///
    /// # 契約
    /// - 後: 書かれた値と、固定の変数だけの式なら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&Self, &Expr) -> bool)]
    pub(super) fn steady(&self, expr: &Expr) -> bool {
        match &expr.node {
            Node::Literal(_) | Node::Loose(_) | Node::Text | Node::Null => true,
            Node::Variable(number) => self
                .program
                .variables
                .get(*number)
                .is_some_and(|own| own.usage.has(Word::Static) && own.usage.has(Word::Const) && own.initial.is_some()),
            Node::Convert(inner) | Node::Unary(_, inner) | Node::Pick(inner, _) | Node::Member(inner, _) => self.steady(inner),
            Node::Index(left, right) | Node::Binary(_, left, right) | Node::Comma(left, right) => self.steady(left) && self.steady(right),
            Node::Choose(choice, left, right) => self.steady(choice) && self.steady(left) && self.steady(right),
            Node::Build(all) | Node::Intrinsic(_, all) => all.iter().all(|one| self.steady(one)),
            Node::Mips(_)
            | Node::Level(..)
            | Node::Step { .. }
            | Node::Assign(..)
            | Node::Modify(..)
            | Node::Call(..)
            | Node::Send(..)
            | Node::Method(..) => false,
        }
    }
}
