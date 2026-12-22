//! sake-cpu の解読器を、独立した解読器 (iced-x86) と突き合わせる。
//!
//! sake-cpu は全ての命令を扱うわけではない (扱わない命令は `DecodeError::Unsupported`)。そこで
//! 「iced-x86 が受け付ける命令を全て受け付ける」ではなく、sake-cpu が言い切った答えだけを確かめる:
//!
//! - 解読できた (`Ok`) 命令は、iced-x86 も命令として読み、長さが同じ。
//! - 定義されていない (`Invalid`、#UD) と言った列は、iced-x86 も命令として読まない。
//! - 15 バイトを超える (`TooLong`) と言った列は、iced-x86 も命令として読まない。
//! - 列が途中で終わる (`Short`) と言った列から、iced-x86 も命令を読み切らない。
//!
//! iced-x86 は全ての拡張命令 (CPU の機能) を読む。平らなコードの sake-cpu は、機能で決まる命令を `Unsupported` に
//! する (#UD と決めつけない)。セグメントのあるコードでは、機能の無い CPU で定義されていない形になるものを
//! `Invalid` にする ([`needs_absent_feature`])。
//!
//! 同じ突き合わせを、平らなコードと、セグメントのあるコード (CS の既定の幅が 16 ビットと 32 ビット) に当てる。

extern crate alloc;

use alloc::collections::{BTreeMap, BTreeSet};

use iced_x86::{Decoder, DecoderError, DecoderOptions, Instruction, OpKind, Register};
use proptest::prelude::*;
use sake_cpu::decode::{DecodeError, decode, segmented};
use sake_cpu::inst::{AddrSize, Inst, Op, Target, Trap};
use sake_cpu::segmented::SegReg;
use sake_cpu::segmented::inst::{SegInst, SegOp};

/// 命令の前に置ける接頭辞。
const PREFIXES: [u8; 11] = [0x26, 0x2E, 0x36, 0x3E, 0x64, 0x65, 0x66, 0x67, 0xF0, 0xF2, 0xF3];

/// 接頭辞の後の、命令の番号から始まる列。
fn after_prefixes(bytes: &[u8]) -> &[u8] {
    let skipped = bytes.iter().take_while(|byte| PREFIXES.contains(byte)).count();
    bytes.get(skipped..).unwrap_or_default()
}

/// どの読み方で読むか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Code {
    /// 平らな 32 ビットのコード。
    Flat,
    /// セグメントのあるコード (CS の既定の幅)。
    Segmented(AddrSize),
}

impl Code {
    const ALL: [Code; 3] = [Code::Flat, Code::Segmented(AddrSize::A16), Code::Segmented(AddrSize::A32)];

    /// sake-cpu の答え: 命令の長さと、分かれば iced-x86 と食い違う所。
    fn ours(self, bytes: &[u8], eip: u32, theirs: &Instruction) -> Result<(u8, Option<String>), DecodeError> {
        match self {
            Code::Flat => decode(bytes, eip).map(|inst| (inst.len, flat_target(&inst).and_then(|target| wrong_target(target, theirs)))),
            Code::Segmented(size) => segmented::decode(bytes, eip, size).map(|inst| (inst.len, differs(&inst, theirs))),
        }
    }

    const fn bits(self) -> u32 {
        match self {
            Code::Flat | Code::Segmented(AddrSize::A32) => 32,
            Code::Segmented(AddrSize::A16) => 16,
        }
    }
}

