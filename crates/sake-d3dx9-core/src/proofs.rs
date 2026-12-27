//! 並べ替え・まとめて計算する個数・重なりの見分けの証明。答えのビットは範囲外 (guest/dxmath.golden と guest/dxnear.golden)。

use sake_float::Floats;
use sake_cpu::ieee::Mode;
use sake_mem::guest::{Extent, Va, overlaps};

use crate::layout::{Arrays, laid_apart};
use crate::matrix::{self, Matrix};
use crate::stack::Levels;
use crate::vector::{Route, bulk};

/// 転置は行と列を入れ替え、並べ替えは二度行うと元に戻る。
#[kani::proof]
#[kani::unwind(17)]
fn d3dx_lanes() {
    let floats = Floats::new(Mode::NEAREST, 0x027F);
    let words: [u32; 16] = kani::any();
    let given = matrix::read(floats, words);
    let (row, column): (usize, usize) = (kani::any(), kani::any());
    kani::assume(row < 4 && column < 4);
    let word = |matrix: Matrix, row: usize, column: usize| matrix[row][column].bits();
    assert_eq!(matrix::flat(given)[row * 4 + column].bits(), words[row * 4 + column]);
    assert_eq!(word(matrix::transpose(given), row, column), words[column * 4 + row]);
    assert_eq!(word(given.map(matrix::halves).map(matrix::halves), row, column), words[row * 4 + column]);
    assert_eq!(word(given.map(matrix::neighbours).map(matrix::neighbours), row, column), words[row * 4 + column]);
}

/// まとめて計算する個数は四の倍数で、残りは四つより少ないか、並びが短い。番地は 16 の余りだけで順を決める。
#[kani::proof]
#[kani::unwind(1)]
fn d3dx_bulk_elements() {
    let count: u32 = kani::any();
    let together = bulk(count);
    assert!(together <= count && together % 4 == 0);
    assert_eq!(together == 0, count < 11);
    assert!(together == 0 || count - together < 4);
    let address: u32 = kani::any();
    assert_eq!(Route::of(Va::new(address)) == Route::Aligned, address & 15 == 0);
}

/// 二語の入力と四語の答えの、任意の並び。
struct Layout {
    out: u32,
    out_step: u16,
    input: u32,
    in_step: u16,
    count: u8,
}

impl Layout {
    fn any() -> Self {
        let count = kani::any();
        kani::assume(count < 16);
        Layout { out: kani::any(), out_step: kani::any(), input: kani::any(), in_step: kani::any(), count }
    }

    fn accepted(&self) -> bool {
        laid_apart::<2, 4>(Arrays { out: Va::new(self.out), out_step: u32::from(self.out_step), input: Va::new(self.input), in_step: u32::from(self.in_step) }, u32::from(self.count))
    }

    /// 並びの終わりの番地。
    fn end(&self, start: u32, step: u16, len: u64) -> u64 {
        u64::from(start) + u64::from(step) * u64::from(self.count.saturating_sub(1)) + len
    }

    /// 二つの並びの全体が離れているか。
    fn separate(&self) -> bool {
        self.end(self.out, self.out_step, 16) <= u64::from(self.input) || self.end(self.input, self.in_step, 8) <= u64::from(self.out)
    }
}

/// 受け入れた並びの、番号の違う答えの要素が重ならない。
#[kani::proof]
#[kani::unwind(1)]
fn d3dx_outputs_apart() {
    let layout = Layout::any();
    // 番号の差だけが離れ方を決める: 前の要素はどの番地でも、後の要素は幅の `gap` 倍だけ先。
    let (to, gap): (u32, u8) = (kani::any(), kani::any());
    kani::assume(0 < gap && gap < layout.count);
    let Some(later) = to.checked_add(u32::from(layout.out_step) * u32::from(gap)) else { return };
    if layout.accepted() {
        assert!(!overlaps(Extent { at: to, len: 16 }, Extent { at: later, len: 16 }));
    }
}

/// 要素の番地は、並びの初めの要素から最後の要素までの間に在る。
#[kani::proof]
#[kani::unwind(1)]
fn d3dx_elements_within() {
    let (step, index, count): (u16, u8, u8) = (kani::any(), kani::any(), kani::any());
    kani::assume(index < count && count < 16);
    assert!(u32::from(step) * u32::from(index) <= u32::from(step) * u32::from(count - 1));
}

