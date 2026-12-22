use super::{Halves, Reach, Vector, read_part};
use crate::Broken;
use crate::bits::Bits;
use crate::bits::tests::pack;
use crate::codes::Tables;

/// 全ての範囲・符号・余りで、差は 1〜16f を隙間なく覆い、足した和は -16f〜16f-1 に巻き戻る。
#[test]
fn vectors_wrap_into_their_reach() -> Result<(), Broken> {
    let tables = Tables::new();
    // 表 B.4 の正の符号。符号の最後のビットが向き。
    let positive = ["01", "001", "0001", "000011", "0000101", "0000100", "0000011", "000001011", "000001010", "000001001", "0000010001", "0000010000", "0000001111", "0000001110", "0000001101", "0000001100"];
    for (extra, width) in (0_u32..).zip(0_usize..=6) {
        let unit = 1_i16 << extra;
        for previous in [-16 * unit, -1, 0, 7, 16 * unit - 1] {
            assert_eq!(read_part(&mut Bits::new(&pack("1")), &tables.motion, extra, previous), Ok(previous));
            let mut size = 0;
            for code in positive {
                for rest in 0..unit {
                    size += 1;
                    let tail = if extra == 0 { String::new() } else { format!("{rest:0width$b}") };
                    for (sign, difference) in [('0', size), ('1', -size)] {
                        let value = read_part(&mut Bits::new(&pack(&format!("{code}{sign}{tail}"))), &tables.motion, extra, previous)?;
                        assert!((-16 * unit..16 * unit).contains(&value), "{previous} + {difference} が {value}");
                        assert_eq!((i32::from(previous) + i32::from(difference) - i32::from(value)) % (32 * i32::from(unit)), 0, "{previous} + {difference} が {value}");
                    }
                }
            }
            assert_eq!(size, 16 * unit);
        }
    }
    assert_eq!(Reach::read(&mut Bits::new(&pack("1000"))), Err(Broken::Header));
    let whole = Reach::read(&mut Bits::new(&pack("1001")))?;
    let half = Reach::read(&mut Bits::new(&pack("0111")))?;
    assert_eq!((whole, half), (Reach { whole: true, extra: 0 }, Reach { whole: false, extra: 6 }));
    let vector = Vector::ZERO.read(&mut Bits::new(&pack("010 0011")), &tables.motion, whole)?;
    assert_eq!(vector, Vector { right: 1, down: -2 });
    assert_eq!(vector.halves(whole), Halves { right: 2, down: -4 });
    assert_eq!(vector.halves(half), Halves { right: 1, down: -2 });
    Ok(())
}
