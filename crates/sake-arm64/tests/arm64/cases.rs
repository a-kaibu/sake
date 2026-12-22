//! 突き合わせの一件: 命令の語と種から決まる始めの状態と、終わりの状態を書き表した文。
//!
//! Arm の公式のモデルから記録する側 (checks/arm64-oracle) と、参照実行器を試す側が同じファイルを読む。

use core::fmt::Write;

use sake_arm64::exec::{Exit, Trap, step};
use sake_arm64::{Cpu, Gpr, Index, Nzcv, Reservation, Size, Span};
use sake_harness::Rng;
use sake_isa::{Access, Addr64, Bus, Cause, MemFault};

/// 命令を置く頁 (実行できて、読める)。
pub const CODE: u64 = 0x1_0000;
/// データの最初の番地。二頁は読み書きでき、次の一頁は読めるだけで、その先は何も無い。
pub const DATA: u64 = 0x2_0000;
/// 読めるだけの頁。
pub const READ_ONLY: u64 = 0x2_2000;
/// データの終わり。
pub const DATA_END: u64 = 0x2_3000;
/// データのバイト数。
pub const DATA_BYTES: usize = 0x3000;

/// 種から決まる数の列。
pub struct Numbers(Rng);

impl Numbers {
    pub const fn new(seed: u64) -> Numbers {
        Numbers(Rng::new(seed))
    }

    pub const fn next(&mut self) -> u64 {
        self.0.next()
    }

    /// 0 から `end` の手前。
    pub fn below(&mut self, end: u64) -> u64 {
        self.0.below(end)
    }

    /// 演算の端の値を多く含む値。
    fn value(&mut self) -> u64 {
        const EDGES: [u64; 12] = [0, 1, 2, 0x7F, 0x80, 0x7FFF, 0x8000, 0x7FFF_FFFF, 0x8000_0000, 0xFFFF_FFFF, i64::MIN.cast_unsigned(), u64::MAX];
        match self.below(4) {
            0 => EDGES[usize::try_from(self.below(12)).unwrap()],
            1 => EDGES[usize::try_from(self.below(12)).unwrap()] | (self.next() << 32),
            _ => self.next(),
        }
    }

    /// 触れる番地。多くは読み書きできる頁の中で、残りは頁の境と、書けない頁と、無い頁。
    fn pointer(&mut self) -> u64 {
        let at = match self.below(16) {
            0 => self.below(48).wrapping_add(READ_ONLY - 24),
            1 => self.below(48).wrapping_add(DATA_END - 24),
            2 => self.below(0x1000).wrapping_add(READ_ONLY),
            _ => self.below(0x1E00).wrapping_add(DATA + 0x100),
        };
        match self.below(6) {
            0 => at,
            1 => at & !7,
            _ => at & !15,
        }
    }
}

/// 始めの状態。
#[derive(Clone)]
pub struct Machine {
    pub cpu: Cpu,
    pub word: u32,
    pub data: Vec<u8>,
}

/// `number` 番のレジスタ (31 は SP)。
pub fn reg_or_sp(number: u32) -> Gpr {
    Index::new(u8::try_from(number).unwrap()).map_or(Gpr::Sp, Gpr::X)
}

const fn field(word: u32, low: u32, count: u32) -> u32 {
    (word >> low) & (1u32 << count).wrapping_sub(1)
}

/// メモリの命令の群か。
pub const fn touches_memory(word: u32) -> bool {
    field(word, 27, 1) == 1 && field(word, 25, 1) == 0
}

impl Machine {
    /// 語 `word` と種 `seed` の始めの状態。命令が読む番地は、多くが触れられるように選ぶ。
    pub fn start(word: u32, seed: u64) -> Machine {
        let mut numbers = Numbers::new(seed ^ u64::from(word).rotate_left(32));
        let mut cpu = Cpu::new(numbers.below(0x3F0).wrapping_mul(4).wrapping_add(CODE));
        for number in 0..31 {
            let value = numbers.value();
            cpu.set(reg_or_sp(number), Size::X, value);
        }
        cpu.sp = numbers.pointer();
        cpu.nzcv = Nzcv::from_bits(u32::try_from(numbers.below(16)).unwrap());
        cpu.tpidr = numbers.next();
        cpu.tpidrro = numbers.next();
        let mut data = Vec::with_capacity(DATA_BYTES);
        while data.len() < DATA_BYTES {
            data.extend_from_slice(&numbers.value().to_le_bytes());
        }
        let mut machine = Machine { cpu, word, data };
        if touches_memory(word) {
            machine.aim(&mut numbers);
        } else if word >> 24 == 0xD5 {
            let at = numbers.pointer();
            machine.cpu.set(reg_or_sp(field(word, 0, 5)), Size::X, at);
        }
        machine
    }

