//! 成分一つの値: 分かっている定数と、値の出どころ。

use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeSet;

/// 値の出どころ。
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Source {
    /// 一様変数の名前と、要素の番号。
    Uniform(Vec<u8>, u16),
    /// 頂点の入力の名前。
    Attribute(Vec<u8>),
    /// 画素の段が読む varying の名前。
    Varying(Vec<u8>),
}

/// 出どころの集まり。
pub(super) type Sources = BTreeSet<Source>;

/// 定数。
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Known {
    Int(i32),
    Bool(bool),
    Float(f32),
    /// 定数だが値を求めていないもの。
    Opaque,
}

impl Known {
    /// 掛けると相手が消える値か。
    const fn zero(self) -> bool {
        match self {
            Self::Int(value) => value == 0,
            Self::Bool(value) => !value,
            Self::Float(value) => value.abs().to_bits() == 0,
            Self::Opaque => false,
        }
    }

    /// 小数にした値。
    pub(super) fn float(self) -> Option<f32> {
        match self {
            // 単精度で正確に表せない大きな整数は求めない。
            Self::Int(value) => i16::try_from(value).ok().map(f32::from),
            Self::Bool(value) => Some(if value { 1.0 } else { 0.0 }),
            Self::Float(value) => Some(value),
            Self::Opaque => None,
        }
    }
}

/// 成分一つ。`known` が無ければ、実行のたびに変わる値。
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Cell {
    pub(super) known: Option<Known>,
    pub(super) sources: Sources,
}

impl Cell {
    /// 定数。
    pub(super) const fn constant(known: Known) -> Cell {
        Cell { known: Some(known), sources: Sources::new() }
    }

    /// 出どころが一つの、実行のたびに変わる値。
    pub(super) fn input(source: Source) -> Cell {
        let mut sources = Sources::new();
        sources.insert(source);
        Cell { known: None, sources }
    }

    /// 出どころを足す。
    pub(super) fn absorb(&mut self, sources: &Sources) {
        for source in sources {
            self.sources.insert(source.clone());
        }
    }

    /// 二つの道の合わさる所の値。
    pub(super) fn joined(mut self, other: &Cell) -> Cell {
        if self.known != other.known {
            self.known = None;
        }
        self.absorb(&other.sources);
        self
    }

    /// 二つの値の演算。定数同士は `fold` で求め、求められなければ [`Known::Opaque`]。
    pub(super) fn combined(mut self, other: &Cell, fold: impl FnOnce(Known, Known) -> Option<Known>) -> Cell {
        self.known = match (self.known, other.known) {
            (Some(left), Some(right)) => Some(fold(left, right).absent(Absent::Declined, Known::Opaque)),
            _ => None,
        };
        self.absorb(&other.sources);
        self
    }

    /// 積。0 を掛けた相手は落ちる。値の分からない定数を掛けると、落ちるかが分からないので `doubt` を立てる。
    pub(super) fn times(self, other: &Cell, doubt: &mut bool) -> Cell {
        let zero = |cell: &Cell| cell.known.is_some_and(Known::zero);
        if zero(&self) || zero(other) {
            return Cell::constant(Known::Float(0.0));
        }
        let hidden = |one: &Cell, two: &Cell| one.known == Some(Known::Opaque) && !two.sources.is_empty();
        if hidden(&self, other) || hidden(other, &self) {
            *doubt = true;
        }
        self.combined(other, |left, right| Some(Known::Float(left.float()? * right.float()?)))
    }
}