/// 同じ長さの命令の、オペランドのセグメントか分岐先の食い違い。
fn differs(ours: &SegInst, theirs: &Instruction) -> Option<String> {
    let segment = match ours.segment {
        SegReg::Es => Register::ES,
        SegReg::Cs => Register::CS,
        SegReg::Ss => Register::SS,
        SegReg::Ds => Register::DS,
        SegReg::Fs => Register::FS,
        SegReg::Gs => Register::GS,
    };
    let is_memory = |kind: OpKind| {
        matches!(
            kind,
            OpKind::Memory | OpKind::MemorySegSI | OpKind::MemorySegESI | OpKind::MemorySegDI | OpKind::MemorySegEDI
        )
    };
    // LEA は番地だけを求め、セグメントを使わない。
    if theirs.op_kinds().any(is_memory) && theirs.mnemonic() != iced_x86::Mnemonic::Lea && segment != theirs.memory_segment() {
        return Some(format!("セグメント {segment:?}、iced-x86 {:?}", theirs.memory_segment()));
    }
    let (SegOp::Jcc { target, .. }
    | SegOp::Loop { target, .. }
    | SegOp::Jmp { target: Target::Direct(target), .. }
    | SegOp::Call { target: Target::Direct(target), .. }) = ours.op
    else {
        return None;
    };
    wrong_target(target, theirs)
}

/// 平らなコードの命令の、命令の中に書かれた分岐先。
const fn flat_target(ours: &Inst) -> Option<u32> {
    let (Op::Jcc { target, .. } | Op::Loop { target, .. } | Op::Jmp { target: Target::Direct(target) } | Op::Call { target: Target::Direct(target) }) =
        ours.op
    else {
        return None;
    };
    Some(target)
}

/// 分岐先の食い違い。
fn wrong_target(target: u32, theirs: &Instruction) -> Option<String> {
    (theirs.near_branch_target() != u64::from(target)).then(|| format!("分岐先 {target:x}、iced-x86 {:x}", theirs.near_branch_target()))
}

/// 16 ビットのコードの動く CPU に無い機能の命令のうち、機能が無ければ他の命令の定義されていない形になるもの。iced-x86 は読むが、#UD。
///
/// RTM の XABORT・XBEGIN (C6 F8・C7 F8)、AVX の VEX・EVEX (レジスタの形の LES・LDS・BOUND)、XOP (/1 から /7 の POP)。
fn needs_absent_feature(bytes: &[u8]) -> bool {
    match after_prefixes(bytes) {
        [0xC6 | 0xC7, 0xF8, ..] => true,
        [0xC4 | 0xC5 | 0x62, modrm, ..] => *modrm >= 0xC0,
        [0x8F, modrm, ..] => (modrm / 8) % 8 != 0,
        _ => false,
    }
}

/// 突き合わせの食い違い (全ての読み方のうち最初のもの)。
fn mismatch(bytes: &[u8], eip: u32) -> Option<String> {
    Code::ALL.into_iter().find_map(|code| mismatch_in(code, bytes, eip))
}

fn mismatch_in(code: Code, bytes: &[u8], eip: u32) -> Option<String> {
    let mut decoder = Decoder::with_ip(code.bits(), bytes, u64::from(eip), DecoderOptions::NONE);
    let theirs = decoder.decode();
    let error = decoder.last_error();
    let ours = code.ours(bytes, eip, &theirs);
    let agrees = match &ours {
        Ok((len, differs)) => error == DecoderError::None && usize::from(*len) == theirs.len() && differs.is_none(),
        Err(DecodeError::TooLong) => error == DecoderError::InvalidInstruction,
        // iced-x86 は x87 の予約の番号 (D9 D7 など) で ModRM の後の続きを読もうとし、列が ModRM で終われば
        // NoMoreBytes を返す (続きを足せば InvalidInstruction)。sake-cpu は ModRM で定義されていないと分かる。
        Err(DecodeError::Invalid) => {
            let x87 = after_prefixes(bytes).first().is_some_and(|byte| (0xD8..=0xDF).contains(byte));
            error == DecoderError::InvalidInstruction
                || (code != Code::Flat && needs_absent_feature(bytes))
                || (error == DecoderError::NoMoreBytes && (x87 || rejects_completed_mmx_memory_shift(code, bytes, eip)))
        }
        // 続きを求める答えは途中の答えで、続きを足した列の答えを他の場合が確かめる。ここでは、
        // iced-x86 がその列から一つの命令を読み切らないことだけを確かめる (定義されていないと
        // 先に分かる列を、sake-cpu は変位や即値を読み終えるまで続きを求めることがある)。
        Err(DecodeError::Short) => error != DecoderError::None,
        Err(DecodeError::Unsupported) => true,
    };
    (!agrees).then(|| format!("{bytes:02x?}: {code:?}: sake-cpu {ours:?}, iced-x86 {error:?} {:?} (長さ {})", theirs.code(), theirs.len()))
}

