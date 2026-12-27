//! ID3DXConstantTable の値を書く方法の、装置へ渡すレジスタと語の計算 (guest/d3dxset.golden)。
//!
//! [`planned`] が呼び出しごとのレジスタの範囲と各語の出どころを決め、[`Cell::word`] が渡された値の語を置き場の型へ直す。
//! 値の型と定数の型が同じで、値の並びがレジスタの並びと合う形は、d3dx は型を直さずに語をそのまま写す (bool のレジスタと、
//! 列が 4 つで列が先でない形)。
//!
//! 構造体の配列は、要素ごとの値を配列そのものの欄のレジスタに順に書く (d3dx の動きで、後の要素が前の要素を上書きする)。

use sake_num::{Absent, OrAbsent};
use sake_raster::single::{nearest_f32, trunc_i32};

use super::{BOOL_SET, COLUMN_MATRIX, FLOAT_SET, INT_SET, ROW_MATRIX, SAMPLER_SET, STRUCT, Table};

/// D3DXPARAMETER_CLASS のスカラー。
const SCALAR: u32 = 0;
/// 行列一つを渡す値の語の数 (D3DXMATRIX)。
const BLOCK: u32 = 16;
/// ベクトル一つを渡す値の語の数 (D3DXVECTOR4)。
const LANE: u32 = 4;
/// 一度の呼び出しで書くレジスタの数の上限。
const MOST_REGISTERS: u32 = 0x1000;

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
    const fn of(kind: u32) -> Option<Kind> {
        match kind {
            1 => Some(Kind::Bool),
            2 => Some(Kind::Int),
            3 => Some(Kind::Float),
            _ => None,
        }
    }

}

/// D3DXREGISTER_SET の `set` のレジスタの型。サンプラーは `None`。
const fn register_kind(set: u32) -> Option<Kind> {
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

impl Source {
    /// この並べ方で `count` 個の値の語の数 (詰めた並びは語の数、ベクトルは 4 語、行列は 16 語ずつ)。
    ///
    /// # 契約
    /// - 後: 収まらなければ端 @test(values_are_counted_in_words)
    #[must_use]
    pub const fn words(self, count: u32) -> u32 {
        count.saturating_mul(match self.layout {
            Layout::Dense => 1,
            Layout::Lanes => LANE,
            Layout::Blocks | Layout::Transposed => BLOCK,
        })
    }
}

/// `bytes` バイトの値 (SetValue) の語の数。
///
/// # 契約
/// - 後: 端の 4 バイトに満たない分は読まない @test(values_are_counted_in_words)
#[must_use]
pub const fn whole_words(bytes: u32) -> u32 {
    bytes / 4
}

/// 行列の番地の並びから集める値の、語一つの所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pointed {
    /// 何番目の行列か。
    pub matrix: u32,
    /// 行列の中の何番目の語か。
    pub word: u32,
}

/// 値の `at` 番目の語のある行列と、その中の語。
///
/// # 契約
/// - 後: 行列は 16 語ずつ @test(values_are_counted_in_words)
#[must_use]
pub const fn pointed(at: u32) -> Pointed {
    Pointed { matrix: at / BLOCK, word: at % BLOCK }
}

/// 呼び出し一つの置き場のバイト数 (方法の番号、初めのレジスタ、数、語の番地)。
pub const ENTRY: u32 = 16;

/// 呼び出しの一覧と、その後ろに直した語を並べる置き場。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Staged {
    /// 置き場のバイト数。
    pub size: u32,
    /// 呼び出しごとの語の、置き場の先頭からの位置。
    pub offsets: Vec<u32>,
}

/// 呼び出しごとの語の数 `lengths` の置き場の並べ方。
///
/// # 契約
/// - 後: 語は呼び出しの一覧の後ろに重ならず順に並ぶ。収まらなければ `None` @test(staged_words_follow_the_calls)
#[must_use]
pub fn staged(lengths: &[usize]) -> Option<Staged> {
    let mut size = u32::try_from(lengths.len()).ok()?.checked_mul(ENTRY)?;
    let mut offsets = Vec::with_capacity(lengths.len());
    for &length in lengths {
        offsets.push(size);
        size = u32::try_from(length).ok()?.checked_mul(4)?.checked_add(size)?;
    }
    Some(Staged { size, offsets })
}

/// 表の定数の既定値の書き込み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Preset {
    /// レジスタの組。
    pub set: Kind,
    /// 初めのレジスタ。
    pub start: u32,
    /// レジスタの数。
    pub count: u32,
    /// 既定値の、本体の中の位置。
    pub offset: u32,
}

impl Table {
    /// 頂点シェーダーの表か。
    ///
    /// # 契約
    /// - 後: 版の上の語が 0xFFFE @test(presets_follow_the_table)
    #[must_use]
    pub const fn vertex(&self) -> bool {
        self.version >> 16 == 0xFFFE
    }

    /// 既定値のある表の定数の書き込みを、表の順に。
    ///
    /// # 契約
    /// - 後: 既定値の無い定数とサンプラーは含まない @test(presets_follow_the_table)
    #[must_use]
    pub fn presets(&self) -> Vec<Preset> {
        self.top
            .iter()
            .filter_map(|&number| self.constants.get(number))
            .filter(|constant| constant.default != 0)
            .filter_map(|constant| Some(Preset { set: register_kind(constant.set)?, start: constant.index, count: constant.registers, offset: constant.default }))
            .collect()
    }
}

/// 値を読んで呼び出しを並べる途中。
struct Planning<'a> {
    table: &'a Table,
    source: Source,
    /// 値の語の数。
    words: u32,
    /// 構造体の欄が次に読む語。
    cursor: u32,
    writes: Vec<Write>,
    /// 残りの欄の数の上限。
    budget: u32,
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

    /// 構造体の定数 `at` の要素を、値がそろっている数だけ書く。
    fn structure(&mut self, at: usize, depth: u32) -> Result<(), Refused> {
        self.budget = self.budget.checked_sub(1).ok_or(Refused::Unmeasured)?;
        let constant = self.table.constants.get(at).ok_or(Refused::Unmeasured)?;
        let size = self.size(at, depth)?;
        let left = self.words.saturating_sub(self.cursor);
        let elements = left.checked_div(size).absent(Absent::OutOfRange, 0).min(constant.shape.elements.max(1));
        let below = depth.checked_sub(1).ok_or(Refused::Unmeasured)?;
        for _ in 0..elements {
            for &field in &constant.fields {
                let inner = self.table.constants.get(field).ok_or(Refused::Unmeasured)?;
                if inner.shape.class == STRUCT {
                    self.structure(field, below)?;
                } else {
                    let taken = self.leaf(field, Layout::Dense, self.cursor, self.words.saturating_sub(self.cursor))?;
                    self.cursor = self.cursor.saturating_add(taken);
                }
            }
        }
        Ok(())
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
    let mut planning = Planning { table, source, words, cursor: 0, writes: Vec::new(), budget: 0x1000 };
    if constant.shape.class == STRUCT {
        if source.gathered || source.layout == Layout::Transposed {
            return Err(Refused::Unmeasured);
        }
        planning.structure(at, 32)?;
    } else {
        planning.leaf(at, source.layout, 0, words)?;
    }
    Ok(planning.writes)
}
