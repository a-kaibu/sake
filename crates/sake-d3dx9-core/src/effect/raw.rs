//! SetRawValue が書く並び (guest/d3dxfxmore.golden)。定数レジスタと同じで、スカラーとベクトルは 4 語、行列は
//! 16 語 (列が 4 語ずつ) を占め、配列と構造体は中身を順に並べる。

use super::values::{CLASS_MATRICES, TYPE_BOOL};
use super::{CLASS_OBJECT, CLASS_STRUCT, Parameter, Table};

/// 並びの一語が書く値の語。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Slot {
    /// 値の語の番号。
    pub word: u32,
    /// 真偽値か (非 0 は 1 になる)。
    pub boolean: bool,
}

impl Table {
    /// 引数 `index` の SetRawValue の並び (`None` の語は値を持たない)。オブジェクトを持てば `None`。
    ///
    /// @test(effect::raw::tests::words_are_each_value_once)
    #[must_use]
    pub fn raw_layout(&self, index: u32) -> Option<Vec<Option<Slot>>> {
        let mut found = Vec::new();
        let mut pending = vec![index];
        while let Some(next) = pending.pop() {
            let parameter = self.parameters.get(sake_num::host_len(next))?;
            if parameter.class == CLASS_OBJECT {
                return None;
            }
            if parameter.elements != 0 || parameter.class == CLASS_STRUCT {
                for &child in parameter.children.iter().rev() {
                    pending.push(child);
                }
                continue;
            }
            leaf(parameter, &mut found)?;
        }
        Some(found)
    }
}

/// 子の無い数の引数の分を足す。
fn leaf(parameter: &Parameter, found: &mut Vec<Option<Slot>>) -> Option<()> {
    let boolean = parameter.kind == TYPE_BOOL;
    let slot = |local: u32| Some(Slot { word: parameter.at.checked_add(local)?, boolean });
    if CLASS_MATRICES.contains(&parameter.class) {
        for column in 0..4 {
            for row in 0..4 {
                let inside = row < parameter.rows && column < parameter.columns;
                let local = row.checked_mul(parameter.columns)?.checked_add(column);
                found.push(if inside { Some(slot(local?)?) } else { None });
            }
        }
    } else {
        for column in 0..4 {
            found.push(if column < parameter.columns { Some(slot(column)?) } else { None });
        }
    }
    Some(())
}

#[cfg(test)]
mod tests;
