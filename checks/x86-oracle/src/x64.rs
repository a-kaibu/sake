//! 64 ビットの参照実行器 (sake-x64) と、実 CPU か形式意味論の模型との差分試験。
//!
//! 無作為なバイト列と無作為な状態で一命令ずつ両方に実行させ、止まった理由、全てのレジスタ、RIP、フラグ (仕様が定めていない
//! ビットを除く)、メモリを比べる。命令の種類を手で並べないので、解読できる命令は全て同じ試験に入る。

use std::collections::BTreeMap;

use sake_cpu::Flags;
use sake_cpu::alu::{Shift, low32};
use sake_cpu::inst::sse::Float;
use sake_cpu::inst::mmx::Mmx;
use sake_cpu::inst::x87::{Layout, X87};
use sake_cpu::sse::Mxcsr;
use sake_harness::decoder::LEGACY_PREFIXES;
use sake_isa::{Access, Addr64, Bus, Cause, MemFault};
use sake_x64::decode::{DecodeError, decode};
use sake_x64::exec::{Exit, step};
use sake_x64::inst::sse::{Binary, Sse};
use sake_x64::inst::{AddrSize, Base, Branch, Count, Inst, MemRef, Op, Place, Rep, Seg, Stack, StrOp, Target, Trap, Value};
use sake_x64::{Cpu, High, Reg, Width, XmmReg, canonical};
use crate::PAGE;
use crate::sail::{Sail, Vendor};
use crate::traced::{CODE, DATA, FROZEN, MAPS, State, Stop, Traced, X87State};
use crate::x87;

mod three_byte;

/// 一つの試験で比べる命令の数。
const CASES: u64 = 400_000;
/// 比べるフラグ: 状態、DF、NT、AC、ID。TF は一命令ずつ進めるために OS が使い、IF と RF は利用者のものでない。
const COMPARED: u32 = Flags::STATUS | Flags::DF | 1 << 14 | 1 << 18 | 1 << 21;

/// 利用者のコードは変えられるが、ptrace では変えられないフラグ (NT・ID)。
const KEPT: u32 = 1 << 14 | 1 << 21;

/// XMM レジスタの番号。
const XMM: [u8; 16] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15];

/// 決定的な乱数列に、値の選び方を足す。
struct Rng(sake_harness::Rng);

impl Rng {
    fn below(&mut self, n: u64) -> u64 {
        self.0.below(n)
    }

    fn pick<T: Copy>(&mut self, items: &[T]) -> T {
        items[usize::try_from(self.below(items.len() as u64)).unwrap()]
    }

    /// 境界の値に寄せた 64 ビットの値。
    fn value(&mut self) -> u64 {
        const EDGES: [u64; 18] = [
            0, 1, 2, 0x7F, 0x80, 0xFF, 0x7FFF, 0x8000, 0xFFFF, 0x7FFF_FFFF, 0x8000_0000, 0xFFFF_FFFF, 0x1_0000_0000, 0x7FFF_FFFF_FFFF, 0x8000_0000_0000,
            1 << 63, u64::MAX - 1, u64::MAX,
        ];
        match self.below(8) {
            0 | 1 => self.pick(&EDGES),
            2 => self.0.next() & 0xFF,
            3 => self.0.next() & 0xFFFF_FFFF,
            4 => Width::W32.sign_extend(self.0.next()),
            _ => self.0.next(),
        }
    }

    /// XMM の 64 ビットの欄: 倍精度一つか単精度二つの特別な値と近い数、または整数の値。
    fn lanes(&mut self) -> u64 {
        const DOUBLES: [f64; 9] = [0.0, 1.0, 1.5, 0.5, f64::INFINITY, f64::MAX, f64::MIN_POSITIVE, 2_147_483_648.0, 9_223_372_036_854_775_808.0];
        const SINGLES: [f32; 9] = [0.0, 1.0, 1.5, 0.5, f32::INFINITY, f32::MAX, f32::MIN_POSITIVE, 2_147_483_648.0, 9_223_372_036_854_775_808.0];
        // 特別な値から数え上げで少し動かすと、非正規化数・NaN・範囲の端になる。
        let near = |rng: &mut Rng| rng.below(5).wrapping_sub(2);
        match self.below(4) {
            0 => {
                let value = self.pick(&DOUBLES).to_bits().wrapping_add(near(self));
                value ^ (self.below(2) << 63)
            }
            1 => (0..2).fold(0, |value, _| {
                let single = u64::from(self.pick(&SINGLES).to_bits()).wrapping_add(near(self)) & 0xFFFF_FFFF;
                value << 32 | (single ^ (self.below(2) << 31))
            }),
            _ => self.value(),
        }
    }

