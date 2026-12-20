//! wasmi の実行器のメモリの受け口 (`answer`): つないで移ったブロックの書き込みが、見張った頁 (つないだ別の
//! ブロックの頁) に届いたらその場で全てのつなぎを外す。外さないと、書き換えた後も古い翻訳へ移る。
//!
//! 周ごとに、ブロック B が別の頁のブロック C の即値を周の数で書き換えてから C へ移る。C は前の周でつないで
//! あるので、書き換えた即値で足さなければ参照実行器と和が合わない。

use std::collections::BTreeSet;

use sake_cpu::exec::{Bus, Exit, MemFault};
use sake_cpu::inst::Trap;
use sake_cpu::{Cpu, Reg};
use sake_guestmem::backing::{Backing, Fast, Generation, MapId, Space, Stamp};
use sake_guestmem::{PAGE_BITS, Page};
use sake_wasm::TargetProfile;
use sake_wasm::dispatch::{Limits, Translator};
use sake_wasmi::Wasmi;

/// 試験の失敗 (何が起きたか)。
type Outcome<T> = Result<T, String>;

/// コードを置く番地。
const CODE: u32 = 0x1000;
/// B の番地 (CODE と同じ頁)。
const B: u32 = CODE + 0x10;
/// C の番地 (CODE と別の頁)。
const C: u32 = CODE + 0x1000;
/// 積みの上の端。
const STACK: u32 = 0x5000;
/// メモリの大きさ。
const SIZE: usize = 0x5000;
/// 周の数。
const ROUNDS: u32 = 6;

/// 番地 `addr` の、内容の無い所の失敗。
const fn fault(addr: u32) -> MemFault {
    MemFault { addr, access: sake_cpu::exec::Access::Read, cause: sake_cpu::exec::Cause::NotPresent }
}

/// 頁ごとに書き込みを数え、見張った頁への書き込みで見張りの世代を進める平らなメモリ。
#[derive(Clone, Debug, PartialEq, Eq)]
struct Watched {
    bytes: Vec<u8>,
    writes: Vec<u64>,
    watched: BTreeSet<u32>,
    epoch: u64,
}

impl Watched {
    /// 全て 0 のメモリ。
    fn new() -> Watched {
        Watched { bytes: vec![0; SIZE], writes: vec![0; SIZE >> PAGE_BITS], watched: BTreeSet::new(), epoch: 0 }
    }

    /// 番地 `addr` からの `len` バイトの範囲。
    fn range(&self, addr: u32, len: usize) -> Result<core::ops::Range<usize>, MemFault> {
        let start = usize::try_from(addr).map_err(|_| fault(addr))?;
        let end = start.checked_add(len).filter(|end| *end <= self.bytes.len()).ok_or(fault(addr))?;
        Ok(start..end)
    }
}

impl Bus for Watched {
    fn load(&mut self, addr: u32, out: &mut [u8]) -> Result<(), MemFault> {
        let range = self.range(addr, out.len())?;
        out.copy_from_slice(self.bytes.get(range).ok_or(fault(addr))?);
        Ok(())
    }

    fn fetch(&mut self, addr: u32, out: &mut [u8]) -> Result<(), MemFault> {
        self.load(addr, out)
    }

    fn store(&mut self, addr: u32, data: &[u8]) -> Result<(), MemFault> {
        let range = self.range(addr, data.len())?;
        let pages = (range.start >> PAGE_BITS)..=(range.end.saturating_sub(1) >> PAGE_BITS);
        self.bytes.get_mut(range).ok_or(fault(addr))?.copy_from_slice(data);
        for page in pages {
            if let Some(count) = self.writes.get_mut(page) {
                *count = count.wrapping_add(1);
            }
            if u32::try_from(page).is_ok_and(|page| self.watched.contains(&page)) {
                self.epoch = self.epoch.wrapping_add(1);
            }
        }
        Ok(())
    }
}

impl Backing for Watched {
    fn generation(&self, page: Page) -> Generation {
        let writes = usize::try_from(page.number()).ok().and_then(|at| self.writes.get(at)).copied().unwrap_or(u64::MAX);
        Generation { map: MapId::Space(0), contents: writes }
    }

    fn mapping(&self, _: Page) -> MapId {
        MapId::Space(0)
    }

    fn space(&self) -> Space {
        Space(0, 0)
    }

