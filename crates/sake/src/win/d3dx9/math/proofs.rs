//! 計算の土台の規則の証明: 旗の合わせ方・符号・並べ替え・まとめて計算する個数・重なりの見分け。答えのビットは範囲外 (guest/dxmath.golden と
//! guest/dxnear.golden)。

use sake_cpu::f80::Exceptions;
use sake_cpu::ieee::Mode;

use super::float::{Floats, Raised};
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

/// 離れていると答えた並びは、始まりと幅が同じ場合を除いて、どの答えの要素もどの入力の要素とも、後の答えの要素とも重ならない。
/// 番地が 32 ビットの終わりを越えない並びについて確かめる。
fn elements_stay_apart<const I: usize, const O: usize>() {
    let (out, input): (u32, u32) = (kani::any(), kani::any());
    let (out_step, in_step): (u16, u16) = (kani::any(), kani::any());
    let count: u8 = kani::any();
    let (index, other): (u8, u8) = (kani::any(), kani::any());
    kani::assume(count < 16 && index < count && other < count);
    let (out_step, in_step) = (u32::from(out_step), u32::from(in_step));
    let element = |start: u32, step: u32, index: u8| start.checked_add(step * u32::from(index));
    let (Some(to), Some(from), Some(later)) = (element(out, out_step, index), element(input, in_step, other), element(out, out_step, other)) else {
        return;
    };
    if laid_apart::<I, O>((Va::new(out), out_step, Va::new(input), in_step), u32::from(count)) {
        assert!(index == other || !overlaps(to, O * 4, later, O * 4));
        assert!((out == input && out_step == in_step) || !overlaps(to, O * 4, from, I * 4));
    }
}

/// 二成分の入力と四成分の答えの並び ([`elements_stay_apart`])。
#[kani::proof]
#[kani::unwind(1)]
fn d3dx_laid_apart() {
    elements_stay_apart::<2, 4>();
}
