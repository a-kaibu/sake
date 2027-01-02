//! sake-x64 の解読器を、独立した解読器 (iced-x86) と突き合わせる。
//!
//! sake-x64 は全ての命令を扱うわけではない (扱わない命令は `DecodeError::Unsupported`)。そこで
//! 「iced-x86 が受け付ける命令を全て受け付ける」ではなく、sake-x64 が言い切った答えだけを確かめる:
//!
//! - 解読できた (`Ok`) 命令は、iced-x86 も命令として読み、長さが同じ。
//! - 定義されていない (`Invalid`、#UD) と言った列は、iced-x86 も命令として読まない。
//! - 15 バイトを超える (`TooLong`) と言った列は、iced-x86 も命令として読まない。
//! - 列が途中で終わる (`Short`) と言った列から、iced-x86 も命令を読み切らない。
//!
//! iced-x86 は全ての拡張命令 (CPU の機能) を読む。sake-x64 は CPU の機能の表 (CPUID) を
//! 持たないので、機能で決まる命令は `Unsupported` にする (#UD と決めつけない)。

extern crate alloc;

use iced_x86::{Decoder, DecoderError, DecoderOptions, InstructionInfoFactory, OpAccess};
use proptest::prelude::*;
use sake_harness::decoder::{assert_agrees, two_byte_opcodes, two_byte_starts};
use sake_isa::{Access, Addr64, Cause, MemFault};
use sake_x64::decode::{DecodeError, decode};
use sake_x64::inst::Op;

/// sake-x64 が扱わない、整数と x87 の基本の命令。
const OUTSIDE: [&str; 2] = ["Bswap", "Reservednop"];

/// 0F の命令の前に置く、一つか二つの接頭辞 (REX は最後にあるときだけ働く)。
const PREFIXES: [&[u8]; 17] = [
    &[0x26], &[0x2E], &[0x36], &[0x3E], &[0x64], &[0x65], &[0x66], &[0x67], &[0xF0], &[0xF2], &[0xF3], &[0x40], &[0x48], &[0x4F], &[0xF0, 0x48],
    &[0x66, 0x41], &[0x48, 0x66],
];

/// iced-x86 が命令として読まない列か。途中で終わる列 (64 ビットでは定義されない 06 だけの列など) では続きを求めることがあるので、
/// そのときは 15 バイトまで補った列も読まないことを確かめる。
fn rejected(bytes: &[u8], rip: u64) -> bool {
    let error = |bytes: &[u8]| {
        let mut decoder = Decoder::with_ip(64, bytes, rip, DecoderOptions::NONE);
        (decoder.decode().is_invalid(), decoder.last_error())
    };
    let mut completed = bytes.to_vec();
    completed.resize(15, 0);
    match error(bytes) {
        (true, DecoderError::InvalidInstruction) => true,
        (true, DecoderError::NoMoreBytes) => error(&completed) == (true, DecoderError::InvalidInstruction),
        _ => false,
    }
}

/// sake の CPUID が名乗らない拡張の命令 (iced-x86 の機能の名前)。その拡張の無い CPU と同じく #UD にする。
const ABSENT: [&str; 41] = [
    "CET_SS", "CLZERO", "D3NOW", "D3NOWEXT", "FRED", "HLE_or_RTM", "INVLPGB", "LKGS", "MCOMMIT", "MONITOR", "MONITORX", "MSRLIST", "OSS", "PADLOCK_ACE",
    "PADLOCK_GMI", "PADLOCK_PHE", "PADLOCK_RNG", "PADLOCK_UNDOC", "PCONFIG", "PKU", "RDPRU", "RDTSCP", "RMPQUERY", "RTM", "SERIALIZE", "SEV_ES",
    "SEV_SNP", "SGX1", "SKINIT_or_SVM", "SMAP", "SMM", "SMX", "SSE4A", "SVM", "TDX", "TSE", "TSXLDTRK", "UINTR", "VMX", "WRMSRNS", "XSAVE",
];