/// MMX の即値シフト (0F 71..73) にメモリ宛先はない。iced-x86 は即値まで
/// 求めることがあるので、短い列では補った形も明示的に拒否することを確かめる。
fn rejects_completed_mmx_memory_shift(code: Code, bytes: &[u8], eip: u32) -> bool {
    if bytes.len() >= 15 || !matches!(after_prefixes(bytes), [0x0F, 0x71..=0x73, modrm, ..] if modrm & 0xC0 != 0xC0) {
        return false;
    }
    let mut completed = [0; 15];
    let Some(prefix) = completed.get_mut(..bytes.len()) else { return false };
    prefix.copy_from_slice(bytes);
    let mut decoder = Decoder::with_ip(code.bits(), &completed, u64::from(eip), DecoderOptions::NONE);
    let decoded = decoder.decode();
    decoded.code() == iced_x86::Code::INVALID
        && decoder.last_error() == DecoderError::InvalidInstruction
        && matches!(code.ours(&completed, eip, &decoded), Err(DecodeError::Invalid))
}

#[test]
fn truncated_mmx_immediate_shift_rejects_memory_but_not_register() {
    let no_immediate = [0x0F, 0x71, 0x10];
    let complete_memory = [0x0F, 0x71, 0x10, 0];
    let complete_register = [0x0F, 0x71, 0xD0, 0];
    assert!(matches!(decode(&no_immediate, 0), Err(DecodeError::Invalid)));
    assert!(rejects_completed_mmx_memory_shift(Code::Flat, &no_immediate, 0));
    assert!(mismatch(&no_immediate, 0).is_none());
    assert!(matches!(decode(&complete_memory, 0), Err(DecodeError::Invalid)));
    assert!(mismatch(&complete_memory, 0).is_none());
    assert!(!rejects_completed_mmx_memory_shift(Code::Flat, &complete_register[..3], 0));
    assert!(decode(&complete_register, 0).is_ok());
    assert!(mismatch(&complete_register, 0).is_none());
    // 前置きのある列も同じ (無作為な列の試験が見つけた 36 0F 71 30)。
    for prefix in PREFIXES {
        for opcode in 0x71..=0x73 {
            for modrm in 0..0xC0 {
                let bytes = [prefix, 0x0F, opcode, modrm, 0, 0, 0, 0, 0, 0];
                let found: Vec<String> = (1..=bytes.len()).filter_map(|len| mismatch(&bytes[..len], 0)).collect();
                assert_agrees(&found);
            }
        }
    }
}

/// 接頭辞の付いた 0F の命令を、全ての番号と ModRM の形の代表と、全ての長さで (LOCK 付きの MMX の即値シフトが途中で終わる列を
/// 無作為な列の試験が見つけた: F0 0F 71 10)。
#[test]
fn every_prefixed_two_byte_opcode_agrees_with_iced_at_every_length() {
    let mut found = Vec::new();
    for prefix in PREFIXES {
        for opcode in 0..=u8::MAX {
            for modrm in [0x00u8, 0x10, 0x25, 0x44, 0x84, 0xC0, 0xD0, 0xF8] {
                let mut bytes = [0u8; 15];
                bytes[..4].copy_from_slice(&[prefix, 0x0F, opcode, modrm]);
                for len in 1..=bytes.len() {
                    found.extend(mismatch(&bytes[..len], 0x40_1000));
                }
            }
        }
    }
    assert_agrees(&found);
}