    /// メモリのオペランドが指す番地: ほとんどは読み書きする頁で、頁の境、読むだけの頁、無い頁、正準の範囲の端も選ぶ。
    fn address(&mut self) -> u64 {
        let near = |rng: &mut Rng, at: u64| at.wrapping_add(rng.below(48)).wrapping_sub(24);
        match self.below(16) {
            0 => near(self, DATA.at),
            1 => near(self, FROZEN.at),
            2 => near(self, FROZEN.at + FROZEN.len as u64),
            3 => near(self, 1 << 47),
            4 => near(self, 0xFFFF_8000_0000_0000),
            5 => self.value(),
            6 | 7 => (DATA.at + 0x100 + self.below(0x3E00)) & !15,
            _ => DATA.at + 0x100 + self.below(0x3E00),
        }
    }
}

/// 無作為な命令の列: 接頭辞を 0 から 3 つ、番号、続き。
fn bytes(rng: &mut Rng) -> [u8; 15] {
    let mut head = Vec::new();
    for _ in 0..rng.pick(&[0, 0, 0, 1, 1, 2, 3]) {
        head.push(rng.pick(&LEGACY_PREFIXES));
    }
    if rng.0.chance() {
        head.push(0x40 | rng.below(16) as u8);
        // REX の後に他の接頭辞があれば、REX は働かない。
        if rng.below(16) == 0 {
            head.push(rng.pick(&LEGACY_PREFIXES));
        }
    }
    three_byte::escape(rng, &mut head);
    let mut bytes: [u8; 15] = std::array::from_fn(|_| rng.0.byte());
    bytes[..head.len()].copy_from_slice(&head);
    // 続きは変位と即値になる。小さい数だと RIP 相対が命令の頁に当たり、0 と -1 は境界の値。
    let fill = rng.pick(&[None, None, Some(0u8), Some(0xFF)]);
    if let Some(fill) = fill {
        for byte in bytes.iter_mut().skip(head.len() + 3) {
            *byte = fill;
        }
    }
    bytes
}

/// 命令の明示のメモリのオペランド。
const fn memory(op: Op) -> Option<MemRef> {
    let place = match op {
        Op::Alu { dst, src, .. } | Op::Mov { dst, src, .. } => match (dst, src) {
            (Place::Mem(_), _) | (_, Value::Imm(_)) => dst,
            (_, Value::Place(src)) => src,
        },
        Op::Test { a, .. } | Op::Xchg { a, .. } | Op::Imul { a, .. } => a,
        Op::Unary { dst, .. }
        | Op::Shift { dst, .. }
        | Op::DoubleShift { dst, .. }
        | Op::Xadd { dst, .. }
        | Op::Cmpxchg { dst, .. }
        | Op::Setcc { dst, .. }
        | Op::Stack(Stack::Pop { dst, .. })
        | Op::Bit { base: dst, .. } => dst,
        Op::MovExtend { src, .. } | Op::MulDiv { src, .. } | Op::BitScan { src, .. } | Op::Popcnt { src, .. } | Op::Cmov { src, .. } => src,
        Op::Stack(Stack::Push { src: Value::Place(place), .. }) | Op::Branch(Branch::Call { target: Target::Indirect(place) } | Branch::Jmp { target: Target::Indirect(place) }) => place,
        Op::CmpxchgPair { mem, .. } => Place::Mem(mem),
        Op::Sse(op) => return op.memory(),
        Op::X87 { mem, .. } | Op::Mmx { mem, .. } => return mem,
        _ => return None,
    };
    if let Place::Mem(mem) = place { Some(mem) } else { None }
}