/// 全体が離れた並びは、答えの要素どうしが離れていれば受け入れる。
#[kani::proof]
#[kani::unwind(1)]
fn d3dx_separate_layouts() {
    let layout = Layout::any();
    kani::assume(layout.count != 0 && layout.separate());
    assert!(layout.accepted() == (layout.count == 1 || layout.out_step >= 16));
}

/// 全体が離れた並びの、初めの要素から最後の要素までの間のどこに在る要素も重ならない ([`d3dx_elements_within`])。
#[kani::proof]
#[kani::unwind(1)]
fn d3dx_separate_elements() {
    let layout = Layout::any();
    kani::assume(layout.count != 0 && layout.separate());
    let (to, from): (u32, u32) = (kani::any(), kani::any());
    kani::assume(layout.out <= to && u64::from(to) + 16 <= layout.end(layout.out, layout.out_step, 16));
    kani::assume(layout.input <= from && u64::from(from) + 8 <= layout.end(layout.input, layout.in_step, 8));
    assert!(!overlaps(Extent { at: to, len: 16 }, Extent { at: from, len: 8 }));
}

/// 全体が離れていない並びを受け入れるのは、幅が同じときだけで、始まりが同じでなければ、入力の要素は答えの要素の隙間に在る。
#[kani::proof]
#[kani::unwind(1)]
fn d3dx_nested_layouts() {
    let layout = Layout::any();
    kani::assume(layout.count != 0 && !layout.separate() && layout.accepted());
    assert!(layout.out_step == layout.in_step);
    kani::assume(layout.out != layout.input);
    // 番号の差だけが離れ方を決める: 入力の要素は、答えの要素から (始まりの差 + 幅 × 番号の差) だけ先。
    let gap: i8 = kani::any();
    kani::assume(gap.unsigned_abs() < layout.count);
    let ahead = i64::from(layout.input) - i64::from(layout.out) + i64::from(layout.out_step) * i64::from(gap);
    assert!(ahead >= 16 || ahead <= -8);
}

/// シェーダーの命令の後ろに続く語の数は、注釈は 15 ビット、2.0 からは 4 ビットで、1.x は `def` の他は決まらない。
#[kani::proof]
#[kani::unwind(1)]
fn d3dx_shader_lengths() {
    let (version, token): (u32, u32) = (kani::any(), kani::any());
    let length = crate::shader::tail(crate::shader::Instruction { version, token });
    let note = token & 0xFFFF == 0xFFFE;
    let long = (version >> 8) & 0xFF >= 2;
    if note {
        assert_eq!(length, Some((token >> 16) & 0x7FFF));
    } else if long {
        assert!(length.is_some_and(|length| length < 16));
    } else {
        assert_eq!(length, (token & 0xFFFF == 81).then_some(5));
    }
}

/// 積んだ段は容量の中に収まり、降ろしても容量は減らない。
#[kani::proof]
fn d3dx_stack_levels() {
    let levels = Levels { depth: kani::any(), capacity: kani::any() };
    kani::assume(levels.depth < levels.capacity);
    if let Some(pushed) = levels.pushed() {
        assert!(pushed.depth == levels.depth + 1 && pushed.depth < pushed.capacity);
        assert!(pushed.popped().depth == levels.depth && pushed.popped().capacity == pushed.capacity);
    }
    assert!(levels.popped().capacity == levels.capacity && levels.popped().depth <= levels.depth);
}

/// 塗る色の成分は、どんなビットの値も 0 から 1 に止まる。
#[kani::proof]
fn d3dx_filled_components() {
    let value = f32::from_bits(kani::any());
    let held = crate::fill::saturated(value);
    assert!(held >= 0.0 && held <= 1.0);
    assert!(!value.is_nan() || held == 1.0);
}

/// 保存する面の行の並びは、面の高さより多くの行を持たず、画素ごとの形式の行は幅の四倍を超えない。
#[kani::proof]
#[kani::unwind(20)]
fn d3dx_saved_rows() {
    let code: u32 = kani::any();
    let size = sake_geom::Size { width: kani::any(), height: kani::any() };
    kani::assume(size.width <= 0x8000);
    if let Some(source) = crate::save::Source::of(code) {
        let rows = source.rows(size, kani::any());
        assert!(rows.height <= size.height);
        assert!(matches!(source, crate::save::Source::Blocks(_)) || rows.line <= size.width * 4);
    }
}
