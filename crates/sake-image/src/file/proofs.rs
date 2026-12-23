//! 絵のファイルの読み方の Kani の証明。

use super::{Fault, Reads, Shrink};
use crate::Size;
use super::bmp::{Header, field};
use super::inflate::{Bits, Stop};
use super::png::{nearest, place};

/// 受けた大きさは見出しの大きさで、1 画素を 32 ビット以上とした行も絵も 2^31 に届かない。断るのは、0 か負の幅と 0 の高さと、
/// 届く大きさだけ。
#[kani::proof]
#[kani::unwind(1)]
fn bitmap_sizes_are_bounded() {
    let (width, height): (i32, i32) = kani::any();
    // BMP の見出しで読み進められるビット数。
    let bits: u16 = kani::any();
    kani::assume(bits <= 32);
    match Header::size(width, height, bits) {
        Ok(size) => {
            assert!(i64::from(size.width) == i64::from(width) && u64::from(size.height) == i64::from(height).unsigned_abs());
            assert!(size.width > 0 && size.height > 0);
            let row = u64::from(size.width) * 4;
            assert!(row < 1 << 31 && size.height < 1 << 31);
        }
        Err(fault) => {
            assert!(fault == Fault::Header);
            // 1600 万画素までの、どの辺も 1 以上 4096 以下の絵は断らない。
            assert!(width < 1 || height == 0 || width > 4096 || height.unsigned_abs() > 4096);
        }
    }
}

/// 続いたビットの欄は、上から 8 ビット。足りなければ欄のビットを初めから繰り返す。
#[kani::proof]
#[kani::unwind(9)]
fn bit_fields_repeat_to_eight_bits() {
    let value: u32 = kani::any();
    let (width, low): (u32, u32) = kani::any();
    kani::assume(width <= 32 && low <= 32 - width);
    let mask = if width == 0 { 0 } else { (u32::MAX >> (32 - width)) << low };
    let found = field(value, mask);
    if width == 0 {
        assert!(found == 0);
        return;
    }
    let mut from = 0;
    for bit in 0..8 {
        // 欄の上から `from` 番目のビット。
        let expected = value >> (low + width - 1 - from) & 1;
        assert!(u32::from(found) >> (7 - bit) & 1 == expected);
        from = if from + 1 == width { 0 } else { from + 1 };
    }
}

/// 続けて読んだ二つの数は、データを下のバイトから並べた数の続いたビット。データの終わりを超える数だけ `Cut`。
#[kani::proof]
#[kani::unwind(5)]
fn bits_are_read_from_the_lowest() {
    let data: [u8; 4] = kani::any();
    let len: usize = kani::any();
    kani::assume(len <= 4);
    let (first, second): (u32, u32) = kani::any();
    kani::assume(first <= 16 && second <= 16);
    let whole = u64::from(u32::from_le_bytes(data));
    let have = u32::try_from(len * 8).unwrap();
    let mut bits = Bits::new(&data[..len]);
    match bits.take(first) {
        Ok(value) => {
            assert!(first <= have && u64::from(value) == whole & ((1 << first) - 1));
            match bits.take(second) {
                Ok(value) => assert!(first + second <= have && u64::from(value) == whole >> first & ((1 << second) - 1)),
                Err(stop) => assert!(stop == Stop::Cut && first + second > have),
            }
        }
        Err(stop) => assert!(stop == Stop::Cut && first > have),
    }
}

/// 答えは三つの値のどれかで、左 + 上 - 左上 からの遠さは三つの中で最も小さく、同じ遠さでは左、上の順に選ぶ。
#[kani::proof]
#[kani::unwind(1)]
fn the_nearest_neighbor_is_chosen() {
    let (left, up, corner): (u8, u8, u8) = kani::any();
    let guess = i32::from(left) + i32::from(up) - i32::from(corner);
    let far = |value: u8| (guess - i32::from(value)).abs();
    let expected = if far(left) <= far(up) && far(left) <= far(corner) {
        left
    } else if far(up) <= far(corner) {
        up
    } else {
        corner
    };
    assert!(nearest(left, up, corner) == expected);
}

/// 置いた画素は元の画素と同じビットで、ほかの画素のビットは前のまま。行の外には置かない。
#[kani::proof]
#[kani::unwind(9)]
fn placed_pixels_leave_the_rest() {
    let depth: u8 = kani::any();
    kani::assume(depth <= 6);
    let bits = 1_u32 << depth;
    let from: [u8; 16] = kani::any();
    let before: [u8; 16] = kani::any();
    let mut to = before;
    let (x, at): (u32, u32) = kani::any();
    kani::assume(x <= 128 && at < 128 / bits);
    assert!(place(&mut to, x, &from, at, bits).is_ok());
    let bit = |row: &[u8; 16], at: u32| u128::from_be_bytes(*row) >> (127 - at) & 1;
    let spot: u32 = kani::any();
    kani::assume(spot < 128);
    let expected = if spot / bits == x { bit(&from, at * bits + spot % bits) } else { bit(&before, spot) };
    assert!(bit(&to, spot) == expected);
}

/// 8 行までの 16 ビットの全ての間隔と始まりで: 行は絵の画素の中にあり、違う行は重ならず、絵の外の行は無い。
#[kani::proof]
#[kani::unwind(1)]
fn picture_lines_are_apart() {
    let (first, stride, row): (u16, u16, u16) = kani::any();
    let (height, upward): (u32, bool) = kani::any();
    let (a, b): (u32, u32) = kani::any();
    kani::assume(height <= 8 && row <= stride && a < b);
    let reads = Reads::Lines { first: first.into(), height, upward, stride: stride.into(), row: row.into() };
    assert_eq!(reads.line(b).is_some(), b < height);
    if let (Some((start, end)), Some((next, past))) = (reads.line(a), reads.line(b)) {
        assert!(end - start == u64::from(row) && past - next == u64::from(row));
        assert!(start >= u64::from(first) && next >= u64::from(first));
        assert!(if upward { past <= start } else { end <= next });
        assert!(end.max(past) <= u64::from(first) + u64::from(stride) * u64::from(height));
    }
    assert_eq!(Reads::Once.line(a), None);
}

/// 全ての大きさで: 縮めた絵は割合で割って切り上げた大きさで、選ぶ割合は求める大きさに足りる一番小さいもの。
#[kani::proof]
#[kani::unwind(2)]
fn jpegs_shrink_by_halves() {
    const ALL: [Shrink; 4] = [Shrink::Eighth, Shrink::Quarter, Shrink::Half, Shrink::Whole];
    let any = || Size { width: kani::any(), height: kani::any() };
    let (whole, wanted) = (any(), any());
    let at: usize = kani::any();
    kani::assume(at < ALL.len());
    let small = ALL[at].size(whole);
    let by = 8_u32 >> at;
    assert!(u64::from(small.width) * u64::from(by) >= u64::from(whole.width));
    assert!(small.width == 0 || u64::from(small.width - 1) * u64::from(by) < u64::from(whole.width));
    assert!(ALL[at].unit() == 1 << at);
    let chosen = Shrink::closest(whole, wanted);
    // 選んだ割合は足りる。足りる割合が無ければ元の大きさ。
    assert!(chosen == Shrink::Whole || chosen.size(whole).covers(wanted));
    if small.covers(wanted) {
        assert!(chosen.unit() <= ALL[at].unit());
    }
}