/// セグメントや幅で形の変わるので、平らな命令 ([`SegOp::Flat`]) として読んではならない命令か。
const fn needs_segments(op: &Op) -> bool {
    match op {
        Op::Push { .. }
        | Op::Pop { .. }
        | Op::Pushad
        | Op::Popad
        | Op::Pushf { .. }
        | Op::Popf { .. }
        | Op::Call { .. }
        | Op::Jmp { .. }
        | Op::Jcc { .. }
        | Op::Loop { .. }
        | Op::Ret { .. }
        | Op::Leave
        | Op::Str { .. }
        | Op::Into
        | Op::StoreSegment { .. }
        | Op::LoadSegment { .. } => true,
        // UD2 はどのコードでも同じ #UD。
        Op::Trap(trap) => !matches!(trap, Trap::InvalidOpcode),
        Op::Alu { .. }
        | Op::Test { .. }
        | Op::Mov { .. }
        | Op::MovExtend { .. }
        | Op::Lea { .. }
        | Op::Xchg { .. }
        | Op::Unary { .. }
        | Op::MulDiv { .. }
        | Op::Imul { .. }
        | Op::Shift { .. }
        | Op::DoubleShift { .. }
        | Op::Bit { .. }
        | Op::BitScan { .. }
        | Op::Bswap { .. }
        | Op::Xadd { .. }
        | Op::Cmpxchg { .. }
        | Op::Setcc { .. }
        | Op::Cmov { .. }
        | Op::Lahf
        | Op::Sahf
        | Op::Flag(_)
        | Op::Extend { .. }
        | Op::SignSplit { .. }
        | Op::Xlat { .. }
        | Op::Nop
        | Op::X87(_)
        | Op::Sse(_)
        | Op::Mmx(_)
        | Op::Cpuid
        | Op::Rdtsc => false,
    }
}

/// セグメントのあるコードの全ての番号を読み、扱わない命令がちょうどこの一覧であることと、セグメントや幅で形の変わる命令を
/// 平らな命令として読まないことを確かめる (iced-x86 との比較は「扱わない」という答えをいつも認めるので、ここで数える)。
#[test]
fn segmented_code_leaves_only_the_listed_instructions_unsupported() {
    let mut unsupported = BTreeSet::new();
    let mut read = BTreeSet::new();
    let mut flat = BTreeSet::new();
    for size in [AddrSize::A16, AddrSize::A32] {
        for escape in [None, Some(0x0Fu8)] {
            for prefix in [None, Some(0x66u8)] {
                for opcode in 0..=u8::MAX {
                    if escape.is_none() && (opcode == 0x0F || PREFIXES.contains(&opcode)) {
                        continue;
                    }
                    for modrm in (0..=u8::MAX).step_by(8) {
                        let bytes: Vec<u8> = prefix.into_iter().chain(escape).chain([opcode, modrm]).chain([0; 11]).collect();
                        let name = (escape.is_some(), opcode);
                        match segmented::decode(&bytes, 0, size) {
                            Err(DecodeError::Unsupported) => drop(unsupported.insert(name)),
                            Ok(SegInst { op: SegOp::Flat(op), .. }) if needs_segments(&op) => drop(flat.insert(format!("{bytes:02x?}: {op:?}"))),
                            Ok(_) => drop(read.insert(name)),
                            Err(DecodeError::Invalid | DecodeError::Short | DecodeError::TooLong) => {}
                        }
                    }
                }
            }
        }
    }
    assert_eq!(flat, BTreeSet::new());
    // どの形も扱わない番号。(0F で始まるか、番号)。
    let never: Vec<String> = unsupported.difference(&read).map(|(escape, opcode)| format!("{}{opcode:02X}", if *escape { "0F" } else { "" })).collect();
    // 特権のシステムの命令 (0F00・0F01・0F2x・0F3x など)、記述子を調べる命令 (63・0F02・0F03)、後の時代の命令と空きの番号。
    let listed = "63 0F00 0F01 0F02 0F03 0F04 0F05 0F07 0F08 0F09 0F0A 0F0C 0F0D 0F0E 0F0F 0F19 0F1A 0F1B 0F1C 0F1D 0F1E \
                  0F20 0F21 0F22 0F23 0F24 0F25 0F26 0F27 0F30 0F32 0F33 0F34 0F35 0F36 0F37 0F38 0F39 0F3A 0F3B 0F3C \
                  0F3D 0F3E 0F3F 0F78 0F79 0F7A 0F7B 0F7C 0F7D 0FA6 0FA7 0FAA 0FB8 0FB9 0FC7 0FD0 0FF0 0FFF";
    assert_eq!(never.join(" "), listed);
}

