//! 比べる相手と、相手ごとに定まらない所。

use super::*;

/// 試験を動かす CPU の作り手。
#[must_use]
pub fn vendor() -> Vendor {
    let leaf = std::arch::x86_64::__cpuid(0);
    if [leaf.ebx, leaf.edx, leaf.ecx].map(u32::to_le_bytes).concat() == b"GenuineIntel" { Vendor::Intel } else { Vendor::Amd }
}

/// 比べる相手。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Peer {
    /// この CPU。
    Cpu(Vendor),
    /// 形式意味論の模型 (sail-x86)。仕様書が定めていないことは、実 CPU と違う答えを選ぶ。
    Model(Vendor),
}

impl Peer {
    pub(super) const fn intel(self) -> bool {
        matches!(self, Peer::Cpu(Vendor::Intel) | Peer::Model(Vendor::Intel))
    }

    pub(super) const fn model(self) -> bool {
        matches!(self, Peer::Model(_))
    }

    /// 命令の後の FOP・FIP・FDP を比べられるか。AMD の CPU は命令のたびに FOP・FDP を書き、例外が待つ時しか載せも控えもしない。
    /// メモリに触れない x87 の命令の後の値は、仕様書が定めていない (模型は 0 にする)。
    pub(super) fn pointers(self, op: Option<Op>) -> bool {
        match self {
            Peer::Cpu(vendor) => vendor == Vendor::Intel && x87::keeps_pointers(),
            Peer::Model(vendor) => vendor == Vendor::Intel && !matches!(op, Some(Op::X87 { mem: None, .. })),
        }
    }

    /// 参照実行器が `want` で止まったとき、`got` も正しい止まり方か。
    pub(super) fn accepts(self, op: Option<Op>, bytes: &[u8], got: Stop, want: Stop) -> bool {
        // AMD の CPU は、FS・GS の基底を足す前の番地も正準であることを求める。
        let segment = !self.intel() && prefixed(bytes, &[0x64, 0x65]) && got == Stop::Protection && matches!(want, Stop::Page(0xFFFF_8000_0000_0000..));
        // 一つの命令が二つの例外に当たるとき、どちらになるかを仕様書は定めていない。sake-x64 は実 CPU に合わせる:
        // 揃っていない番地の #GP は正準でない番地の #SS より先で、15 バイトを越える命令は LOCK の #UD ではなく #GP。
        let order = self.model() && matches!((want, got), (Stop::Protection, Stop::Stack | Stop::Invalid) | (Stop::Stack, Stop::Protection));
        // CMPS の両方のメモリが失敗するとき、Intel の CPU は RDI の側を、AMD の CPU は RSI の側を先に読む。
        let fails = |stop| matches!(stop, Stop::Page(_) | Stop::Protection | Stop::Stack);
        let source_first = !self.intel() && matches!(op, Some(Op::Str { op: StrOp::Cmps, .. })) && fails(want) && fails(got);
        got == want || segment || order || source_first
    }

    /// 仕様書が定めていないので、この相手とは比べないフラグ。
    pub(super) fn undefined(self, inst: Option<Inst>, before: &Cpu, after: &Cpu) -> u32 {
        match inst.map(|inst| inst.op) {
            // 幅以上の数の SHL・SHR の CF。
            Some(Op::Shift { op: Shift::Shl | Shift::Shr, width, count, .. }) if self.model() => {
                let count = match count {
                    Count::Imm(count) => count,
                    Count::Cl => before.reg(Reg::Rcx) as u8,
                };
                if u32::from(count & 31) >= width.bits() { Flags::CF } else { 0 }
            }
            // REP の比べる命令の途中のフラグ。実 CPU は前の値を保ち、模型は最後に比べた値を見せる。
            Some(Op::Str { op: StrOp::Cmps | StrOp::Scas, rep: Rep::Rep | Rep::Repne, .. }) if self.model() && before.rip == after.rip => Flags::STATUS,
            _ => 0,
        }
    }
}

/// 0F 01 で ModRM の mod が 3 の命令か、0F 78・79 (仮想化の VMREAD・VMWRITE と、AMD の SSE4a) か。接頭辞は飛ばして見る。
pub(super) fn machine_extension(bytes: &[u8]) -> bool {
    let opcode = bytes.iter().skip_while(|byte| matches!(byte, 0x26 | 0x2E | 0x36 | 0x3E | 0x40..=0x4F | 0x64..=0x67 | 0xF0 | 0xF2 | 0xF3));
    matches!(opcode.copied().take(3).collect::<Vec<_>>()[..], [0x0F, 0x01, 0xC0..=0xFF] | [0x0F, 0x78 | 0x79, ..])
}

