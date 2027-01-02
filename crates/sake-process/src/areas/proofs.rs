//! 空きの探し方の性質。

use super::{Area, Kind, Marks, Wanted, highest_gap};
use kome::Prot;

/// 二つまでの任意の範囲の間で、見つけた先頭は、範囲の中で、どの使われている範囲とも、すぐ上のスタックの隙間とも重ならず、任意の別の置ける先頭より低くない。
/// 見つからなければ、置ける先頭は無い。
#[kani::proof]
#[kani::unwind(4)]
fn linux_highest_gap() {
    let (first, middle, second, last): (u32, u32, u32, u32) = kani::any();
    kani::assume(first < middle && middle <= second && second < last);
    let area = |start: u32, end: u32| Area { start: u64::from(start), end: u64::from(end), prot: Prot::NONE, kind: if kani::any() { Kind::Stack } else { Kind::Private }, locked: false, marks: Marks::default() };
    let held = [area(first, middle), area(second, last)];
    let count: usize = kani::any();
    kani::assume(count <= held.len());
    let areas = &held[..count];
    let wide = || u64::from(kani::any::<u32>());
    let (low, high, len, other, gap) = (wide(), wide(), wide(), wide(), wide());
    kani::assume(len > 0);
    let fits = |start: u64| {
        let end = start + len;
        let nearest = areas.iter().find(|area| area.start >= end);
        start >= low
            && end <= high
            && areas.iter().all(|area| end <= area.start || area.end <= start)
            && nearest.is_none_or(|area| end <= area.guarded_start(gap))
    };
    match highest_gap(areas, &(low..high), Wanted { len, gap }) {
        Some(found) => assert!(fits(found) && (!fits(other) || other <= found)),
        None => assert!(!fits(other)),
    }
}
