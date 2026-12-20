//! 解読が止まらない (panic しない) こと、読んだ長さが渡した列と 15 バイトに収まることを
//! 確かめる。接頭辞の読み取りは Kani が全ての入力で証明する (src/proofs.rs)。その後の続きは
//! 記号的に解くと証明器のメモリが足りないため、ここで先頭 3 バイトの全ての組み合わせを
//! 決まった続きと共に、また無作為な列を全ての長さで解読する。

#[cfg(test)]
mod total {
use proptest::prelude::*;
use sake_cpu::decode::{MAX_LEN, decode};

fn check(bytes: &[u8], eip: u32) {
    if let Ok(inst) = decode(bytes, eip) {
        assert!(inst.len > 0, "{bytes:02x?}");
        assert!(usize::from(inst.len) <= bytes.len(), "{bytes:02x?}");
        assert!(inst.len <= MAX_LEN, "{bytes:02x?}");
    }
}

/// 先頭 3 バイトの全ての組み合わせ。続きは 0、全て 1 のビット、SIB と 32 ビットの変位を
/// 呼ぶ 0x25 の三通り。長さは 3 バイトちょうどと 15 バイトの両方。
#[test]
fn every_three_byte_start_decodes_without_panicking() {
    for tail in [0x00u8, 0xFF, 0x25] {
        let mut bytes = [tail; 15];
        for first in 0..=u8::MAX {
            for second in 0..=u8::MAX {
                for third in 0..=u8::MAX {
                    bytes[0] = first;
                    bytes[1] = second;
                    bytes[2] = third;
                    check(&bytes[..3], 0x40_1000);
                    check(&bytes, u32::MAX);
                }
            }
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 50_000, ..ProptestConfig::default() })]

    /// 無作為な 15 バイトの列を、0 から 15 の全ての長さで。
    #[test]
    fn any_bytes_decode_without_panicking(bytes in proptest::array::uniform15(any::<u8>()), eip in any::<u32>()) {
        for len in 0..=bytes.len() {
            check(&bytes[..len], eip);
        }
    }
}
}

/// 解読と実行は命令ごとに `Op` を写すので、`Op` は 28 バイトまで (32 にすると参照実行器が 7% 遅くなった)。
/// 上限そのものを広げても落ちる。
#[test]
fn an_instruction_is_at_most_28_bytes() {
    assert_eq!(sake_cpu::inst::OP_BYTES, 28);
    assert!(core::mem::size_of::<sake_cpu::inst::Op>() <= 28, "{}", core::mem::size_of::<sake_cpu::inst::Op>());
}

#[test]
fn an_instruction_is_built_only_with_a_decodable_length() {
    use sake_cpu::decode::{MAX_LEN, decode};
    use sake_cpu::inst::{Atomicity, Inst};
    let decoded = decode(&[0x90], 0).ok().map(|inst| inst.op);
    let Some(op) = decoded else { panic!("NOP を解読できない") };
    assert_eq!(Inst::new(0, op, Atomicity::Plain), None);
    assert_eq!(Inst::new(MAX_LEN + 1, op, Atomicity::Plain), None);
    for len in 1..=MAX_LEN {
        let inst = Inst::new(len, op, Atomicity::Locked);
        assert_eq!(inst.map(|inst| (inst.len, inst.op, inst.atomicity)), Some((len, op, Atomicity::Locked)));
    }
}
