//! 引数の値の語。値は行、列の順に一語ずつ持ち、型は引数のもの。型の違う書き方と読み方の変え方、配列の書き方が触る順
//! (guest/d3dxfxset.golden)。

#[cfg(test)]
mod tests;

use sake_raster::single::nearest_f32;
use sake_raster::soft3d::float::truncate;

use super::{CLASS_OBJECT, CLASS_STRUCT, Parameter, Table};

/// D3DXPARAMETER_CLASS の D3DXPC_SCALAR。
const CLASS_SCALAR: u32 = 0;
/// D3DXPARAMETER_CLASS の D3DXPC_VECTOR。
const CLASS_VECTOR: u32 = 1;
/// D3DXPARAMETER_CLASS の D3DXPC_MATRIX_ROWS と D3DXPC_MATRIX_COLUMNS。
pub(super) const CLASS_MATRICES: [u32; 2] = [2, 3];
/// D3DXPT_BOOL。
pub(super) const TYPE_BOOL: u32 = 1;
/// D3DXPARAMETER_TYPE の D3DXPT_STRING。
const TYPE_STRING: u32 = 4;
/// D3DXPT_TEXTURE から D3DXPT_TEXTURECUBE。
const TYPE_TEXTURES: core::ops::RangeInclusive<u32> = 5..=9;

/// 語の型。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// 0 か 1。
    Bool,
    /// 32 ビットの整数。
    Int,
    /// 単精度。
    Float,
}

impl Kind {
    /// D3DXPARAMETER_TYPE の数の型。
    const fn of(kind: u32) -> Option<Self> {
        match kind {
            1 => Some(Self::Bool),
            2 => Some(Self::Int),
            3 => Some(Self::Float),
            _ => None,
        }
    }
}

/// 整数への切り捨て。収まらない値と NaN は x86 の変換の答え (最も小さい整数)。
fn whole(value: f32) -> i32 {
    match truncate(value).map(i32::try_from) {
        Some(Ok(found)) => found,
        Some(Err(_)) | None => i32::MIN,
    }
}

/// `from` の型の語 `word` を `to` の型にする。
///
/// @test(effect::values::tests::conversions_keep_small_integers)
#[must_use]
pub fn convert(word: u32, from: Kind, to: Kind) -> u32 {
    let float = f32::from_bits(word);
    match (from, to) {
        (Kind::Float, Kind::Bool) => u32::from(float != 0.0),
        (Kind::Bool | Kind::Int, Kind::Bool) => u32::from(word != 0),
        (Kind::Float, Kind::Int) => whole(float).cast_unsigned(),
        (Kind::Bool | Kind::Int, Kind::Int) | (Kind::Float, Kind::Float) => word,
        (Kind::Bool | Kind::Int, Kind::Float) => nearest_f32(i64::from(word.cast_signed())).to_bits(),
    }
}

/// 0 から 1 の値を一バイトの濃さにする。
fn level(value: f32) -> u8 {
    let placed = value.clamp(0.0, 1.0) * 255.0 + 0.5;
    match truncate(placed).map(u8::try_from) {
        Some(Ok(found)) => found,
        Some(Err(_)) | None => 0,
    }
}

/// 赤、緑、青、透明度の順の単精度の語を D3DCOLOR にする。
///
/// @test(effect::values::tests::colors_come_back)
#[must_use]
pub fn packed(parts: [u32; 4]) -> u32 {
    let [red, green, blue, alpha] = parts.map(|word| level(f32::from_bits(word)));
    u32::from_le_bytes([blue, green, red, alpha])
}

/// D3DCOLOR を赤、緑、青、透明度の順の単精度の語にする。
///
/// @test(effect::values::tests::colors_come_back)
#[must_use]
pub fn unpacked(color: u32) -> [u32; 4] {
    let [blue, green, red, alpha] = color.to_le_bytes();
    [red, green, blue, alpha].map(|byte| (f32::from(byte) * (1.0 / 255.0)).to_bits())
}

/// 数の引数の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shape {
    class: u32,
    /// 語の型 (構造体は `None`)。
    pub kind: Option<Kind>,
    /// 行。
    pub rows: u32,
    /// 列。
    pub columns: u32,
    /// 配列の要素の数 (配列でなければ 0)。
    pub elements: u32,
    /// 全体の語の数。
    pub words: u32,
}

