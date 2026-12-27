//! ID3DXConstantTable の値を書く方法の、装置へ渡すレジスタと語の計算 (guest/d3dxset.golden)。
//!
//! [`planned`] が呼び出しごとのレジスタの範囲と各語の出どころを決め、[`Cell::word`] が渡された値の語を置き場の型へ直す。
//! 値の型と定数の型が同じで、値の並びがレジスタの並びと合う形は、d3dx は型を直さずに語をそのまま写す (bool のレジスタと、
//! 列が 4 つで列が先でない形)。
//!
//! 構造体の配列は、要素ごとの値を配列そのものの欄のレジスタに順に書く (d3dx の動きで、後の要素が前の要素を上書きする)。

use sake_num::{Absent, OrAbsent};


use super::{COLUMN_MATRIX, ROW_MATRIX, SAMPLER_SET, STRUCT, Table};

mod stage;
mod words;

pub use stage::{ENTRY, Pointed, Preset, Staged, pointed, staged, whole_words};
pub use words::{Cell, Kind, Write, convert};
use words::register_kind;

/// D3DXPARAMETER_CLASS のスカラー。
const SCALAR: u32 = 0;
/// 行列一つを渡す値の語の数 (D3DXMATRIX)。
const BLOCK: u32 = 16;
/// ベクトル一つを渡す値の語の数 (D3DXVECTOR4)。
const LANE: u32 = 4;
/// 一度の呼び出しで書くレジスタの数の上限。
const MOST_REGISTERS: u32 = 0x1000;

/// 渡した値の語の並べ方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layout {
    /// 定数の形のまま詰めた並び (SetValue、SetBool…SetFloatArray)。
    Dense,
    /// 4 語ずつのベクトル (SetVector、SetVectorArray)。
    Lanes,
    /// 16 語ずつの行列 (SetMatrix、SetMatrixArray、SetMatrixPointerArray)。
    Blocks,
    /// 16 語ずつの行列を転置して読む (SetMatrixTranspose の系)。
    Transposed,
}

/// 渡した値。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Source {
    /// 値の型。`None` は定数の型と同じ (SetValue)。
    pub kind: Option<Kind>,
    /// 並べ方。
    pub layout: Layout,
    /// 行列の番地の並びから集める値。
    pub gathered: bool,
}

/// 書けない呼び出し。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// サンプラーの定数 (E_NOTIMPL)。
    Object,
    /// 移していない形 (構造体への番地の並びと転置、数でない型、大きすぎる表)。
    Unmeasured,
}

/// 一つの定数の書き方。
#[derive(Clone, Copy)]
struct Shape {
    class: u32,
    rows: u32,
    columns: u32,
}

impl Shape {
    /// 値の中の要素一つの語の数。
    const fn need(self, layout: Layout) -> u32 {
        match (layout, self.class) {
            (Layout::Dense, _) => self.rows.saturating_mul(self.columns),
            (Layout::Lanes, ROW_MATRIX | COLUMN_MATRIX) => self.rows.saturating_mul(LANE),
            (Layout::Blocks | Layout::Transposed, ROW_MATRIX | COLUMN_MATRIX) => BLOCK,
            (_, SCALAR) => 1,
            _ => LANE,
        }
    }

    /// 要素 `element` の `row` 行 `column` 列の、値の中の語の番号。
    const fn source(self, layout: Layout, element: u32, row: u32, column: u32) -> u32 {
        let dense = element.saturating_mul(self.rows).saturating_add(row).saturating_mul(self.columns).saturating_add(column);
        let at = match (layout, self.class) {
            (Layout::Dense, _) | (Layout::Lanes, SCALAR) => dense,
            (Layout::Lanes, ROW_MATRIX | COLUMN_MATRIX) => element.saturating_mul(self.rows).saturating_add(row).saturating_mul(LANE).saturating_add(column),
            (Layout::Blocks | Layout::Transposed, ROW_MATRIX | COLUMN_MATRIX) => element.saturating_mul(BLOCK).saturating_add(row.saturating_mul(LANE)).saturating_add(column),
            (Layout::Blocks | Layout::Transposed, SCALAR) => element,
            _ => element.saturating_mul(LANE).saturating_add(column),
        };
        match layout {
            Layout::Transposed => transposed(at),
            Layout::Dense | Layout::Lanes | Layout::Blocks => at,
        }
    }
}