/// 参照実行器の x87 の状態を、FXSAVE の 64 ビットの形の欄にする。
fn x87_state(cpu: &Cpu) -> X87State {
    let fpu = &cpu.fpu;
    let tags = (0..8).filter(|at| fpu.tags() >> (2 * at) & 3 != 3).fold(0, |tags, at| tags | 1 << at);
    let wide = |high: u32, low: u32| u64::from(high) << 32 | u64::from(low);
    X87State {
        control: fpu.control(),
        status: fpu.status(),
        tags,
        opcode: fpu.last_opcode,
        ip: wide(cpu.fpu_high.ip, fpu.last_ip),
        data: wide(cpu.fpu_high.data, fpu.last_data),
        stack: fpu.stack().map(sake_cpu::f80::F80::to_bytes),
    }
}

/// 無作為な状態。命令 `inst` のメモリのオペランドが [`Rng::address`] を指すように、基準のレジスタを合わせる。
fn state(rng: &mut Rng, inst: Option<Inst>) -> Cpu {
    let mut cpu = Cpu::new(CODE.at);
    for reg in Reg::ALL {
        let value = if rng.0.chance() { rng.value() } else { rng.address() };
        cpu.set_reg(reg, value);
    }
    let bits = u32::try_from(rng.0.next() & 0xFFFF_FFFF).unwrap();
    cpu.flags = Flags::INITIAL.with(sake_cpu::Masked { mask: Flags::STATUS | Flags::DF, value: bits });
    // OS は、利用者の番地の範囲 (最後の頁の手前) の外の FS・GS の基底を受け付けない。
    let mut base = || Some(rng.value()).filter(|base| *base < (1 << 47) - PAGE as u64).unwrap_or(0x1000);
    (cpu.fs_base, cpu.gs_base) = (base(), base());
    // 半分は全ての例外を隠す。
    let control = u16::try_from(rng.0.next() & 0xFFFF).unwrap();
    cpu.mxcsr = Mxcsr::from_bits(if rng.0.chance() { control | 0x1F80 } else { control });
    cpu.fpu = sake_harness::x87_state(&mut rng.0);
    // CPU は載せる時に FIP と FDP を正規形へ直すので、始めから正規形の番地にする。
    let mut high = || (rng.value().cast_signed() << 16 >> 48) as u32;
    cpu.fpu_high = High { ip: high(), data: high() };
    for reg in XMM {
        let value = (0..2).fold(0, |value, _| value << 64 | u128::from(rng.lanes()));
        cpu.set_xmm(XmmReg::from_bits(reg), value);
    }
    if rng.below(8) != 0 {
        cpu.set_reg(Reg::Rsp, rng.address());
    }
    let Some(inst) = inst else { return cpu };
    match inst.op {
        Op::Str { .. } | Op::Xlat { .. } => {
            for reg in [Reg::Rsi, Reg::Rdi, Reg::Rbx] {
                cpu.set_reg(reg, rng.address());
            }
            cpu.set_reg(Reg::Rcx, rng.pick(&[0, 1, 2, 0x1_0000_0000, 0x1_0000_0001, u64::MAX]));
        }
        Op::CmpxchgPair { .. } if rng.0.chance() => {
            // 半分は比べる値をメモリ (下で同じ模様に埋める) と同じにする。
            cpu.set_reg(Reg::Rax, PATTERN);
            cpu.set_reg(Reg::Rdx, PATTERN);
        }
        _ => {}
    }
    if let Some(MemRef { seg, base: Base::Reg(base), index, disp, addr }) = memory(inst.op)
        && rng.below(8) != 0
    {
        let segment = match seg {
            Seg::Flat => 0,
            Seg::Fs => cpu.fs_base,
            Seg::Gs => cpu.gs_base,
        };
        let index = index.filter(|(index, _)| *index != base).map_or(0, |(index, scale)| cpu.reg(index) << scale);
        let at = rng.address().wrapping_sub(segment).wrapping_sub(index).wrapping_sub(disp);
        cpu.set_reg(base, if addr == AddrSize::A32 { at & 0xFFFF_FFFF } else { at });
    }
    cpu
}

/// データの頁の始めの半分を埋める模様 (後ろの半分は番地ごとに違う値)。
const PATTERN: u64 = 0x8182_8384_8586_8788;

/// 参照実行器から見たメモリ。
#[derive(Clone)]
struct Model([Vec<u8>; MAPS.len()]);