impl Shape {
    /// `parameter` の形。
    #[must_use]
    pub const fn of(parameter: &Parameter) -> Self {
        let words = parameter.bytes / 4;
        Self { class: parameter.class, kind: Kind::of(parameter.kind), rows: parameter.rows, columns: parameter.columns, elements: parameter.elements, words }
    }

    /// 配列でない、一つの数。
    #[must_use]
    pub fn single(&self) -> bool {
        self.numeric() && self.elements == 0 && self.rows == 1 && self.columns == 1
    }

    /// 数か、数の配列。
    #[must_use]
    pub fn numeric(&self) -> bool {
        self.class == CLASS_SCALAR || self.class == CLASS_VECTOR || self.matrix()
    }

    /// 行列か、行列の配列。
    #[must_use]
    pub fn matrix(&self) -> bool {
        CLASS_MATRICES.contains(&self.class)
    }

    /// ベクトルか、ベクトルの配列。
    #[must_use]
    pub const fn vector(&self) -> bool {
        self.class == CLASS_VECTOR
    }

    /// 整数一つを D3DCOLOR として成分に分けられる、単精度の 3 個か 4 個のベクトル。
    #[must_use]
    pub fn color(&self) -> bool {
        self.vector() && self.elements == 0 && matches!(self.columns, 3 | 4) && self.kind == Some(Kind::Float)
    }

    /// D3DCOLOR を持つ整数一つ (ベクトルの書き方と読み方で成分に分かれる)。
    #[must_use]
    pub fn packed_color(&self) -> bool {
        self.single() && self.class == CLASS_SCALAR && self.kind == Some(Kind::Int)
    }

    /// 配列の書き方と読み方が `count` 個で触る語の場所。行列は列を先に数え、ほかは並びの順。
    ///
    /// @test(effect::values::tests::matrix_arrays_go_down_the_columns)
    #[must_use]
    pub fn visited(&self, count: u32) -> Vec<u32> {
        let count = count.min(self.words);
        let size = self.rows.saturating_mul(self.columns);
        (0..count)
            .map(|at| match (self.matrix(), at.checked_div(size), at.checked_rem(size)) {
                (true, Some(element), Some(inner)) => {
                    let (row, column) = (inner.checked_rem(self.rows), inner.checked_div(self.rows));
                    match (row, column) {
                        (Some(row), Some(column)) => element.saturating_mul(size).saturating_add(row.saturating_mul(self.columns)).saturating_add(column),
                        _ => at,
                    }
                }
                _ => at,
            })
            .collect()
    }
}

/// 引数の値の扱い方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sort {
    /// 数か数の構造体。
    Numbers,
    /// 文字列一つ。
    Text,
    /// テクスチャ一つ。
    Texture,
    /// 値の扱いを測っていないもの (オブジェクトの配列、サンプラー、シェーダー、オブジェクトを持つ構造体)。
    Other,
}

impl Table {
    /// 引数 `index` の値の扱い方。
    ///
    /// @test(effect::values::tests::structures_list_the_kinds_of_their_words)
    #[must_use]
    pub fn sort(&self, index: u32) -> Sort {
        let Some(parameter) = self.parameters.get(sake_num::host_len(index)) else { return Sort::Other };
        match parameter.class {
            CLASS_OBJECT if parameter.elements != 0 => Sort::Other,
            CLASS_OBJECT if parameter.kind == TYPE_STRING => Sort::Text,
            CLASS_OBJECT if TYPE_TEXTURES.contains(&parameter.kind) => Sort::Texture,
            _ => match self.kinds(index) {
                Some(_) => Sort::Numbers,
                None => Sort::Other,
            },
        }
    }

    /// 引数 `index` の語ごとの型。オブジェクトを持てば `None`。
    ///
    /// @test(effect::values::tests::structures_list_the_kinds_of_their_words)
    #[must_use]
    pub fn kinds(&self, index: u32) -> Option<Vec<Kind>> {
        let mut found = Vec::new();
        let mut pending = vec![index];
        while let Some(next) = pending.pop() {
            let parameter = self.parameters.get(sake_num::host_len(next))?;
            if parameter.class == CLASS_OBJECT {
                return None;
            }
            if parameter.children.is_empty() {
                if parameter.class == CLASS_STRUCT {
                    return None;
                }
                let kind = Kind::of(parameter.kind)?;
                found.extend(core::iter::repeat_n(kind, sake_num::host_len(parameter.bytes / 4)));
            } else {
                pending.extend(parameter.children.iter().rev());
            }
        }
        Some(found)
    }
}
