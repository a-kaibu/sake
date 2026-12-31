//! ID3DXConstantTable の定数の表 (`CTAB` の注釈の本体) を読み、定数を名前と番号で引く (guest/d3dxconst.golden)。
//!
//! 本体の中の位置はすべて本体の先頭から数える。配列は要素ごとの、構造体は欄ごとの定数を持ち、レジスタの番号と既定値の位置は
//! 型の占めるレジスタの数だけ後ろへ進む。

mod lookup;
mod read;
pub mod write;

pub use lookup::{Unmeasured, number};
pub use read::{name, read};

/// D3DXPARAMETER_CLASS の行が先の行列。
const ROW_MATRIX: u32 = 2;
/// D3DXPARAMETER_CLASS の列が先の行列。
const COLUMN_MATRIX: u32 = 3;
/// D3DXPARAMETER_CLASS の構造体。
const STRUCT: u32 = 5;
/// D3DXREGISTER_SET の bool。
const BOOL_SET: u32 = 0;
/// D3DXREGISTER_SET の int4。
const INT_SET: u32 = 1;
/// D3DXREGISTER_SET の float4。
const FLOAT_SET: u32 = 2;
/// D3DXREGISTER_SET のサンプラー。
pub const SAMPLER_SET: u32 = 3;

/// 値を置くレジスタの種類 (サンプラーを除く)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Set {
    /// float4。
    Float,
    /// int4。
    Int,
    /// bool。
    Bool,
}

impl Set {
    /// D3DXREGISTER_SET の番号 `number` の種類。
    ///
    /// @test(sake::guests d3dxfxconst::the_default_host_matches_windows)
    #[must_use]
    pub const fn of(number: u32) -> Option<Self> {
        match number {
            BOOL_SET => Some(Self::Bool),
            INT_SET => Some(Self::Int),
            FLOAT_SET => Some(Self::Float),
            _ => None,
        }
    }
}

/// 読めない表。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// 表の外を指すか短すぎる (D3DXERR_INVALIDDATA)。
    Broken,
    /// 定数の数か入れ子が上限を超える。
    TooLarge,
}

/// D3DXSHADER_TYPEINFO。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Type {
    /// D3DXPARAMETER_CLASS。
    pub class: u32,
    /// D3DXPARAMETER_TYPE。
    pub kind: u32,
    /// 行の数。
    pub rows: u32,
    /// 列の数。
    pub columns: u32,
    /// 要素の数。
    pub elements: u32,
    /// 欄の数。
    pub members: u32,
}

/// 一つの定数 (表の定数、配列の要素、構造体の欄)。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Constant {
    /// 名前の位置。
    pub name: u32,
    /// D3DXREGISTER_SET。
    pub set: u32,
    /// 初めのレジスタ。
    pub index: u32,
    /// レジスタの数。
    pub registers: u32,
    /// 型。
    pub shape: Type,
    /// 値のバイト数。
    pub bytes: u32,
    /// 既定値の位置 (0 は無い)。
    pub default: u32,
    /// 配列の要素 (配列でなければ空)。
    pub items: Vec<usize>,
    /// 構造体の欄。
    pub fields: Vec<usize>,
}

impl Constant {
    /// 本体の写しを番地 `buffer` に置いた表の、この定数の D3DXCONSTANT_DESC の語。
    ///
    /// # 契約
    /// - 後: 名前と既定値は `buffer` からの番地で、既定値の無い定数は NULL @test(descriptions_point_into_the_copy)
    #[must_use]
    pub const fn described(&self, buffer: u32) -> [u32; 12] {
        let default = if self.default == 0 { 0 } else { buffer.wrapping_add(self.default) };
        let Type { class, kind, rows, columns, elements, members } = self.shape;
        [buffer.wrapping_add(self.name), self.set, self.index, self.registers, class, kind, rows, columns, elements, members, self.bytes, default]
    }
}

/// ハンドルにする番地の並び。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Handles {
    /// 初めの番地。
    pub first: u32,
    /// 番地の数。
    pub count: u32,
}

impl Handles {
    /// 値 `value` の指すハンドルの番号。
    ///
    /// # 契約
    /// - 後: 範囲の外は `None` @test(handles_number_the_block)
    #[must_use]
    pub fn number(self, value: u32) -> Option<usize> {
        usize::try_from(value.checked_sub(self.first).filter(|&number| number < self.count)?).ok()
    }
}

/// 読んだ定数の表。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Table {
    /// 作った道具の名前の位置。
    pub creator: u32,
    /// シェーダーの版。
    pub version: u32,
    /// 定数の一覧。[`Table::top`] と要素と欄は、この中の番号。
    pub constants: Vec<Constant>,
    /// 表の定数。
    pub top: Vec<usize>,
}

#[cfg(test)]
pub(crate) mod tests;