impl Model {
    fn fill(rng: &mut Rng, code: &[u8]) -> Model {
        let mut model = Model(MAPS.map(|map| (0..map.len).map(|_| rng.0.byte()).collect()));
        for (at, byte) in model.0[1].iter_mut().enumerate().take(DATA.len / 2) {
            *byte = PATTERN.to_le_bytes()[at % 8];
        }
        model.set_code(code);
        model
    }

    fn set_code(&mut self, code: &[u8]) {
        self.0[0][..code.len()].copy_from_slice(code);
    }

    /// 一バイトの場所。`access` が許されなければ、CPU が報せる失敗。
    fn byte(&mut self, addr: u64, access: Access) -> Result<&mut u8, MemFault<Addr64>> {
        let fault = |cause| MemFault { addr: Addr64::new(addr), access, cause };
        for (map, page) in MAPS.iter().zip(&mut self.0) {
            if let Some(at) = map.offset(addr) {
                let allowed = match access {
                    Access::Read => true,
                    Access::Write => map.write,
                    Access::Execute => map.execute,
                };
                return if allowed { Ok(&mut page[at]) } else { Err(fault(Cause::Protection)) };
            }
        }
        Err(fault(Cause::NotPresent))
    }

    fn read(&mut self, addr: Addr64, out: &mut [u8], access: Access) -> Result<(), MemFault<Addr64>> {
        for (at, byte) in (0u64..).zip(out) {
            *byte = *self.byte(addr.wrapping_add(at).get(), access)?;
        }
        Ok(())
    }
}

impl Bus<Addr64> for Model {
    fn load(&mut self, addr: Addr64, out: &mut [u8]) -> Result<(), MemFault<Addr64>> {
        self.read(addr, out, Access::Read)
    }

    fn fetch(&mut self, addr: Addr64, out: &mut [u8]) -> Result<(), MemFault<Addr64>> {
        self.read(addr, out, Access::Execute)
    }

    fn store(&mut self, addr: Addr64, data: &[u8]) -> Result<(), MemFault<Addr64>> {
        for at in 0..data.len() as u64 {
            self.byte(addr.wrapping_add(at).get(), Access::Write)?;
        }
        for (at, byte) in (0u64..).zip(data) {
            *self.byte(addr.wrapping_add(at).get(), Access::Write)? = *byte;
        }
        Ok(())
    }
}