/// sake に無い拡張の命令の列か。途中で終わる列は、15 バイトまで補って読む。
fn absent(bytes: &[u8], rip: u64) -> bool {
    let mut completed = bytes.to_vec();
    completed.resize(15, 0);
    let mut decoder = Decoder::with_ip(64, &completed, rip, DecoderOptions::NONE);
    let features = decoder.decode().cpuid_features();
    features.iter().any(|feature| ABSENT.contains(&format!("{feature:?}").as_str()))
}

/// 突き合わせの食い違い。
fn mismatch(bytes: &[u8], rip: u64) -> Option<String> {
    let ours = decode(bytes, rip);
    let mut decoder = Decoder::with_ip(64, bytes, rip, DecoderOptions::NONE);
    let theirs = decoder.decode();
    let error = decoder.last_error();
    let agrees = match ours {
        Ok(inst) => error == DecoderError::None && usize::from(inst.len) == theirs.len(),
        Err(DecodeError::TooLong) => error == DecoderError::InvalidInstruction,
        Err(DecodeError::Invalid) => rejected(bytes, rip) || absent(bytes, rip),
        // 続きを求める答えは途中の答えで、続きを足した列の答えを他の場合が確かめる。ここでは、
        // iced-x86 がその列から一つの命令を読み切らないことだけを確かめる (定義されていないと
        // 先に分かる列を、sake-x64 は変位や即値を読み終えるまで続きを求めることがある)。
        Err(DecodeError::Short) => error != DecoderError::None,
        Err(DecodeError::Unsupported) => true,
    };
    (!agrees).then(|| format!("{bytes:02x?}: sake-x64 {ours:?}, iced-x86 {error:?} {:?} (長さ {})", theirs.code(), theirs.len()))
}

/// 接頭辞の付いた 0F の命令を、全ての番号と ModRM の形の代表と、全ての長さで。
#[test]
fn every_prefixed_two_byte_opcode_agrees_with_iced_at_every_length() {
    let mut found = Vec::new();
    for prefix in PREFIXES {
        for opcode in 0..=u8::MAX {
            for modrm in [0x00u8, 0x10, 0x25, 0x44, 0x84, 0xC0, 0xD0, 0xF8] {
                let mut bytes = [0u8; 15];
                let head = [prefix, &[0x0F, opcode, modrm]].concat();
                bytes[..head.len()].copy_from_slice(&head);
                for len in 1..=bytes.len() {
                    found.extend(mismatch(&bytes[..len], 0x1_4000_1000));
                }
            }
        }
    }
    assert_agrees(&found);
}

/// 演算を最後のバイトで選ぶ 3DNow! (0F 0F) の、全ての演算。
#[test]
fn every_3dnow_operation_agrees_with_iced() {
    let found: Vec<String> = (0..=u8::MAX).filter_map(|operation| mismatch(&[0x0F, 0x0F, 0xC1, operation], 0x1_4000_1000)).collect();
    assert_agrees(&found);
}

/// 先頭 2 バイトの全ての組み合わせを、全ての長さで。
#[test]
fn every_two_byte_start_agrees_with_iced() {
    assert_agrees(&two_byte_starts(|bytes| mismatch(bytes, 0x1_4000_1000)));
}