    fn stamp(&self) -> Option<Stamp> {
        Some(Stamp { map: (0, 0), contents: self.writes.iter().fold(0, |sum, count| sum.wrapping_add(*count)) })
    }

    fn watch(&mut self, page: Page) {
        if self.watched.insert(page.number()) {
            self.epoch = self.epoch.wrapping_add(1);
        }
    }

    fn unwatch(&mut self) {
        if !self.watched.is_empty() {
            self.watched.clear();
            self.epoch = self.epoch.wrapping_add(1);
        }
    }

    fn watch_epoch(&self) -> u64 {
        self.epoch
    }

    /// 速い経路の表を持たない (全てのアクセスは遅い経路で答える)。
    fn fast(&self) -> Option<Fast<'_>> {
        None
    }

    fn missed(&mut self, _: u32, _: bool) {
        // 表が無いので載せる所が無い。
    }

    fn protect_code(&mut self, _: Page) -> bool {
        true
    }

    fn release_code(&mut self) {}
}

/// `at` にある `len` バイトの分岐から `to` への相対の位置。
const fn rel32(at: u32, len: u32, to: u32) -> [u8; 4] {
    to.wrapping_sub(at.wrapping_add(len)).to_le_bytes()
}

/// `mov ecx, ROUNDS`; B: `mov [C+2], cl; jmp C`; C: `add edx, imm8; dec ecx; jnz B; hlt`。
fn program() -> Outcome<(Watched, Cpu)> {
    let mut ram = Watched::new();
    let [r0, r1, r2, r3] = ROUNDS.to_le_bytes();
    let [w0, w1, w2, w3] = C.wrapping_add(2).to_le_bytes();
    let [b0, b1, b2, b3] = rel32(CODE + 5, 5, B);
    let [c0, c1, c2, c3] = rel32(B + 6, 5, C);
    let [l0, l1, l2, l3] = rel32(C + 4, 6, B);
    let put = |ram: &mut Watched, at: u32, bytes: &[u8]| ram.store(at, bytes).map_err(|error| format!("{error:?}"));
    put(&mut ram, CODE, &[0xB9, r0, r1, r2, r3, 0xE9, b0, b1, b2, b3])?;
    put(&mut ram, B, &[0x88, 0x0D, w0, w1, w2, w3, 0xE9, c0, c1, c2, c3])?;
    put(&mut ram, C, &[0x83, 0xC2, 0x00, 0x49, 0x0F, 0x85, l0, l1, l2, l3, 0xF4])?;
    let mut cpu = Cpu::new(CODE);
    cpu.set_reg(Reg::Esp, STACK);
    Ok((ram, cpu))
}

/// つないだ C を書き換えた後も、wasmi の実行器が参照実行器と同じ和 (ROUNDS + … + 1) で止まる。何度目の
/// 実行 (一度目は翻訳しながら、二度目は置いたブロックとつなぎで) でも同じ。
#[test]
fn a_chained_store_into_another_linked_block_runs_the_new_code() -> Outcome<()> {
    let (ram, cpu) = program()?;
    let (mut expected_cpu, mut expected_ram) = (cpu, ram.clone());
    let expected = sake_cpu::exec::run(&mut expected_cpu, &mut expected_ram, None, 1000);
    if expected.exit != Exit::Trap(Trap::Privileged) || expected_cpu.reg(Reg::Edx) != (1..=ROUNDS).sum::<u32>() {
        return Err(format!("参照実行器が思った所で止まらない: {expected:?} EDX {}", expected_cpu.reg(Reg::Edx)));
    }
    let engine = Wasmi::new().map_err(|error| format!("{error:?}"))?;
    let mut translator = Translator::new(engine, TargetProfile { translate_after: 0, ..TargetProfile::BASELINE }, Limits::DEFAULT);
    for round in 0..2 {
        let (mut got_cpu, mut got_ram) = (cpu, ram.clone());
        let got = translator.run(&mut got_cpu, &mut got_ram, None, 1000).map_err(|error| format!("{error:?}"))?;
        if (got, got_cpu) != (expected, expected_cpu) || got_ram.bytes != expected_ram.bytes {
            return Err(format!("{round} 度目の実行が参照実行器と違う: {got:?} EDX {} (参照 {})", got_cpu.reg(Reg::Edx), expected_cpu.reg(Reg::Edx)));
        }
    }
    Ok(())
}
