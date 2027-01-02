//! 無作為な命令の列と、その前の状態。

use super::*;

/// XMM レジスタの番号。
pub(super) const XMM: [u8; 16] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15];

/// 決定的な乱数列に、値の選び方を足す。
pub(super) struct Rng(pub(super) sake_harness::Rng);

impl Rng {
    pub(super) fn below(&mut self, n: u64) -> u64 {
        self.0.below(n)
    }

    pub(super) fn pick<T: Copy>(&mut self, items: &[T]) -> T {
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
pub(super) fn bytes(rng: &mut Rng) -> [u8; 15] {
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
        | Op::Selector(SelectorMove::Store { dst, .. })
        | Op::Bit { base: dst, .. } => dst,
        Op::MovExtend { src, .. } | Op::MulDiv { src, .. } | Op::BitScan { src, .. } | Op::Bits(.., src) | Op::Cmov { src, .. } | Op::Selector(SelectorMove::Load { src, .. }) => src,
        Op::Stack(Stack::Push { src: Value::Place(place), .. }) | Op::Branch(Branch::Call { target: Target::Indirect(place) } | Branch::Jmp { target: Target::Indirect(place) }) => place,
        Op::CmpxchgPair { mem, .. } => Place::Mem(mem),
        Op::Sse(op) => return op.memory(),
        Op::Avx(op) => return op.memory(),
        Op::X87 { mem, .. } | Op::Mmx { mem, .. } => return mem,
        _ => return None,
    };
    if let Place::Mem(mem) = place { Some(mem) } else { None }
}

/// 参照実行器の x87 の状態を、FXSAVE の 64 ビットの形の欄にする。
pub(super) fn x87_state(cpu: &Cpu) -> X87State {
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
pub(super) fn state(rng: &mut Rng, inst: Option<Inst>) -> Cpu {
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
        let upper = (0..2).fold(0, |value, _| value << 64 | u128::from(rng.lanes()));
        cpu.set_ymm_high(XmmReg::from_bits(reg), upper);
    }
    if rng.below(8) != 0 {
        cpu.set_reg(Reg::Rsp, rng.address());
    }
    // ptrace が受け付けるのは、空 (0) か特権 3 のセレクタ。
    let mut selector = || rng.pick(&[0, 0x23, 0x2B, 0x33, 0x7B]);
    let loaded = [selector(), selector(), selector(), selector()];
    for (sreg, value) in LOADED.into_iter().zip(loaded) {
        cpu.selectors.set(sreg, value);
    }
    cpu.selectors.set(SegReg::Cs, 0x33);
    cpu.selectors.set(SegReg::Ss, 0x2B);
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
        // 読み込むセレクタは、半分は表の番号の近くから選ぶ。
        Op::Selector(SelectorMove::Load { src: Place::Reg(reg), .. }) if rng.0.chance() => {
            cpu.set_part(Width::W16, reg, rng.below(0x90));
        }
        // 外の枠の番地は、読めるところを指す。
        Op::Stack(Stack::Enter { .. }) if rng.below(8) != 0 => {
            cpu.set_reg(Reg::Rsp, DATA.at + 0x1000 + rng.below(0x2000));
            cpu.set_reg(Reg::Rbp, DATA.at + 0x1000 + rng.below(0x2000));
        }
        // 半分は少ない種類の値の文字列にする。
        Op::Sse(Sse::CompareStrings(_)) if rng.0.chance() => {
            for reg in XMM {
                let value = strings::text(rng);
                cpu.set_xmm(XmmReg::from_bits(reg), value);
            }
            for reg in [Reg::Rax, Reg::Rdx] {
                cpu.set_reg(reg, strings::length(rng));
            }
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
pub(super) const PATTERN: u64 = 0x8182_8384_8586_8788;
