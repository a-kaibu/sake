//! ソフトウェアのラスタライザの数の計算の証明。

use super::float::{ceiling, chop, deepened, nearest, single, truncate};
use super::near::{mended, upheld};
use super::output::Deep;
use super::texture::{Address, placed};
use super::triangle::Edge;

/// 一つの列の、小数部の尺度。
const COLUMN: i64 = 1 << 31;

/// 単精度の正規化数の範囲に入る、任意の倍精度の値。
fn ordinary() -> f64 {
    let exact: f64 = kani::any();
    kani::assume(exact.abs() >= f64::from(f32::MIN_POSITIVE) && exact.abs() <= f64::from(f32::MAX));
    exact
}

#[kani::proof]
#[kani::unwind(1)]
fn d3d7_chopping_never_grows() {
    let exact = ordinary();
    let size = exact.abs();
    let kept = chop(exact);
    let above = f32::from_bits(kept.abs().to_bits() + 1);
    assert_eq!(kept.is_sign_negative(), exact.is_sign_negative());
    assert!(f64::from(kept).abs() <= size && (above.is_infinite() || f64::from(above) > size));
}

#[kani::proof]
#[kani::unwind(1)]
fn d3d7_nearest_agrees_with_the_conversion() {
    let exact = ordinary();
    assert_eq!(nearest(exact).to_bits(), (exact as f32).to_bits());
}

#[kani::proof]
#[kani::unwind(1)]
fn d3d7_truncation_is_the_whole_part() {
    let value: f32 = kani::any();
    kani::assume(value.abs() < 1_099_511_627_776.0);
    let Some(whole) = truncate(value) else { panic!("2^40 より小さい値は拒まない") };
    let (size, kept) = (f64::from(value.abs()), whole.unsigned_abs() as f64);
    assert!(kept <= size && size < kept + 1.0);
    assert!(whole == 0 || (whole < 0) == (value < 0.0));
}

#[kani::proof]
#[kani::unwind(1)]
fn d3d7_whole_numbers_round_once() {
    let value: i32 = kani::any();
    assert_eq!(single(i64::from(value)), Some(value as f32));
}

#[kani::proof]
#[kani::unwind(1)]
fn d3d7_rows_start_at_or_after_the_edge() {
    let value: f32 = kani::any();
    kani::assume(value.abs() < 1_048_576.0);
    let Some(row) = ceiling(value) else { panic!("2^20 より小さい値は拒まない") };
    let (row, at) = (row as f64, f64::from(value));
    // 足すのは 1 より 2^-23 だけ小さい数なので、整数を 2^-23 まで越えた値は切り上がらない。
    assert!(row + f64::from(f32::EPSILON) >= at && row <= at + 1.0);
}

#[kani::proof]
#[kani::unwind(1)]
fn d3d7_an_edge_steps_by_its_slope() {
    let (column, whole): (i32, i32) = (kani::any(), kani::any());
    let (error, fraction): (u32, i32) = (kani::any(), kani::any());
    let falls: bool = kani::any();
    kani::assume(i64::from(error) < COLUMN);
    // 傾きの小数部は、傾きと同じ符号を持つ。
    kani::assume(if falls { whole <= 0 && fraction <= 0 && fraction != i32::MIN } else { whole >= 0 && fraction >= 0 });
    let (column, whole) = (i64::from(column), i64::from(whole));
    let carried = if falls { whole - 1 } else { whole + 1 };
    let mut edge = Edge { column, error, whole, fraction: fraction as u32, carried };
    let crossed = edge.step();
    let place = |column: i64, error: i64| i128::from(column) * i128::from(COLUMN) + i128::from(error);
    assert!(i64::from(edge.error) < COLUMN);
    assert_eq!(place(edge.column, i64::from(edge.error)), place(column + whole, i64::from(error) + i64::from(fraction)));
    assert_eq!(crossed, edge.column != column + whole);
}

/// 直した逆数は、本当の逆数を、倍率の切り捨ての分 (2^-15) より大きくは越えない。
#[kani::proof]
#[kani::unwind(1)]
fn d3d7_mending_stays_below_the_reciprocal() {
    let (near, weight): (u8, u8) = (kani::any(), kani::any());
    let (near, weight) = (i64::from(near) << 10, i64::from(weight) << 23);
    let Some(next) = mended(near, weight) else { panic!("積は 64 ビットに入る") };
    assert!(next % 4 == 0 && next * weight <= (1 << 47) + ((near * weight) >> 15));
}

/// 直しの倍率が 0 以下でも、直した逆数は正の値に留まる。
#[kani::proof]
#[kani::unwind(8)]
fn d3d7_mending_stays_above_zero() {
    let (near, weight): (u8, u8) = (kani::any(), kani::any());
    kani::assume(near != 0);
    let Some(next) = upheld(i64::from(near) << 12, i64::from(weight) << 23) else { panic!("8 以上の逆数は正の値に留まる") };
    assert!(next > 0);
}

/// 深度の尺度は符号に対称で、2^32 倍の大きさから 1 と、単精度の一目盛りより多くは減らない。
#[kani::proof]
#[kani::unwind(1)]
fn d3d7_depths_lose_one_step() {
    let z: f32 = kani::any();
    kani::assume(z.abs() <= 1.0);
    let (deep, mirrored) = (deepened(z), deepened(-z));
    assert_eq!(deep.to_bits() ^ mirrored.to_bits(), 1 << 31);
    let (whole, kept) = (f64::from(z.abs()) * 4_294_967_296.0, f64::from(deep).abs());
    assert!(kept <= (whole - 1.0).max(0.0) && kept + 1.0 + 256.0 >= whole);
}

/// 端の扱いは、どの番号の画素も 2 のべきの面の中へ移す。
#[kani::proof]
fn d3d7_addressing_stays_inside() {
    let log: u32 = kani::any();
    kani::assume(log <= 11);
    let size = 1i64 << log;
    let index: i64 = kani::any();
    let address = match kani::any::<u8>() {
        0 => Address::Wrap,
        1 => Address::Mirror,
        2 => Address::Clamp,
        _ => Address::Border(kani::any()),
    };
    let inside = placed(address, index, size);
    assert!(inside >= 0 && inside < size);
}

/// 消去は、書く桁の外の値を持たず、消さない深度やステンシルの桁を書かない。
#[kani::proof]
#[kani::unwind(1)]
fn d3d7_clears_keep_the_other_part() {
    let format = match kani::any::<u8>() % 3 {
        0 => Deep::Sixteen,
        1 => Deep::ThirtyTwo,
        _ => Deep::Stenciled,
    };
    let z: Option<f32> = kani::any::<bool>().then(kani::any);
    kani::assume(z.is_none_or(|z| (-2.0..=2.0).contains(&z)));
    let stencil: Option<u8> = kani::any::<bool>().then(kani::any);
    let made = format.clearing(z, stencil);
    assert!(made.value & !made.mask == 0);
    if format == Deep::Stenciled {
        assert!(z.is_some() || made.mask & 0xffff_ff00 == 0);
        assert!(stencil.is_some() || made.mask & 0xff == 0);
    } else {
        assert!(z.is_some() || made.mask == 0);
    }
}
