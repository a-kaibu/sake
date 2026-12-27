//! レジスタの語の型と、装置の呼び出し一回の語の出どころ。

use sake_raster::single::{nearest_f32, trunc_i32};

use super::super::{BOOL_SET, FLOAT_SET, INT_SET};

/// 値の語の型。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// 0 でなければ真の語。
    Bool,
    /// 符号のある整数。
    Int,
    /// 単精度の小数。
    Float,
}

impl Kind {
    /// D3DXPARAMETER_TYPE の `kind` の型。
    pub(super) const fn of(kind: u32) -> Option<Kind> {
        match kind {
            1 => Some(Kind::Bool),
            2 => Some(Kind::Int),
            3 => Some(Kind::Float),
            _ => None,
        }
    }

}

/// D3DXREGISTER_SET の `set` のレジスタの型。サンプラーは `None`。
pub(super) const fn register_kind(set: u32) -> Option<Kind> {
    match set {
        BOOL_SET => Some(Kind::Bool),
        INT_SET => Some(Kind::Int),
        FLOAT_SET => Some(Kind::Float),
        _ => None,
    }
}

/// 型 `from` の語 `word` を型 `to` の語にする。同じ型なら語のまま。
///
/// # 契約
/// - 後: bool へは 0 でなければ 1 (小数の -0 は 0)、整数へは 0 の方向へ丸め、収まらない小数と NaN は 0x80000000 @test(words_convert_between_kinds)
#[must_use]
pub fn convert(word: u32, from: Kind, to: Kind) -> u32 {
    match (from, to) {
        (Kind::Bool, Kind::Bool) | (Kind::Int, Kind::Int) | (Kind::Float, Kind::Float) => word,
        (Kind::Bool, Kind::Int) | (Kind::Int, Kind::Bool) => u32::from(word != 0),
        (Kind::Bool, Kind::Float) => u32::from(word != 0).wrapping_mul(1.0_f32.to_bits()),
        (Kind::Float, Kind::Bool) => u32::from(f32::from_bits(word) != 0.0),
        (Kind::Int, Kind::Float) => nearest_f32(i64::from(word.cast_signed())).to_bits(),
        (Kind::Float, Kind::Int) => {
            let value = f32::from_bits(word);
            let fits = (-2_147_483_648.0..2_147_483_648.0).contains(&value);
            if fits { trunc_i32(value).cast_unsigned() } else { 0x8000_0000 }
        }
    }
}


/// レジスタの語一つの出どころ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cell {
    /// 決まった語。
    Fill(u32),
    /// 渡した値の `at` 番目の語を、順に型を直したもの。
    Take {
        /// 値の中の語の番号。
        at: u32,
        /// 値の型。
        from: Kind,
        /// 定数の型。
        through: Kind,
        /// レジスタの型。
        to: Kind,
    },
}

impl Cell {
    /// 値の語 `taken` からレジスタに書く語。
    ///
    /// # 契約
    /// - 後: 決まった語はそのまま、値の語は定数の型を経てレジスタの型へ直す @test(dense_floats_fill_registers)
    #[must_use]
    pub fn word(self, taken: u32) -> u32 {
        match self {
            Cell::Fill(word) => word,
            Cell::Take { from, through, to, .. } => convert(convert(taken, from, through), through, to),
        }
    }
}

/// 装置の方法の一回の呼び出し。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Write {
    /// レジスタの組。
    pub set: Kind,
    /// 初めのレジスタ。
    pub start: u32,
    /// レジスタの数。
    pub count: u32,
    /// レジスタの語の出どころ (bool は 1 レジスタ 1 語、ほかは 4 語)。
    pub cells: Vec<Cell>,
}

impl Write {
    /// 語が値の続いた並びそのままなら、初めの語の番号。d3dx はこの形では渡された番地をそのまま装置へ渡す。
    ///
    /// # 契約
    /// - 後: 直しも詰め物も無く番号が続くときだけ `Some` @test(dense_floats_fill_registers)
    #[must_use]
    pub fn direct(&self) -> Option<u32> {
        let mut expected = None;
        let mut first = None;
        for cell in &self.cells {
            let Cell::Take { at, from, through, to } = *cell else { return None };
            if from != through || through != to || expected.is_some_and(|expected| expected != at) {
                return None;
            }
            first = first.or(Some(at));
            expected = Some(at.checked_add(1)?);
        }
        first
    }
}