/// 定義されていない表を指す VEX の命令のうち、15 バイトの上限に届きうるもの (接頭辞が 5 つ以上)。定義の無い表の命令の長さは
/// CPU ごとに違い (手元の Intel は表の番号の下の 2 ビットが 3 なら即値を数えて #GP)、#UD か #GP かが決まらない。
pub(super) fn reserved_vex_at_limit(bytes: &[u8]) -> bool {
    let prefixes = bytes.iter().take_while(|byte| matches!(byte, 0x26 | 0x2E | 0x36 | 0x3E | 0x40..=0x4F | 0x64..=0x67 | 0xF0 | 0xF2 | 0xF3)).count();
    prefixes >= 5 && matches!(bytes.get(prefixes..), Some([0xC4, map, ..]) if !(1..=3).contains(&(map & 0x1F)))
}

/// セグメントの接頭辞の付いた、0F 00 か 0F 01 のメモリの形か。#GP を肩代わりする Linux の接頭辞の扱いは版で替わり、
/// 7.0 は CS の接頭辞でカーネルから戻らなくなる (CVE-2026-99186) ので、実 CPU では動かさない。
pub(super) fn segment_prefixed_system(bytes: &[u8]) -> bool {
    let is_prefix = |byte: &&u8| matches!(byte, 0x26 | 0x2E | 0x36 | 0x3E | 0x40..=0x4F | 0x64..=0x67 | 0xF0 | 0xF2 | 0xF3);
    let segment = bytes.iter().take_while(is_prefix).any(|byte| matches!(byte, 0x26 | 0x2E | 0x36 | 0x3E | 0x64 | 0x65));
    let opcode: Vec<u8> = bytes.iter().skip_while(is_prefix).copied().take(3).collect();
    segment && matches!(opcode[..], [0x0F, 0x00 | 0x01, 0x00..=0xBF])
}

/// 接頭辞を除いた 0F の命令のうち、AMD の CPU が Intel と違う答えを返すもの。
/// - LOCK の付いた 0F 00 から 03 は無視して実行し、0F 20・22 は CR8 を指す (#UD でなく実行か #GP)。
/// - REX.W の付いた LSS・LFS・LGS は、AMD の CPU が 32 ビットのオフセットとして読む。
/// - REX.W の付いた遠い分岐と呼び出し (FF /3・/5) は、AMD の CPU が 32 ビットのオフセットとして読む。
/// - 64 ビットの SYSEXIT (0F 35) は #GP でなく #UD。
pub(super) fn amd_system(bytes: &[u8]) -> bool {
    let is_prefix = |byte: &&u8| matches!(byte, 0x26 | 0x2E | 0x36 | 0x3E | 0x40..=0x4F | 0x64..=0x67 | 0xF0 | 0xF2 | 0xF3);
    let locked = bytes.iter().take_while(is_prefix).any(|byte| *byte == 0xF0);
    let opcode: Vec<u8> = bytes.iter().skip_while(is_prefix).copied().take(2).collect();
    let wide = bytes.iter().take_while(is_prefix).last().is_some_and(|byte| matches!(byte, 0x48..=0x4F));
    matches!(opcode[..], [0x0F, 0x35]) || wide && matches!(opcode[..], [0xFF, modrm] if matches!(modrm >> 3 & 7, 3 | 5)) || wide && matches!(opcode[..], [0x0F, 0xB2 | 0xB4 | 0xB5]) || locked && matches!(opcode[..], [0x0F, 0x00..=0x03 | 0x20 | 0x22])
}