/// 4×4 の行列の並びで、語 `at` の転置した位置。
const fn transposed(at: u32) -> u32 {
    let inside = at % BLOCK;
    at.saturating_sub(inside).saturating_add((inside % LANE).saturating_mul(LANE).saturating_add(inside / LANE))
}

/// 値を読んで呼び出しを並べる途中。
struct Planning<'a> {
    table: &'a Table,
    source: Source,
    /// 値の語の数。
    words: u32,
    writes: Vec<Write>,
}

impl Planning<'_> {
    /// 定数 `at` の欄でも構造体でもない形を、値の語 `base` から `words` 語で書く。
    fn leaf(&mut self, at: usize, layout: Layout, base: u32, words: u32) -> Result<u32, Refused> {
        let constant = self.table.constants.get(at).ok_or(Refused::Unmeasured)?;
        let (Some(register), Some(through)) = (register_kind(constant.set), Kind::of(constant.shape.kind)) else { return Err(Refused::Unmeasured) };
        let shape = Shape { class: constant.shape.class, rows: constant.shape.rows, columns: constant.shape.columns };
        let need = shape.need(layout);
        let elements = words.checked_div(need).absent(Absent::OutOfRange, 0).min(constant.shape.elements.max(1));
        let matrix = matches!(shape.class, ROW_MATRIX | COLUMN_MATRIX);
        let per = match (register, shape.class) {
            (Kind::Bool, _) => shape.rows.saturating_mul(shape.columns),
            (Kind::Int | Kind::Float, ROW_MATRIX) => shape.rows,
            (Kind::Int | Kind::Float, COLUMN_MATRIX) => shape.columns,
            (Kind::Int | Kind::Float, _) => 1,
        };
        let count = elements.saturating_mul(per).min(constant.registers);
        if count > MOST_REGISTERS || per > MOST_REGISTERS || shape.rows.max(shape.columns) > LANE {
            return Err(Refused::Unmeasured);
        }
        let from = self.source.kind.absent(Absent::Omitted, through);
        let plain = !self.source.gathered && layout != Layout::Transposed && !(layout != Layout::Dense && matrix);
        let kept = from == through && plain && (register == Kind::Bool || (shape.columns == LANE && shape.class != COLUMN_MATRIX));
        let (first, to) = if kept { (through, through) } else { (from, register) };
        let cell = |element, row, column| Cell::Take { at: base.saturating_add(shape.source(layout, element, row, column)), from: first, through, to };
        let mut cells = Vec::new();
        for number in 0..count {
            let (element, inner) = (number.checked_div(per).ok_or(Refused::Unmeasured)?, number.checked_rem(per).ok_or(Refused::Unmeasured)?);
            if register == Kind::Bool {
                let (row, column) = if shape.class == COLUMN_MATRIX {
                    (inner.checked_rem(shape.rows), inner.checked_div(shape.rows))
                } else {
                    (inner.checked_div(shape.columns), inner.checked_rem(shape.columns))
                };
                cells.push(cell(element, row.ok_or(Refused::Unmeasured)?, column.ok_or(Refused::Unmeasured)?));
                continue;
            }
            for lane in 0..LANE {
                let (row, column, inside) = match shape.class {
                    ROW_MATRIX => (inner, lane, lane < shape.columns),
                    COLUMN_MATRIX => (lane, inner, lane < shape.rows),
                    _ => (0, lane, lane < shape.columns),
                };
                // int のレジスタに置くスカラーの int は、繰り返しの刻みの欄が 1。
                let step = register == Kind::Int && through == Kind::Int && shape.class == SCALAR && lane == 2;
                cells.push(if inside { cell(element, row, column) } else { Cell::Fill(u32::from(step)) });
            }
        }
        self.writes.push(Write { set: register, start: constant.index, count, cells });
        Ok(elements.saturating_mul(need))
    }

    /// 構造体の定数 `at` の要素を、値がそろっている数だけ書く。そろった要素の中の欄は全てそろう。
    fn structure(&mut self, at: usize) -> Result<(), Refused> {
        let table = self.table;
        let constant = table.constants.get(at).ok_or(Refused::Unmeasured)?;
        let size = self.size(at, 32)?;
        let elements = self.words.checked_div(size).absent(Absent::OutOfRange, 0).min(constant.shape.elements.max(1));
        let leaves = self.leaves(&constant.fields)?;
        let mut cursor = 0u32;
        for _ in 0..elements {
            for &field in &leaves {
                let taken = self.leaf(field, Layout::Dense, cursor, self.words.saturating_sub(cursor))?;
                cursor = cursor.saturating_add(taken);
            }
        }
        Ok(())
    }

    /// 構造体の要素一つに並ぶ、構造体でない欄。入れ子の構造体の配列は要素の数だけ繰り返す。
    fn leaves(&self, fields: &[usize]) -> Result<Vec<usize>, Refused> {
        let mut pending: Vec<usize> = fields.iter().rev().copied().collect();
        let mut leaves = Vec::new();
        let mut budget = 0x1000u32;
        while let Some(at) = pending.pop() {
            budget = budget.checked_sub(1).ok_or(Refused::Unmeasured)?;
            let field = self.table.constants.get(at).ok_or(Refused::Unmeasured)?;
            if field.shape.class != STRUCT {
                leaves.push(at);
                continue;
            }
            for _ in 0..field.shape.elements.clamp(1, 0x1000) {
                pending.extend(field.fields.iter().rev());
            }
        }
        Ok(leaves)
    }

    /// 定数 `at` の要素一つの値の語の数。
    fn size(&self, at: usize, depth: u32) -> Result<u32, Refused> {
        let constant = self.table.constants.get(at).ok_or(Refused::Unmeasured)?;
        if constant.shape.class != STRUCT {
            return Ok(constant.shape.rows.saturating_mul(constant.shape.columns));
        }
        let below = depth.checked_sub(1).ok_or(Refused::Unmeasured)?;
        constant.fields.iter().try_fold(0u32, |sum, &field| {
            let elements = self.table.constants.get(field).ok_or(Refused::Unmeasured)?.shape.elements.max(1);
            Ok(sum.saturating_add(self.size(field, below)?.saturating_mul(elements)))
        })
    }
}

/// 定数 `at` に値 `source` の `words` 語を書く呼び出し。
///
/// # 契約
/// - 拒む: サンプラーは [`Refused::Object`]。構造体への番地の並びと転置、数でない型、大きすぎる形は [`Refused::Unmeasured`]
/// - 後: 呼び出しは要素がそろっている分だけで、レジスタの数は定数の数を超えない @test(writes_stay_inside_the_constant) @test(dense_floats_fill_registers)
pub fn planned(table: &Table, at: usize, source: Source, words: u32) -> Result<Vec<Write>, Refused> {
    let constant = table.constants.get(at).ok_or(Refused::Unmeasured)?;
    if constant.set == SAMPLER_SET {
        return Err(Refused::Object);
    }
    // 転置は行列の中のどの語も読むので、そろった行列だけを読む。
    let words = if source.layout == Layout::Transposed { words.saturating_sub(words % BLOCK) } else { words };
    let mut planning = Planning { table, source, words, writes: Vec::new() };
    if constant.shape.class == STRUCT {
        if source.gathered || source.layout == Layout::Transposed {
            return Err(Refused::Unmeasured);
        }
        planning.structure(at)?;
    } else {
        planning.leaf(at, source.layout, 0, words)?;
    }
    Ok(planning.writes)
}
