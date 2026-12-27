//! iced の解読と比べる。

use iced_x86::{Decoder, DecoderError, DecoderOptions, Instruction, OpKind, Register};
use sake_cpu::decode::{DecodeError, decode, segmented};
use sake_cpu::inst::{AddrSize, Inst, Op, Target};
use sake_cpu::segmented::SegReg;
use sake_cpu::segmented::inst::{SegInst, SegOp};
use sake_harness::decoder::LEGACY_PREFIXES;

/// BMI1 と LZCNT の無い CPU の読み方 (F3 つきの BSF・BSR は、BSF・BSR のまま)。
pub(super) const CPU: u32 = DecoderOptions::NO_MPFX_0FBC | DecoderOptions::NO_MPFX_0FBD;

/// 接頭辞の後の、命令の番号から始まる列。
pub(super) fn after_prefixes(bytes: &[u8]) -> &[u8] {
    let skipped = bytes.iter().take_while(|byte| LEGACY_PREFIXES.contains(byte)).count();
    bytes.get(skipped..).unwrap_or_default()
}

/// どの読み方で読むか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Code {
    /// 平らな 32 ビットのコード。
    Flat,
    /// セグメントのあるコード (CS の既定の幅)。
    Segmented(AddrSize),
}

impl Code {
    pub(super) const ALL: [Code; 3] = [Code::Flat, Code::Segmented(AddrSize::A16), Code::Segmented(AddrSize::A32)];

    /// sake-cpu の答え: 命令の長さと、分かれば iced-x86 と食い違う所。
    pub(super) fn ours(self, bytes: &[u8], eip: u32, theirs: &Instruction) -> Result<(u8, Option<String>), DecodeError> {
        match self {
            Code::Flat => decode(bytes, eip).map(|inst| (inst.len, flat_target(&inst).and_then(|target| wrong_target(target, theirs)))),
            Code::Segmented(size) => segmented::decode(bytes, eip, size).map(|inst| (inst.len, differs(&inst, theirs))),
        }
    }

    pub(super) const fn bits(self) -> u32 {
        match self {
            Code::Flat | Code::Segmented(AddrSize::A32) => 32,
            Code::Segmented(AddrSize::A16) => 16,
        }
    }
}

/// 同じ長さの命令の、オペランドのセグメントか分岐先の食い違い。
pub(super) fn differs(ours: &SegInst, theirs: &Instruction) -> Option<String> {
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
pub(super) const fn flat_target(ours: &Inst) -> Option<u32> {
    let (Op::Jcc { target, .. } | Op::Loop { target, .. } | Op::Jmp { target: Target::Direct(target) } | Op::Call { target: Target::Direct(target) }) =
        ours.op
    else {
        return None;
    };
    Some(target)
}

/// 分岐先の食い違い。
pub(super) fn wrong_target(target: u32, theirs: &Instruction) -> Option<String> {
    (theirs.near_branch_target() != u64::from(target)).then(|| format!("分岐先 {target:x}、iced-x86 {:x}", theirs.near_branch_target()))
}

/// 16 ビットのコードの動く CPU に無い機能の命令のうち、機能が無ければ他の命令の定義されていない形になるもの。iced-x86 は読むが、#UD。
///
/// RTM の XABORT・XBEGIN (C6 F8・C7 F8)、AVX の VEX・EVEX (レジスタの形の LES・LDS・BOUND)、XOP (/1 から /7 の POP)。
pub(super) fn needs_absent_feature(bytes: &[u8]) -> bool {
    match after_prefixes(bytes) {
        [0xC6 | 0xC7, 0xF8, ..] => true,
        [0xC4 | 0xC5 | 0x62, modrm, ..] => *modrm >= 0xC0,
        [0x8F, modrm, ..] => (modrm / 8) % 8 != 0,
        _ => false,
    }
}

/// 突き合わせの食い違い (全ての読み方のうち最初のもの)。
pub(super) fn mismatch(bytes: &[u8], eip: u32) -> Option<String> {
    Code::ALL.into_iter().find_map(|code| mismatch_in(code, bytes, eip))
}

pub(super) fn mismatch_in(code: Code, bytes: &[u8], eip: u32) -> Option<String> {
    let mut decoder = Decoder::with_ip(code.bits(), bytes, u64::from(eip), CPU);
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
pub(super) fn rejects_completed_mmx_memory_shift(code: Code, bytes: &[u8], eip: u32) -> bool {
    if bytes.len() >= 15 || !matches!(after_prefixes(bytes), [0x0F, 0x71..=0x73, modrm, ..] if modrm & 0xC0 != 0xC0) {
        return false;
    }
    let mut completed = [0; 15];
    let Some(prefix) = completed.get_mut(..bytes.len()) else { return false };
    prefix.copy_from_slice(bytes);
    let mut decoder = Decoder::with_ip(code.bits(), &completed, u64::from(eip), CPU);
    let decoded = decoder.decode();
    decoded.code() == iced_x86::Code::INVALID
        && decoder.last_error() == DecoderError::InvalidInstruction
        && matches!(code.ours(&completed, eip, &decoded), Err(DecodeError::Invalid))
}
