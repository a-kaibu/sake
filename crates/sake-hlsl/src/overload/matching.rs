//! 引数の型の合わせ方。
use super::*;

/// 引数の型 `given` を `slots` に合わせる。
///
/// # 契約
/// - 拒む: 当てはまるものが無ければ `None`
/// - 後: 引数の型 `given` を `slots` に合わせる @test(sake::guests d3dcompile::the_default_host_matches_windows)
#[flux_rs::spec(fn(&[Slot], Option<&Type>, &[(&Type, bool)]) -> Option<Match>)]
pub(crate) fn matches(slots: &[Slot], element: Option<&Type>, given: &[(&Type, bool)]) -> Option<Match> {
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
    #[flux_rs::spec(fn(Self) -> Option<&str>)]
    pub(super) const fn suffix(self) -> Option<&'static str> {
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
    /// - 失敗: 変えうる out — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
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