    /// メモリの命令の番地のレジスタを、触れる番地へ向ける。
    fn aim(&mut self, numbers: &mut Numbers) {
        let word = self.word;
        let at = numbers.pointer();
        let single = field(word, 27, 3) == 0b111;
        let mut base = at;
        if single && field(word, 24, 1) == 1 {
            base = at.wrapping_sub(u64::from(field(word, 10, 12)) << field(word, 30, 2));
        } else if single && field(word, 21, 1) == 1 && field(word, 10, 2) == 2 {
            // 足すレジスタは小さい正か負の数にする。上のビットは、広げ方が 32 ビットなら読まれない。
            let small = numbers.below(0x80).wrapping_sub(0x40);
            let small = if field(word, 13, 3) == 0b010 { small & 0x3F } else { small };
            self.cpu.set(reg_or_sp(field(word, 16, 5)), Size::X, small);
        }
        self.cpu.set(reg_or_sp(field(word, 5, 5)), Size::X, base);
        if field(word, 24, 6) != 0b00_1000 {
            return;
        }
        // 排他と、比べて交換。モデルの排他の書き込みは必ず成功するので、合う印をつけておく。
        let pair = field(word, 21, 1) == 1;
        let compare = pair && (field(word, 23, 1) == 1 || field(word, 31, 1) == 0);
        let span = match (pair && field(word, 23, 1) == 0, field(word, 30, 2)) {
            (true, size) => if size % 2 == 0 { Span::B8 } else { Span::B16 },
            (false, 0) => Span::B1,
            (false, 1) => Span::B2,
            (false, 2) => Span::B4,
            (false, _) => Span::B8,
        };
        if compare && numbers.below(2) == 0 {
            // 半分は、比べる値をメモリと等しくする。
            let mut memory = [0; 16];
            for (offset, byte) in (0u64..).zip(&mut memory) {
                *byte = self.byte(at.wrapping_add(offset)).unwrap_or(0);
            }
            let whole = u128::from_le_bytes(memory);
            let rs = field(word, 16, 5);
            let part = |value: u128| u64::try_from(value & u128::from(u64::MAX)).unwrap();
            match (span, field(word, 23, 1)) {
                (_, 1) => self.cpu.set(reg_or_sp(rs), Size::X, part(whole)),
                (Span::B16, _) => {
                    self.cpu.set(reg_or_sp(rs), Size::X, part(whole));
                    self.cpu.set(reg_or_sp(rs.wrapping_add(1) % 32), Size::X, part(whole >> 64));
                }
                _ => {
                    self.cpu.set(reg_or_sp(rs), Size::X, part(whole) & 0xFFFF_FFFF);
                    self.cpu.set(reg_or_sp(rs.wrapping_add(1) % 32), Size::X, part(whole) >> 32);
                }
            }
            self.cpu.set(reg_or_sp(field(word, 5, 5)), Size::X, base);
        }
        self.cpu.reservation = Some(Reservation { addr: self.cpu.get(reg_or_sp(field(word, 5, 5))), span });
    }

    fn byte(&self, at: u64) -> Option<u8> {
        self.data.get(usize::try_from(at.checked_sub(DATA)?).ok()?).copied()
    }

    /// 参照実行器で一つ実行した終わり。
    pub fn step(mut self) -> (Machine, Result<(), Exit>) {
        let mut cpu = self.cpu;
        let exit = step(&mut cpu, &mut self);
        self.cpu = cpu;
        (self, exit)
    }
}

fn check(addr: Addr64, len: usize, access: Access) -> Result<(), MemFault<Addr64>> {
    for offset in 0..u64::try_from(len).unwrap() {
        let at = addr.get().checked_add(offset).ok_or(MemFault { addr: Addr64::new(0), access, cause: Cause::NotPresent })?;
        if let Some(cause) = refuses(at, access) {
            return Err(MemFault { addr: Addr64::new(at), access, cause });
        }
    }
    Ok(())
}

