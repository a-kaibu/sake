use super::{
    ADDRESS_CODES, COEFFICIENT_CODES, MOTION_CODES, PATTERN_CODES, SIZE_C_CODES, SIZE_Y_CODES, TYPE_B_CODES, TYPE_I_CODES, TYPE_P_CODES, Table, Tables,
};
use crate::Broken;
use crate::bits::Bits;

/// 16 ビットの全ての並びで、頭にある符号 (一つだけ) の値を読んでその長さだけ進み、無ければ拒む。
fn check(name: &str, table: &Table, codes: &[(&str, i16)]) {
    for word in 0..=u16::MAX {
        let digits = format!("{word:016b}");
        let data = word.to_be_bytes();
        let mut bits = Bits::new(&data);
        let mut heads = codes.iter().filter(|(code, _)| digits.starts_with(code));
        match heads.next() {
            Some((code, value)) => {
                assert_eq!(heads.next(), None, "{name}: {digits} の頭に二つの符号がある");
                assert_eq!(table.read(&mut bits), Ok(*value), "{name}: {digits}");
                assert_eq!(usize::try_from(bits.left()).ok(), Some(16_usize.saturating_sub(code.len())), "{name}: {digits}");
            }
            None => assert_eq!(table.read(&mut bits), Err(Broken::Code), "{name}: {digits}"),
        }
    }
    for (code, _) in codes {
        // 符号の途中で終わるバイト列は、残りを 0 と見て別の符号に読み替えない。
        let whole = crate::bits::tests::pack(&format!("{code}{}", "0".repeat(16_usize.saturating_sub(code.len()))));
        let cut = whole.get(..code.len() / 8).unwrap_or_default();
        let mut bits = Bits::new(cut);
        assert!(table.read(&mut bits).is_err() || code.len() % 8 == 0 || codes.iter().any(|(other, _)| code.starts_with(other) && other.len() < code.len()), "{name}: {code}");
    }
}

#[test]
fn every_code_reads_back_and_nothing_else_does() {
    let tables = Tables::new();
    check("番地", &tables.address, &ADDRESS_CODES);
    check("I の種類", &tables.type_i, &TYPE_I_CODES);
    check("P の種類", &tables.type_p, &TYPE_P_CODES);
    check("B の種類", &tables.type_b, &TYPE_B_CODES);
    check("印", &tables.pattern, &PATTERN_CODES);
    check("動き", &tables.motion, &MOTION_CODES);
    check("輝度の直流", &tables.size_y, &SIZE_Y_CODES);
    check("色差の直流", &tables.size_c, &SIZE_C_CODES);
    check("係数", &tables.coefficient, &COEFFICIENT_CODES);
}
