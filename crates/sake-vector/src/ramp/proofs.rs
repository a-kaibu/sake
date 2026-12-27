//! グラデーションの位置・表の長さ・表の番号の証明。

use super::Table;
use super::*;

/// 有限の全ての数: 0 との近さは大きさだけで、1 との近さは差だけで決まり、どの数も自分に近い。
#[kani::proof]
#[kani::unwind(1)]
fn d2d_near_positions() {
    let value = Real::from_bits(kani::any());
    kani::assume(value.is_finite());
    assert!(near(value, Real::ZERO) == value.abs().below(NEAR));
    assert!(near(value, Real::ONE) == (value - Real::ONE).abs().below(NEAR));
    assert!(near(value, value));
}

/// 全ての数と端: 範囲の中なら、値との差が -1/2 より大きく 1/2 以下の整数。外は近い端で、NaN は 0。
#[kani::proof]
#[kani::unwind(1)]
fn d2d_half_up() {
    let (value, most): (Real, u16) = (Real::from_bits(kani::any()), kani::any());
    kani::assume(most <= 4096);
    let whole = half_up(value, most);
    let end = Real::from_int(i32::from(most));
    if Real::ZERO.at_most(value) && value.at_most(end) {
        let past = Real::from_int(i32::from(whole)) - value;
        assert!((-Real::HALF).below(past) && past.at_most(Real::HALF) && whole <= most);
    } else {
        // 2^31 からは 32 ビットの整数に入らない。
        kani::assume(!Real::of(2_147_483_648.0).at_most(value));
        assert!(whole == if end.below(value) { most } else { 0 });
    }
}

/// 全ての長さと塗り方: 表の長さは 1 から [`LONGEST`] の 2 の冪で、線の画素と端の色が入り、半分では足りない。
#[kani::proof]
#[kani::unwind(1)]
fn d2d_ramp_lengths() {
    let (length, extend): (Real, u32) = (Real::from_bits(kani::any()), kani::any());
    let size = table_length(Some(length), extend);
    assert!(size.is_power_of_two() && size <= LONGEST && table_length(None, extend) == 1);
    let ends = if extend == CLAMP { 2 } else { 0 };
    if Real::ZERO.at_most(length) && length.below(count(LONGEST - 2)) {
        let whole = length.floored().cast_unsigned() + ends;
        assert!(whole <= size && (size == 1 || size / 2 < whole));
    }
}

/// 全ての番号と、作られる全ての表の長さ: 番号は表の中にあり、表の中の番号はどの塗り方でもそのまま。続ける塗り方は端に留まり、繰り返す塗り方は
/// 一周で、折り返す塗り方は二周で同じ番号に戻って、表の端で向きが変わる。
#[kani::proof]
#[kani::unwind(1)]
fn d2d_ramp_places() {
    let (at, power, extend): (i32, u32, u32) = (kani::any(), kani::any(), kani::any());
    kani::assume(power <= 10);
    let length = 1_u32 << power;
    let size = length.cast_signed();
    let place = table_place(at, Table { length, extend });
    assert!(place < length);
    if (0..size).contains(&at) {
        assert!(place == at.cast_unsigned());
    }
    if extend == CLAMP {
        assert!((at > 0 || place == 0) && (at < size || place == length - 1));
    } else {
        kani::assume(at < i32::MAX - 2 * size);
        let round = if extend == WRAP { size } else { 2 * size };
        assert!(table_place(at + round, Table { length, extend }) == place);
        if extend != WRAP {
            assert!(table_place(at + size, Table { length, extend }) == length - 1 - place);
        }
    }
}

/// 全てのバイトの二つの色と、端と間の重み: 重み 0 は初めの色の 256 倍で、混ぜた色は二つの色の 256 倍の間にあり、同じ色を混ぜても変わらない。
#[kani::proof]
#[kani::unwind(6)]
fn d2d_weighted_sums() {
    let (from, to): (u8, u8) = (kani::any(), kani::any());
    let [first, last] = [from, to].map(u32::from);
    for weight in [0, 1, 85, 128, 255] {
        let [mixed, whole, same, back] = weighted_sum([[first, first, first, last], [last, first, first, first]], weight);
        assert!(mixed >= 256 * first.min(last) && mixed <= 256 * first.max(last));
        assert!(whole == 256 * first && same == whole && mixed + back == 256 * (first + last));
        assert!(weight != 0 || mixed == whole);
    }
}