/// `access` で番地 `at` に触れられない理由。
const fn refuses(at: u64, access: Access) -> Option<Cause> {
    match (at, access) {
        (CODE..0x1_1000, Access::Read | Access::Execute) | (DATA..READ_ONLY, Access::Read | Access::Write) | (READ_ONLY..DATA_END, Access::Read) => None,
        (CODE..0x1_1000 | DATA..DATA_END, _) => Some(Cause::Protection),
        _ => Some(Cause::NotPresent),
    }
}

impl Bus<Addr64> for Machine {
    fn load(&mut self, addr: Addr64, out: &mut [u8]) -> Result<(), MemFault<Addr64>> {
        check(addr, out.len(), Access::Read)?;
        for (offset, byte) in (0u64..).zip(out) {
            let at = addr.get().wrapping_add(offset);
            // 命令の頁の、命令の語の他は 0。
            *byte = self.byte(at).unwrap_or_else(|| {
                let offset = at.wrapping_sub(self.cpu.pc);
                usize::try_from(offset).ok().and_then(|offset| self.word.to_le_bytes().get(offset).copied()).unwrap_or(0)
            });
        }
        Ok(())
    }

    fn fetch(&mut self, addr: Addr64, out: &mut [u8]) -> Result<(), MemFault<Addr64>> {
        check(addr, out.len(), Access::Execute)?;
        out.copy_from_slice(&self.word.to_le_bytes());
        Ok(())
    }

    fn store(&mut self, addr: Addr64, data: &[u8]) -> Result<(), MemFault<Addr64>> {
        check(addr, data.len(), Access::Write)?;
        let first = usize::try_from(addr.get().wrapping_sub(DATA)).unwrap();
        self.data[first..][..data.len()].copy_from_slice(data);
        Ok(())
    }
}

/// 止まった理由の文 (完了なら空)。
pub fn stop(exit: Result<(), Exit>) -> String {
    match exit {
        Ok(()) | Err(Exit::InvalidateCode(_)) => String::new(),
        Err(Exit::SupervisorCall(number)) => format!(" svc={number:x}"),
        Err(Exit::Trap(Trap::Undefined(_))) => " undefined".to_owned(),
        Err(Exit::Trap(Trap::Breakpoint(number))) => format!(" brk={number:x}"),
        Err(Exit::Trap(Trap::PcAlignment)) => " pc-alignment".to_owned(),
        Err(Exit::Trap(Trap::StackAlignment)) => " sp-alignment".to_owned(),
        Err(Exit::Trap(Trap::DataAlignment(at))) => format!(" alignment={:x}", at.get()),
        Err(Exit::Fault(fault)) => {
            let access = match fault.access {
                Access::Read => "read",
                Access::Write => "write",
                Access::Execute => "execute",
            };
            let cause = match fault.cause {
                Cause::NotPresent => "missing",
                Cause::Protection => "denied",
                Cause::Guard => "guard",
            };
            format!(" {access}-{cause}={:x}", fault.addr.get())
        }
        Err(other @ (Exit::Budget | Exit::Gate(_) | Exit::Counter(_) | Exit::Vector(_))) => format!(" {other:?}"),
    }
}

/// 始めから終わりまでに変わったものの文。
pub fn changes(start: &Machine, end: &Machine) -> String {
    let mut text = String::new();
    if end.cpu.pc != start.cpu.pc.wrapping_add(4) {
        write!(text, " pc={:x}", end.cpu.pc).unwrap();
    }
    for number in 0..32 {
        let reg = reg_or_sp(number);
        if end.cpu.get(reg) != start.cpu.get(reg) {
            write!(text, " {}={:x}", if number == 31 { "sp".to_owned() } else { format!("x{number}") }, end.cpu.get(reg)).unwrap();
        }
    }
    if end.cpu.nzcv != start.cpu.nzcv {
        write!(text, " nzcv={:x}", end.cpu.nzcv.register() >> 28).unwrap();
    }
    if end.cpu.tpidr != start.cpu.tpidr {
        write!(text, " tpidr={:x}", end.cpu.tpidr).unwrap();
    }
    let changed = |at: &usize| start.data[*at] != end.data[*at];
    if let (Some(first), Some(last)) = ((0..DATA_BYTES).find(changed), (0..DATA_BYTES).rev().find(changed)) {
        write!(text, " m{first:x}=").unwrap();
        for byte in &end.data[first..=last] {
            write!(text, "{byte:02x}").unwrap();
        }
    }
    text
}