/// 食い違いを、食い違い方 (バイト列を除いた部分) ごとに一つずつ見せる。
fn assert_agrees(found: &[String]) {
    let mut kinds = BTreeMap::new();
    for message in found {
        let kind = message.split_once("]: ").map_or(message.as_str(), |(_, rest)| rest);
        kinds.entry(kind.split(" (").next().unwrap_or(kind).to_owned()).or_insert(message.as_str());
    }
    let shown: Vec<&str> = kinds.values().take(40).copied().collect();
    assert!(found.is_empty(), "{} 件の食い違い ({} 通り):\n{}", found.len(), kinds.len(), shown.join("\n"));
}

/// 先頭 2 バイトの全ての組み合わせに、ModRM・SIB・続きの代表を付ける。列は全ての長さで切る
/// (途中で終わる列の扱いも確かめる)。
#[test]
fn every_two_byte_start_agrees_with_iced() {
    let mut found = Vec::new();
    for tail in [0x00u8, 0xFF, 0x25] {
        for third in [0x00u8, 0x05, 0x25, 0x44, 0x84, 0xC0, 0xF8, 0xFF, 0x0F, 0x66] {
            for first in 0..=u8::MAX {
                for second in 0..=u8::MAX {
                    let mut bytes = [tail; 15];
                    bytes[0] = first;
                    bytes[1] = second;
                    bytes[2] = third;
                    for len in 1..=bytes.len() {
                        found.extend(mismatch(&bytes[..len], 0x40_1000));
                    }
                }
            }
        }
    }
    assert_agrees(&found);
}

/// 0F で始まる命令の、2 バイト目と ModRM の全ての組み合わせ。
#[test]
fn every_two_byte_opcode_and_modrm_agrees_with_iced() {
    let mut found = Vec::new();
    for prefix in [None, Some(0x66u8), Some(0xF3), Some(0xF2)] {
        for opcode in 0..=u8::MAX {
            for modrm in 0..=u8::MAX {
                let mut bytes = vec![0x0F, opcode, modrm];
                if let Some(prefix) = prefix {
                    bytes.insert(0, prefix);
                }
                bytes.resize(15, 0x11);
                found.extend(mismatch(&bytes, 0x40_1000));
            }
        }
    }
    assert_agrees(&found);
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 100_000, ..ProptestConfig::default() })]

    /// 無作為な 15 バイトの列を、全ての長さで。
    #[test]
    fn any_bytes_agree_with_iced(bytes in proptest::array::uniform15(any::<u8>()), eip in any::<u32>()) {
        for len in 0..=bytes.len() {
            let found = mismatch(&bytes[..len], eip);
            prop_assert!(found.is_none(), "{}", found.unwrap_or_default());
        }
    }
}

/// x87 の命令 (D8 から DF) は全て扱う: iced-x86 が読む列は解読でき、iced-x86 が読まない列 (予約の番号) は
/// 扱わない命令 (`Unsupported`) でなく、実機と同じく定義されていない命令 (`Invalid`、#UD) になる。
#[test]
fn every_x87_encoding_is_decoded_or_invalid() {
    let mut found = Vec::new();
    for opcode in 0xD8..=0xDF_u8 {
        for modrm in 0..=u8::MAX {
            let bytes = [opcode, modrm, 0, 0, 0, 0, 0, 0];
            let mut decoder = Decoder::with_ip(32, &bytes, 0x40_1000, DecoderOptions::NONE);
            let theirs = decoder.decode();
            let agrees = match (decode(&bytes, 0x40_1000), decoder.last_error()) {
                (Ok(inst), DecoderError::None) => usize::from(inst.len) == theirs.len(),
                (Err(DecodeError::Invalid), DecoderError::InvalidInstruction) => true,
                _ => false,
            };
            if !agrees {
                found.push(format!("{bytes:02x?}: sake-cpu {:?}, iced-x86 {:?}", decode(&bytes, 0x40_1000), decoder.last_error()));
            }
        }
    }
    assert_agrees(&found);
}
