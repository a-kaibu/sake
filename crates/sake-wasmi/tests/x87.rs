//! wasmi の実行器が、x87 を使うブロックの呼び出しの前後に CPU の x87 の状態を状態の記憶と写し合う
//! (`Sync::x87`): x87 の命令の周を最適化の段で走らせた後の CPU が、参照実行器と等しい。

use sake_cpu::exec::{Bus, MemFault};
use sake_guestmem::backing::{Backing, Generation, Space, Stamp};

/// コードを置く番地。
const CODE: u32 = 0x1000;
/// メモリの大きさ。
const SIZE: usize = 0x4000;

/// 番地 `addr` の、内容の無い所の失敗。
const fn fault(addr: u32) -> MemFault {
    MemFault { addr, access: sake_cpu::exec::Access::Read, cause: sake_cpu::exec::Cause::NotPresent }
}

/// 平らなメモリ (コードは書き換えない)。
#[derive(Clone, PartialEq, Eq)]
struct Flat(Vec<u8>);

impl Flat {
    /// 番地 `addr` からの `len` バイトの範囲。
    fn range(&self, addr: u32, len: usize) -> Result<core::ops::Range<usize>, MemFault> {
        let start = usize::try_from(addr).map_err(|_| fault(addr))?;
        let end = start.checked_add(len).filter(|end| *end <= self.0.len()).ok_or(fault(addr))?;
        Ok(start..end)
    }
}

impl Bus for Flat {
    fn load(&mut self, addr: u32, out: &mut [u8]) -> Result<(), MemFault> {
        let range = self.range(addr, out.len())?;
        out.copy_from_slice(self.0.get(range).ok_or(fault(addr))?);
        Ok(())
    }

    fn fetch(&mut self, addr: u32, out: &mut [u8]) -> Result<(), MemFault> {
        self.load(addr, out)
    }

    fn store(&mut self, addr: u32, data: &[u8]) -> Result<(), MemFault> {
        let range = self.range(addr, data.len())?;
        self.0.get_mut(range).ok_or(fault(addr))?.copy_from_slice(data);
        Ok(())
    }
}

impl Backing for Flat {
    /// コードを書き換えないので、どの頁の世代も変わらない。
    fn generation(&self, _: sake_guestmem::Page) -> Generation {
        Generation::default()
    }

    fn space(&self) -> Space {
        Space(0, 0)
    }

    fn stamp(&self) -> Option<Stamp> {
        None
    }

    fn watch(&mut self, _: sake_guestmem::Page) {}

    fn unwatch(&mut self) {}

    fn watched_writes(&self) -> u64 {
        0
    }

    /// 速い経路の表を持たない (全てのアクセスは遅い経路で答える)。
    fn fast(&self) -> Option<sake_guestmem::backing::Fast<'_>> {
        None
    }

    fn missed(&mut self, _: u32, _: bool) {
        // 表が無いので載せる所が無い。
    }

    fn protect_code(&mut self, _: sake_guestmem::Page) -> bool {
        true
    }

    fn release_code(&mut self) {
        // 保護している頁が無い。
    }
}

/// x87 の命令の周 (`fld1; faddp st1, st0; fld st0; fmul st0, st0; fstp st0; jmp 先頭`) を、ST0 に 1.5 を積んだ状態から
/// 一度走らせた統括で最適化の段へ上げて走らせても、x87 の状態 (レジスタ・TOP・空き・状態語) を含む CPU が参照実行器と等しい。
#[test]
fn x87_state_crosses_the_wasmi_call() {
    let code = [0xD9, 0xE8, 0xDE, 0xC1, 0xD9, 0xC0, 0xD8, 0xC8, 0xDD, 0xD8, 0xEB, 0xF4];
    let mut memory = Flat(vec![0; SIZE]);
    memory.store(CODE, &code).unwrap();
    let mut start = sake_cpu::Cpu::new(CODE);
    start.set_reg(sake_cpu::Reg::Esp, 0x3000);
    start.fpu.set_control(0x027F);
    start.fpu.push(sake_cpu::f80::F80::from_f64_bits(1.5f64.to_bits()).value);
    start.fpu.set_status_bits(0x20, 0x20);
    let profile = sake_wasm::TargetProfile { block_limit: sake_cpu::exec::BlockLimit::MAX, tiering: sake_wasm::Tiering::After(1), translate_after: 0, batch_after: 0 };
    let mut translator = sake_wasm::dispatch::Translator::new(sake_wasmi::Wasmi::new().unwrap(), profile, sake_wasm::dispatch::Limits::DEFAULT);
    let (mut cpu, mut expected) = (start, memory.clone());
    let want = sake_cpu::exec::run(&mut cpu, &mut expected, None, 200);
    for _ in 0..3 {
        let (mut got_cpu, mut got) = (start, memory.clone());
        let ran = translator.run(&mut got_cpu, &mut got, None, 200).unwrap();
        assert_eq!((ran, got_cpu), (want, cpu));
        assert!(got == expected);
    }
    assert!(translator.stats().optimized_steps > 300, "{:?}", translator.stats());
}
