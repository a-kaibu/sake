//! 縦断シナリオ: 確保の失敗をゲストが受け取る (`guest/vmfail.c`)。
//!
//! Windows 実機では全ての確保が成功する。ゲストのメモリの内容を置けない二つの場合 (置き場所が断片化して
//! 続いた場所が無い、実行器の領域を伸ばせない) でも、ゲストは VirtualAlloc の NULL と
//! ERROR_NOT_ENOUGH_MEMORY を受け取って自分で処理し、実機と同じ標準出力と終了コードで終わる
//! (置けなかった実体の kome の回収を、実行統括が内部の不整合にしない)。

#[cfg(test)]
mod vmfail {
    use std::cell::Cell;
    use std::ops::Range;
    use std::rc::Rc;

    use sake::end::End;
    use sake_host_fake::{Behavior, FakeHost};
    use sake::mem::Memory;
    use sake::run::{CodePage, Executor, Options, Reference};
    use sake_windows::run_program;
    use sake_cpu::Cpu;
    use sake_cpu::exec::{Gate, Ran};
    use sake_meter::Meter;
    use sake_testkit::{VMFAIL, VMFAIL_EXIT, VMFAIL_GOLDEN};
    use sake_guestmem::region::{Region, RegionFull, VecRegion};

    /// 1 MiB。
    const MIB: u64 = 1 << 20;

    /// 先頭から `cap` バイトまでしか伸びない領域。断った数を `refused` に数える。
    struct Capped {
        inner: VecRegion,
        cap: u64,
        refused: Rc<Cell<u32>>,
    }

    impl Region for Capped {
        fn reserve(&mut self, len: u64) -> Result<(), RegionFull> {
            if len > self.cap {
                self.refused.set(self.refused.get().saturating_add(1));
                return Err(RegionFull);
            }
            self.inner.reserve(len)
        }
        fn read(&self, at: u64, out: &mut [u8]) -> bool {
            self.inner.read(at, out)
        }
        fn write(&mut self, at: u64, data: &[u8]) -> bool {
            self.inner.write(at, data)
        }
        fn zero(&mut self, span: Range<u64>) -> bool {
            self.inner.zero(span)
        }
    }

    /// 参照実行器と同じに実行し、領域だけを `cap` バイトまでにする実行器。
    struct CappedReference {
        cap: u64,
        refused: Rc<Cell<u32>>,
    }

    impl Executor for CappedReference {
        const METERED: bool = false;

        type Region = Capped;

        fn begin(&mut self) -> Capped {
            Capped { inner: Reference.begin(), cap: self.cap, refused: Rc::clone(&self.refused) }
        }

        fn blocks(_: &Capped) -> Option<u32> {
            None
        }

        fn run_into<R: Meter + ?Sized>(&mut self, cpu: &mut Cpu, memory: &mut Memory<'_>, gate: Option<Gate>, budget: u64, meter: &mut R) -> Result<Ran, &'static str> {
            Reference.run_into(cpu, memory, gate, budget, meter)
        }

        fn blocks_x64(_: &Capped) -> Option<u32> {
            None
        }

        fn run_x64_into<R: Meter + ?Sized>(&mut self, cpu: &mut sake_x64::Cpu, memory: &mut Memory<'_>, gate: Option<sake_isa::Gate<sake_isa::Addr64>>, budget: u64, meter: &mut R) -> Result<sake_x64::exec::Ran, &'static str> {
            Reference.run_x64_into(cpu, memory, gate, budget, meter)
        }

        fn meter(&mut self) -> Option<&mut dyn Meter> {
            None
        }

        fn counts(&self) -> Option<sake_meter::jit::Stats> {
            None
        }

        fn identity(&self) -> String {
            format!("capped reference {}", self.cap)
        }
    }

    /// 終わり方が終了コード 42 で、標準出力が実機と同じで、資源が残らない。
    fn matches_windows(executor: &mut impl Executor, options: Options) -> Result<u64, String> {
        let mut host = FakeHost::new(Behavior::default());
        let outcome = run_program(&mut host, executor, VMFAIL.into(), Options { code_page: CodePage::Western, ..options });
        if outcome.end != (End::Exited { code: VMFAIL_EXIT, exception: None }) {
            return Err(format!("終わり方 {:?}\n標準出力:\n{}", outcome.end, String::from_utf8_lossy(host.stdout())));
        }
        if host.stdout() != VMFAIL_GOLDEN {
            return Err(format!("標準出力が違う:\n{}", String::from_utf8_lossy(host.stdout())));
        }
        if !host.stderr().is_empty() || host.open_files() != 0 {
            return Err("標準エラーか資源が残った".to_owned());
        }
        Ok(outcome.peak_guest_bytes)
    }

    #[test]
    fn the_default_host_matches_windows() {
        assert!(matches_windows(&mut Reference, Options::default()).is_ok_and(|peak| peak >= 64 * MIB));
    }

    /// 起動に要る分の上に 8 MiB だけ伸ばせる領域: 1 MiB の確保の途中で、実体の内容を置けずに断られる。
    /// 断られた実体の kome の回収は台帳の「置けなかった」項目を消すだけで、ゲストは処理を続ける。
    #[test]
    fn a_refused_allocation_reaches_the_guest() {
        let started = start_bytes();
        let refused = Rc::new(Cell::new(0));
        let mut executor = CappedReference { cap: started.saturating_add(8 * MIB), refused: Rc::clone(&refused) };
        assert_eq!(matches_windows(&mut executor, Options::default()).map(|_| ()), Ok(()));
        assert!(refused.get() > 0, "領域が一度も断っていない (失敗の道を通っていない)");
    }

    /// 起動に要る分の上に 8 MiB だけのゲストのメモリ (kome の上限と置き場所の大きさ): 1 MiB の確保は kome
    /// の上限で断られ、一つおきに解放した後の 2 MiB は、kome の上限には収まるが置き場所が断片化して
    /// 置けない。
    #[test]
    fn a_fragmented_layout_refuses_and_the_guest_continues() {
        let started = start_bytes();
        let limits = Options::default().limits.with_backing_bytes(started.saturating_add(8 * MIB));
        assert_eq!(matches_windows(&mut Reference, Options { limits, ..Options::default() }).map(|_| ()), Ok(()));
    }

    /// ゲストが確保を始める前に置いてある実体のバイト数。断られない実行で同時に置いた最大は、起動の分と
    /// 64 個の 1 MiB の和 (後の 2 MiB の確保は一つおきに解放した後なので、最大を上げない)。
    fn start_bytes() -> u64 {
        let peak = matches_windows(&mut Reference, Options::default()).unwrap_or(0);
        peak.saturating_sub(64 * MIB)
    }
}
