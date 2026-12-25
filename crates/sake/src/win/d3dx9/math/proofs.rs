//! 計算の土台の規則の証明: 旗の合わせ方・符号・並べ替え・まとめて計算する個数・重なりの見分け。答えのビットは範囲外 (guest/dxmath.golden と
//! guest/dxnear.golden)。

use sake_cpu::f80::Exceptions;
use sake_cpu::ieee::Mode;

use crate::win::float::{Floats, Raised};
use super::matrix::{self, Matrix};
use super::target::laid_apart;
use super::vector::{Route, bulk};
use crate::guest::{Va, overlaps};

/// 任意の旗。
fn any_raised() -> Raised {
    let sse = Raised::sse(Exceptions::from_bits(kani::any()));
    sse.with(Raised::x87(Exceptions::from_bits(kani::any())))
}

/// 合わせた旗はどちらかに在る旗だけで、順によらない。
#[kani::proof]
#[kani::unwind(3)]
fn d3dx_raised_joins() {
    let (a, b) = (any_raised(), any_raised());
    let ((sse_a, x87_a), (sse_b, x87_b), (sse, x87)) = (a.registers(), b.registers(), a.with(b).registers());
    assert_eq!(sse.bits(), sse_a.bits() | sse_b.bits());
    assert_eq!(x87, x87_a | x87_b);
    assert_eq!(a.with(b), b.with(a));
    assert_eq!(a.with(b).popped(), 0);
}

/// 符号の操作は符号のビットだけに触れ、値の写しは旗だけを足す。
#[kani::proof]
#[kani::unwind(1)]
fn d3dx_signs() {
    let floats = Floats::new(Mode::NEAREST, 0x027F);
    let (bits, negative): (u32, bool) = (kani::any(), kani::any());
    let value = floats.single(bits);
    assert_eq!(value.bits(), bits);
    assert_eq!(floats.zero().like(bits).bits(), bits);
    assert_eq!(value.abs().bits(), bits & 0x7FFF_FFFF);
    assert_eq!(value.negative(), bits >> 31 == 1);
    let turned = value.negated_if(negative);
    assert_eq!(turned.bits() ^ bits, if negative { 0x8000_0000 } else { 0 });
    assert_eq!(turned.negated_if(negative).bits(), bits);
    assert_eq!(value.after(any_raised()).bits(), bits);
}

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

/// 範囲の重なりは、両方に入る番地が在ることと同じ。
#[kani::proof]
#[kani::unwind(1)]
fn guest_ranges_overlap() {
    let (a, b): (u32, u32) = (kani::any(), kani::any());
    let (a_len, b_len): (u32, u32) = (kani::any(), kani::any());
    let within = |at: u64, start: u32, len: u32| u64::from(start) <= at && at < u64::from(start) + u64::from(len);
    let overlapped = overlaps(a, a_len as usize, b, b_len as usize);
    let at: u64 = kani::any();
    assert!(overlapped || !(within(at, a, a_len) && within(at, b, b_len)));
    let later = u64::from(a.max(b));
    assert_eq!(overlapped, within(later, a, a_len) && within(later, b, b_len));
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
        laid_apart::<2, 4>((Va::new(self.out), u32::from(self.out_step), Va::new(self.input), u32::from(self.in_step)), u32::from(self.count))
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
        assert!(!overlaps(to, 16, later, 16));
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
    assert!(!overlaps(to, 16, from, 8));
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