/// CPU の作り手や機能で意味の変わる命令か。sake-x64 は Intel の意味に従い、機能は CPUID で名乗るものだけを持つ。
pub(super) fn differs_by_cpu(op: Op, bytes: &[u8], peer: Peer) -> bool {
    let intel = peer.intel();
    let rep = prefixed(bytes, &[0xF3]);
    match op {
        // 仕様書の模型は BMI1・BMI2・LZCNT を持たない (F3 の付いた BSF・BSR として実行し、VEX は #UD)。
        Op::Bits(op, ..) => peer.model() && op != Bmi::Popcnt,
        // 仕様書の模型は AVX を持たない。
        Op::Avx(Avx::Float { op: Float::Rcp | Float::Rsqrt, .. }) => peer != Peer::Cpu(Vendor::Intel),
        Op::Avx(_) => peer.model(),
        // F3 と REX.B のついた 90 は、Intel では PAUSE、AMD では R8 との交換。
        Op::Nop | Op::Xchg { .. } => rep && !intel,
        // 作り手で違うもの (FS・GS の番地は `Peer::accepts` を見る):
        // - 0x66 のついた MOVSXD が読むのは、Intel では 2 バイト、AMD では 4 バイト。
        // - AMD は、途中で止まった REP の比べる命令のフラグを最後の一回のものにする。
        // - 近い分岐の 0x66 と、正準でない分岐先の例外の場所。DPPS・DPPD の和を足す順 (NaN が二つあるとき残る方)。
        Op::MovExtend { sign: sake_isa::Sign::Signed, from: Width::W16, width: Width::W16, .. }
        | Op::Str { op: StrOp::Cmps | StrOp::Scas, rep: Rep::Rep | Rep::Repne, .. }
        | Op::Branch(Branch::Call { .. }
        | Branch::Jmp { .. }
        | Branch::Jcc { .. }
        | Branch::Loop { .. }
        | Branch::Ret { .. }) | Op::Sse(Sse::DotProduct { .. }) => !intel,
        // 仕様書が答えを一つに定めていないので、Intel の CPU とだけ比べるもの: 幅を越える数の 16 ビットの SHLD・SHRD の結果、
        // 逆数の近似の値、MASKMOVDQU・MASKMOVQ の選ばないバイトの例外とその順、FXSAVE・FXRSTOR の予約の欄と FIP・FDP (模型から作った
        // C++ は、XMM8 から XMM15 も読み書きしない)。
        Op::DoubleShift { width: Width::W16, .. }
        | Op::Mmx { op: Mmx::MaskedStore { .. }, .. }
        | Op::Sse(Sse::Binary { op: Binary::Float(Float::Rcp | Float::Rsqrt, _), .. } | Sse::MaskedStore { .. } | Sse::SaveAll { .. } | Sse::RestoreAll { .. }) => {
            peer != Peer::Cpu(Vendor::Intel)
        }
        // 32 ビットの形の予約の欄に書く値を仕様書は定めていない (実 CPU は 1 を並べ、模型は 0 にする)。
        Op::X87 { op: X87::StoreEnv(_, layout) | X87::Save(_, layout), .. } => !peer.pointers(Some(op)) || peer.model() && layout == Layout::Bits32,
        // SS への MOV の直後は一命令ごとのトラップが起きず、次の命令まで走るので、一命令ずつは比べられない。
        Op::Cpuid | Op::Rdtsc | Op::Syscall | Op::Trap(Trap::Interrupt(_)) | Op::Selector(SelectorMove::Load { dst: SegReg::Ss, .. }) => true,
        // 模型にはセグメントレジスタと記述子の表が無い。AMD の CPU は、空のセレクタを読み込んでも FS・GS の基底を残すことがある。
        Op::Selector(_) | Op::Stack(Stack::PushSelector { .. } | Stack::PopSelector { .. }) => peer.model() || !intel,
        _ => false,
    }
}

/// レジスタのうち比べるビット。
///
/// 32 ビットの番地の REP の命令が一回も進まずに終わる (ECX が 0 か、最初の一回が失敗する) とき、Intel の CPU は RCX・RSI・RDI の上の
/// 32 ビットを 0 にすることがあり、AMD の CPU はしない。仕様書はどちらとも定めていないので、下の 32 ビットだけを比べる。
pub(super) fn known(inst: Option<Inst>, before: &Cpu, got: Stop) -> impl Fn(Reg) -> u64 {
    let narrow = matches!(inst, Some(Inst { op: Op::Str { rep, addr: AddrSize::A32, .. }, .. }) if rep != Rep::None);
    let still = narrow && (got != Stop::Done || low32(before.reg(Reg::Rcx)) == 0);
    move |reg| if still && matches!(reg, Reg::Rcx | Reg::Rsi | Reg::Rdi) { 0xFFFF_FFFF } else { u64::MAX }
}

/// 番号の前に、`wanted` のどれかの接頭辞があるか。
fn prefixed(bytes: &[u8], wanted: &[u8]) -> bool {
    bytes.iter().take_while(|byte| matches!(byte, 0x26 | 0x2E | 0x36 | 0x3E | 0x40..=0x4F | 0x64..=0x67 | 0xF0 | 0xF2 | 0xF3)).any(|byte| wanted.contains(byte))
}