/// 0F で始まる命令の、2 バイト目と ModRM の全ての組み合わせ。
#[test]
fn every_two_byte_opcode_and_modrm_agrees_with_iced() {
    assert_agrees(&two_byte_opcodes(&[&[], &[0x66], &[0xF3], &[0xF2], &[0x48]], |bytes| mismatch(bytes, 0x1_4000_1000)));
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 100_000, ..ProptestConfig::default() })]

    /// 無作為な 15 バイトの列を、全ての長さで。
    #[test]
    fn any_bytes_agree_with_iced(bytes in proptest::array::uniform15(any::<u8>()), rip in any::<u64>()) {
        for len in 0..=bytes.len() {
            let found = mismatch(&bytes[..len], rip);
            prop_assert!(found.is_none(), "{}", found.unwrap_or_default());
        }
    }

    /// メモリを触る命令は iced-x86 と同じ。読んで書き戻す命令は読み出しの失敗を書き込みとして報せ、そのうち
    /// ずらす命令でないものだけが LOCK を受け付ける。
    #[test]
    fn memory_updates_agree_with_iced(prefix in prop::option::of(prop_oneof![Just(0x66u8), 0x40u8..0x50]), escaped in any::<bool>(), body in proptest::array::uniform12(any::<u8>()), rip in 0u64..0x7FFF_0000_0000) {
        let head: Vec<u8> = prefix.into_iter().chain(escaped.then_some(0x0F)).chain(body).collect();
        let Ok(inst) = decode(&head, rip) else { return Ok(()) };
        let theirs = Decoder::with_ip(64, &head, rip, DecoderOptions::NONE).decode();
        let mut factory = InstructionInfoFactory::new();
        let touched = factory.info(&theirs).used_memory();
        let updates = touched.iter().any(|memory| matches!(memory.access(), OpAccess::ReadWrite | OpAccess::ReadCondWrite));
        prop_assert_eq!(inst.op.writes_back_memory(), updates, "{:02x?} {:?} {:?}", head, theirs.code(), inst.op);
        if let Op::Sse(sse) = inst.op {
            prop_assert_eq!(sse.memory().is_some(), !touched.is_empty(), "{:02x?} {:?}", head, theirs.code());
        }
        let fault = MemFault { addr: Addr64::new(rip), access: Access::Read, cause: Cause::Protection };
        prop_assert_eq!(inst.op.reported(fault).access, if updates { Access::Write } else { Access::Read });
        // LOCK の次に置いた同じ命令 (番地は同じになるよう 1 つ手前から)。
        let locked: Vec<u8> = core::iter::once(0xF0).chain(head.iter().copied()).collect();
        if let Some(before) = rip.checked_sub(1) {
            prop_assert_eq!(inst.op.lockable(), !rejected(&locked, before), "{:02x?} {:?}", head, theirs.code());
            let wanted = if inst.op.lockable() { Ok(inst.op) } else { Err(DecodeError::Invalid) };
            prop_assert_eq!(decode(&locked, before).map(|inst| inst.op), wanted, "{:02x?} {:?}", head, theirs.code());
        }
    }
}

/// 整数と x87 の命令の基本の組 (拡張の機能でないもの) のうち、sake-x64 が扱わないものの全て。遠い分岐、結果の定義されない形 (BSWAP の 16 ビット)、機能で決まる `0F 0D`。
#[test]
fn the_basic_instructions_outside_the_scope_are_these() {
    const BASE: [&str; 21] = [
        "FPU", "FPU287", "FPU387", "MMX", "FXSR", "SSE", "SSE2", "CLFSH",
        "INTEL8086", "INTEL8086_ONLY", "INTEL186", "INTEL286", "INTEL386", "INTEL486", "X64", "CMOV", "CX8", "CMPXCHG16B", "POPCNT", "MULTIBYTENOP", "PAUSE",
    ];
    let mut found = sake_ordered::BTreeSet::new();
    for prefix in [&[][..], &[0x66], &[0xF3], &[0xF2], &[0x48]] {
        for map in [&[][..], &[0x0F]] {
            for (opcode, modrm) in (0..=u8::MAX).flat_map(|opcode| (0..=u8::MAX).map(move |modrm| (opcode, modrm))) {
                let mut bytes = [prefix, map, &[opcode, modrm]].concat();
                bytes.resize(15, 0x11);
                let mut decoder = Decoder::with_ip(64, &bytes, 0, DecoderOptions::NONE);
                let theirs = decoder.decode();
                let base = theirs.cpuid_features().iter().all(|feature| BASE.contains(&format!("{feature:?}").as_str()));
                if base && decoder.last_error() == DecoderError::None && decode(&bytes, 0) == Err(DecodeError::Unsupported) {
                    found.insert(format!("{:?}", theirs.mnemonic()));
                }
            }
        }
    }
    let found: Vec<&str> = found.iter().map(String::as_str).collect();
    assert_eq!(found, OUTSIDE);
}
