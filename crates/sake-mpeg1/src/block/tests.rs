use super::basis::{basis, cosine};
use super::matrices::INTRA;
use super::{Block, Kind, Matrices, ZIGZAG, level, read_difference, read_long};
use crate::Broken;
use crate::bits::Bits;
use crate::bits::tests::pack;
use crate::codes::Tables;

#[test]
fn matrices_default_or_follow_the_stream() -> Result<(), Broken> {
    assert_eq!(Matrices::read(&mut Bits::new(&pack("00")))?, Matrices { intra: INTRA, difference: [16; 64] });
    let list: String = (1..=64).map(|value| format!("{value:08b}")).collect::<Vec<_>>().concat();
    let mut rising = [0; 64];
    rising.iter_mut().zip(1..).for_each(|(value, at)| *value = at);
    assert_eq!(Matrices::read(&mut Bits::new(&pack(&format!("1{list}0"))))?, Matrices { intra: rising, difference: [16; 64] });
    assert_eq!(Matrices::read(&mut Bits::new(&pack(&format!("01{list}"))))?, Matrices { intra: INTRA, difference: rising });
    assert_eq!(Matrices::read(&mut Bits::new(pack(&format!("1{list}")).get(..64).unwrap_or_default())), Err(Broken::Cut));
    Ok(())
}

/// 1 次元の基底は、8 画素のどこでも倍精度の余弦の 2^30 倍を丸めたもの。
#[test]
fn cosines_cover_the_whole_block() {
    for frequency in 0_u8..8 {
        for at in 0_u8..8 {
            let angle = if frequency == 0 { 4.0 } else { f64::from(2 * at + 1) * f64::from(frequency) };
            let exact = libm::round(libm::cos(angle * std::f64::consts::PI / 16.0) * 536_870_912.0);
            let measured = i32::try_from(cosine(usize::from(frequency), usize::from(at))).map(f64::from);
            assert_eq!(measured, Ok(exact), "周波数 {frequency} の {at}");
        }
    }
}

/// 逃げの符号の大きさ 0 は、向きが無いので正の側の係数として足す。
#[test]
fn an_escaped_zero_counts_as_positive() -> Result<(), Broken> {
    let tables = Tables::new();
    let mut read = Block::flat(0);
    // 逃げ・走り 0・大きさ 0 (0x00 0x00) と、ブロックの終わり。
    read.coefficients(&mut Bits::new(&pack("000001 000000 00000000 00000000 10")), &tables, &[16; 64], 8, Kind::Difference)?;
    let mut added = Block::flat(0);
    let (fold, basis) = tables.bases.0.first().ok_or(Broken::Code)?;
    added.add(*fold, basis, level(1, 8, 16));
    assert_eq!(read, added);
    assert_ne!(read, Block::flat(0));
    Ok(())
}

/// 基底は倍精度の余弦の積の 2^17 倍から 1/2 引いて切り捨てた大きさ。
#[test]
fn the_bases_are_the_measured_ones() {
    let cosine = |frequency: u8, at: u8| {
        let scale = if frequency == 0 { std::f64::consts::FRAC_1_SQRT_2 } else { 1.0 };
        scale * libm::cos(f64::from(2 * at + 1) * f64::from(frequency) * std::f64::consts::PI / 16.0) / 2.0
    };
    for vertical in 0..8 {
        for horizontal in 0..8 {
            for row in 0..4 {
                for column in 0..4 {
                    let exact = cosine(vertical, row) * cosine(horizontal, column) * 131_072.0;
                    let size = (exact.abs() - 0.5).floor().max(0.0);
                    let measured = basis(usize::from(vertical), usize::from(horizontal), usize::from(row), usize::from(column));
                    assert!((f64::from(measured) - size.copysign(exact)).abs() < 0.5, "({vertical}, {horizontal}) の ({row}, {column}): {measured} と {exact}");
                }
            }
        }
    }
    let mut places = ZIGZAG;
    places.sort_unstable();
    assert!(places.into_iter().eq(0..64), "{places:?}");
}

#[test]
fn levels_become_odd_towards_zero() {
    for doubled in -511_i16..=511 {
        for scale in 1_i16..=31 {
            for weight in [1_u8, 8, 16, 17, 83, 255] {
                let product = i32::from(doubled) * i32::from(scale) * i32::from(weight);
                if i16::try_from(product).is_err() {
                    continue;
                }
                let size = product.abs() / 16;
                let odd = if size % 2 == 0 { size - 1 } else { size };
                let expected = if product < 0 { -odd } else { odd };
                assert_eq!(i32::from(level(doubled, scale, weight)), expected, "{doubled} * {scale} * {weight}");
            }
        }
    }
    // 積は 16 ビットに巻き戻る: 511 * 31 * 16 = 253456 = 3 * 65536 + 56848 で、56848 - 65536 = -8688。
    assert_eq!(level(511, 31, 16), -543);
}

#[test]
fn a_flat_block_is_flat() {
    for value in -512_i16..=511 {
        assert_eq!(Block::flat(value * 32 + 16).pixels(), [[value; 8]; 8]);
    }
}

#[test]
fn differences_cover_their_range() {
    assert_eq!(read_difference(&mut Bits::new(&[]), 0), Ok(0));
    for size in 1_u32..=8 {
        let most = (1_i16 << size) - 1;
        let values: Vec<_> = (0..=most).map(|code| read_difference(&mut Bits::new(&(code << (16 - size)).to_be_bytes()), size)).collect();
        // 前半は -most から上へ、後半は most まで。
        let half = 1_i16 << (size - 1);
        let expected: Vec<_> = (-most..=-half).chain(half..=most).map(Ok).collect();
        assert_eq!(values, expected, "{size} ビット");
    }
    assert_eq!(read_difference(&mut Bits::new(&[0x7f]), 9), Err(Broken::Cut));
}

#[test]
fn long_sizes_follow_the_table() {
    let read = |bytes: &[u8]| read_long(&mut Bits::new(bytes));
    for value in 1_u8..=127 {
        assert_eq!(read(&[value]), Ok(i16::from(value)));
        assert_eq!(read(&[value.wrapping_neg()]), Ok(-i16::from(value)));
    }
    for value in 128_u8..=255 {
        assert_eq!(read(&[0, value]), Ok(i16::from(value)));
        assert_eq!(read(&[128, value.wrapping_neg()]), Ok(-i16::from(value)));
    }
    assert_eq!(read(&[0]), Err(Broken::Cut));
    assert_eq!(read(&[128]), Err(Broken::Cut));
}