/// 参照実行器の止まった理由を、実 CPU の理由に直す。比べられない (OS か実行の統括が決める) ものは `None`。
const fn stop(exit: Option<Exit>) -> Option<Stop> {
    Some(match exit {
        None => Stop::Done,
        Some(Exit::Fault(fault)) => Stop::Page(fault.addr.get()),
        Some(Exit::Trap(trap)) => match trap {
            Trap::Protection | Trap::Privileged | Trap::TooLong => Stop::Protection,
            Trap::Stack => Stop::Stack,
            Trap::DivideError(_) => Stop::Divide,
            Trap::SimdError(_) | Trap::FloatError(_) => Stop::Float,
            Trap::InvalidOpcode => Stop::Invalid,
            Trap::Breakpoint => Stop::Breakpoint,
            Trap::Interrupt(_) | Trap::SingleStep => return None,
        },
        Some(Exit::Budget | Exit::Gate(_) | Exit::Syscall | Exit::Unsupported(_) | Exit::TimeStamp) => return None,
    })
}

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
    const fn intel(self) -> bool {
        matches!(self, Peer::Cpu(Vendor::Intel) | Peer::Model(Vendor::Intel))
    }

    const fn model(self) -> bool {
        matches!(self, Peer::Model(_))
    }

    /// 命令の後の FOP・FIP・FDP を比べられるか。AMD の CPU は命令のたびに FOP・FDP を書き、例外が待つ時しか載せも控えもしない。
    /// メモリに触れない x87 の命令の後の値は、仕様書が定めていない (模型は 0 にする)。
    fn pointers(self, op: Option<Op>) -> bool {
        match self {
            Peer::Cpu(vendor) => vendor == Vendor::Intel && x87::keeps_pointers(),
            Peer::Model(vendor) => vendor == Vendor::Intel && !matches!(op, Some(Op::X87 { mem: None, .. })),
        }
    }

    /// 参照実行器が `want` で止まったとき、`got` も正しい止まり方か。
    fn accepts(self, op: Option<Op>, bytes: &[u8], got: Stop, want: Stop) -> bool {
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
    fn undefined(self, inst: Option<Inst>, before: &Cpu, after: &Cpu) -> u32 {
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

/// CPU の作り手や機能で意味の変わる命令か。sake-x64 は Intel の意味に従い、機能は CPUID で名乗るものだけを持つ。
fn differs_by_cpu(op: Op, bytes: &[u8], peer: Peer) -> bool {
    let intel = peer.intel();
    let rep = prefixed(bytes, &[0xF3]);
    match op {
        // F3 つきは、BMI1・LZCNT のある CPU では TZCNT・LZCNT になる (sake-x64 は名乗らない)。
        Op::BitScan { .. } => rep,
        // F3 と REX.B のついた 90 は、Intel では PAUSE、AMD では R8 との交換。
        Op::Nop | Op::Xchg { .. } => rep && !intel,
        // 作り手で違うもの (FS・GS の番地は `Peer::accepts` を見る):
        // - 0x66 のついた MOVSXD が読むのは、Intel では 2 バイト、AMD では 4 バイト。
        // - AMD は、途中で止まった REP の比べる命令のフラグを最後の一回のものにする。
        // - 近い分岐の 0x66 と、正準でない分岐先の例外の場所。DPPS・DPPD の和を足す順 (NaN が二つあるとき残る方)。
        Op::MovExtend { signed: true, from: Width::W16, width: Width::W16, .. }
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
        Op::Cpuid | Op::Rdtsc | Op::Syscall | Op::Trap(Trap::Interrupt(_)) => true,
        _ => false,
    }
}

/// レジスタのうち比べるビット。
///
/// 32 ビットの番地の REP の命令が一回も進まずに終わる (ECX が 0 か、最初の一回が失敗する) とき、Intel の CPU は RCX・RSI・RDI の上の
/// 32 ビットを 0 にすることがあり、AMD の CPU はしない。仕様書はどちらとも定めていないので、下の 32 ビットだけを比べる。
fn known(inst: Option<Inst>, before: &Cpu, got: Stop) -> impl Fn(Reg) -> u64 {
    let narrow = matches!(inst, Some(Inst { op: Op::Str { rep, addr: AddrSize::A32, .. }, .. }) if rep != Rep::None);
    let still = narrow && (got != Stop::Done || low32(before.reg(Reg::Rcx)) == 0);
    move |reg| if still && matches!(reg, Reg::Rcx | Reg::Rsi | Reg::Rdi) { 0xFFFF_FFFF } else { u64::MAX }
}

/// 番号の前に、`wanted` のどれかの接頭辞があるか。
fn prefixed(bytes: &[u8], wanted: &[u8]) -> bool {
    bytes.iter().take_while(|byte| matches!(byte, 0x26 | 0x2E | 0x36 | 0x3E | 0x40..=0x4F | 0x64..=0x67 | 0xF0 | 0xF2 | 0xF3)).any(|byte| wanted.contains(byte))
}

/// 一命令ずつ進められる相手。
pub trait Machine {
    /// 番目 `index` の頁の並び ([`MAPS`] の順) の内容。
    fn page(&mut self, index: usize) -> &mut [u8];
    /// `state` から一命令だけ進め、止まった理由を返す。
    fn step(&mut self, state: &mut State) -> Stop;
    /// 頁の並びの外なのに、`addr` に触れても例外にならないか。
    fn owns(&self, addr: u64) -> bool;
    /// 正準の番地が 57 ビットか (5 段のページ表)。
    fn wide(&mut self) -> bool;
}

impl Machine for Traced {
    fn owns(&self, addr: u64) -> bool {
        self.owns(addr)
    }

    fn wide(&mut self) -> bool {
        self.wide()
    }

    fn page(&mut self, index: usize) -> &mut [u8] {
        self.page(index)
    }

    fn step(&mut self, state: &mut State) -> Stop {
        self.step(state)
    }
}

impl Machine for Sail {
    fn owns(&self, _: u64) -> bool {
        false
    }

    fn wide(&mut self) -> bool {
        false
    }

    fn page(&mut self, index: usize) -> &mut [u8] {
        self.page(index)
    }

    fn step(&mut self, state: &mut State) -> Stop {
        self.step(state)
    }
}

/// 57 ビットの番地の CPU が、48 ビットでだけ正準でない番地のために、sake-x64 (48 ビット) の `want` と違う `got` で止まったか。`rip` は
/// その後の命令の番地。48 ビットの CPU なら #GP・#SS になる番地が、57 ビットの CPU では頁の無い番地になり、分岐先にもなれる。
#[must_use]
pub const fn beyond_48_bits(want: Stop, got: Stop, rip: u64) -> bool {
    /// 一つの命令が触れる最も長い範囲 (FXSAVE の像)。
    const LONGEST: u64 = 512;
    let refused = matches!(want, Stop::Protection | Stop::Stack);
    refused
        && match got {
            Stop::Page(addr) => !canonical(addr) || !canonical(addr.wrapping_add(LONGEST)),
            Stop::Done => !canonical(rip),
            // 57 ビットでは正準なので、次に調べる 16 の倍数の例外になる。
            Stop::Protection => matches!(want, Stop::Stack),
            _ => false,
        }
}

/// 一つの種の命令の列を比べ、食い違いを種類ごとに一つずつ返す。`peer` は `traced` の種類。
fn compare(mut traced: impl Machine, peer: Peer, seed: u64, cases: u64) -> (u64, BTreeMap<String, String>) {
    let mut rng = Rng(sake_harness::Rng::new(seed));
    let (mut found, mut compared) = (BTreeMap::new(), 0u64);
    // OS は ptrace で NT と ID を変えさせないので、前の命令 (POPF) が残した値から始める。
    let mut kept = 0u32;
    let wide = traced.wide();
    let mut model = Model::fill(&mut rng, &[]);
    for (index, page) in model.0.iter().enumerate() {
        traced.page(index).copy_from_slice(page);
    }
    while compared < cases {
        let bytes = bytes(&mut rng);
        let inst = decode(&bytes, CODE.at);
        match inst {
            Err(DecodeError::Unsupported | DecodeError::Short) => continue,
            Ok(inst) if differs_by_cpu(inst.op, &bytes, peer) => continue,
            Ok(_) | Err(DecodeError::Invalid | DecodeError::TooLong) => {}
        }
        let float = match inst {
            Ok(Inst { op: Op::X87 { op, .. }, .. }) => Some(op),
            _ => None,
        };
        let mut before = state(&mut rng, inst.ok());
        if float.is_some_and(|op| x87::differs_between_cpus(op, &before.fpu)) {
            continue;
        }
        if let Ok(Inst { op: Op::Sse(Sse::RestoreAll { .. }), .. }) = inst
            && rng.0.chance()
        {
            // 半分は、どの揃った番地の像でも MXCSR の予約のビットを 0 にする。
            for page in [&mut model.0[1][..], traced.page(1)] {
                page.as_chunks_mut::<16>().0.iter_mut().for_each(|line| line[10..12].fill(0));
            }
        }
        before.flags = before.flags.with(sake_cpu::Masked { mask: KEPT, value: kept });
        model.set_code(&bytes);
        traced.page(0)[..bytes.len()].copy_from_slice(&bytes);

        let mut ours = before;
        let answer = step(&mut ours, &mut model);
        let Some(want) = stop(answer.err()) else { continue };
        if matches!(want, Stop::Page(addr) if traced.owns(addr)) {
            continue;
        }
        compared += 1;
        let mut native = State {
            regs: Reg::ALL.map(|reg| before.reg(reg)),
            rip: before.rip,
            flags: u64::from(before.flags.bits()),
            fs_base: before.fs_base,
            gs_base: before.gs_base,
            xmm: XMM.map(|reg| before.xmm(XmmReg::from_bits(reg))),
            mxcsr: before.mxcsr.get(),
            x87: x87_state(&before),
        };
        let got = traced.step(&mut native);
        // CPU は、FXRSTOR で載せる FIP の最も上の番地のビットを上へ広げる。57 ビットの番地を持つ CPU では、4 段のページ表を使って
        // いてもビット 56 になる。sake-x64 の番地は 48 ビット。
        native.x87.ip = (native.x87.ip.cast_signed() << 16 >> 16).cast_unsigned();

        // 一命令ずつ進めるために OS が立てた TF を、PUSHF はメモリへ積む。
        if let Ok(Inst { op: Op::Stack(Stack::Pushf { .. }), .. }) = inst
            && let Some(at) = DATA.offset(ours.reg(Reg::Rsp).wrapping_add(1))
            && got == Stop::Done
        {
            traced.page(1)[at] &= !1;
        }
        let compared_flags = COMPARED & !answer.map_or(0, |stepped| stepped.undefined) & !peer.undefined(inst.ok(), &before, &ours);
        let known = known(inst.ok(), &before, got);
        let same_regs = Reg::ALL.iter().zip(native.regs).all(|(reg, value)| (value ^ ours.reg(*reg)) & known(*reg) == 0) && native.rip == ours.rip;
        let same_simd = native.mxcsr == ours.mxcsr.get() && XMM.iter().zip(native.xmm).all(|(reg, value)| value == ours.xmm(XmmReg::from_bits(*reg)));
        // MMX の書き込みが失敗したときに TOP が 0 になるのは Intel の CPU だけ (仕様書には無い)。
        let kept_top = peer != Peer::Cpu(Vendor::Intel) && matches!(inst, Ok(Inst { op: Op::Mmx { .. }, .. })) && matches!(want, Stop::Page(_) | Stop::Protection | Stop::Stack);
        let same_x87 = kept_top || x87::agree(float, peer.pointers(inst.ok().map(|inst| inst.op)), &x87_state(&ours), &native.x87);
        let flags = u32::try_from(native.flags).unwrap();
        kept = flags & KEPT;
        // x87 の長い書き込みがページをまたいで失敗したとき、前のページの分を書くかを仕様書は定めていない (sake は書かない)。
        let torn = float.is_some() && matches!(want, Stop::Page(_));
        // AMD の CPU は、隠していない例外で書かない FST などでも、番地を先に調べる (Intel の CPU は番地に触れない)。
        let address_first = !peer.intel() && float.is_some() && ours.fpu.pending() && want == Stop::Done && matches!(got, Stop::Page(_) | Stop::Protection | Stop::Stack);
        let excused = address_first || wide && beyond_48_bits(want, got, native.rip);
        if torn || excused {
            for (index, page) in model.0.iter().enumerate() {
                traced.page(index).copy_from_slice(page);
            }
        }
        if excused {
            continue;
        }
        let same_flags = (flags ^ ours.flags.bits()) & compared_flags == 0;
        let same_memory = (0..MAPS.len()).all(|index| traced.page(index) == model.0[index]);
        let same_stop = peer.accepts(inst.ok().map(|inst| inst.op), &bytes, got, want);
        if !(same_stop && same_regs && same_simd && same_x87 && same_flags && same_memory) {
            let name = inst.map_or_else(|error| format!("{error:?}"), |inst| format!("{:?}", inst.op).chars().take_while(char::is_ascii_alphanumeric).collect());
            let kind = format!("{name} 理由 {same_stop} レジスタ {same_regs} SSE {same_simd} x87 {same_x87} フラグ {same_flags} メモリ {same_memory}");
            found.entry(kind).or_insert_with(|| {
                format!("{bytes:02x?}\n  {inst:x?}\n  前 {before:x?}\n  sake {want:x?} {ours:x?}\n  CPU  {got:x?} {native:x?}\n  フラグの差 {:#x}", (flags ^ ours.flags.bits()) & compared_flags)
            });
            // 食い違いを次の命令へ持ち越さない。
            for (index, page) in model.0.iter().enumerate() {
                traced.page(index).copy_from_slice(page);
            }
        }
    }
    (compared, found)
}

/// 種ごとに別のスレッドと別の相手で比べ、食い違いが無いことを確かめる。
///
/// # Panics
///
/// 食い違いがあれば、種類ごとに一つずつ見せて。
pub fn agree<M: Machine>(machine: impl Fn() -> M + Clone + Send + 'static, peer: Peer) {
    let workers: Vec<_> = (0..4)
        .map(|seed| {
            let machine = machine.clone();
            std::thread::spawn(move || compare(machine(), peer, 0x6436_0000 + seed, CASES))
        })
        .collect();
    let mut found = BTreeMap::new();
    for worker in workers {
        let (compared, more) = worker.join().unwrap();
        assert_eq!(compared, CASES);
        found.extend(more);
    }
    let shown: Vec<String> = found.iter().map(|(kind, message)| format!("{kind}\n  {message}")).collect();
    assert!(found.is_empty(), "{} 通りの食い違い ({peer:?}):\n{}", found.len(), shown.join("\n"));
}

