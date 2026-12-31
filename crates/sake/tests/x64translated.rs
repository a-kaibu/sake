//! x64 の翻訳した実行: 一覧 (guest/guests.toml) の x64 のゲストを、参照実行器と、翻訳したブロックを wasmi で動かす
//! 統括 ([`sake_jit::Dual`]) で動かし、終わり方・命令の数・ホストから見えた全て ([`sake_host_fake::Seen`]) が等しいことを確かめる。

#[cfg(test)]
mod translated {
    use sake::run::{Executor, Options, Program, Reference};
    use sake_host_fake::{Behavior, FakeHost};
    use sake_runner::{Dual, Runner, WideWasmi};
    use sake_wasm::TargetProfile;
    use sake_wasm::dispatch::{Limits, Translator};
    use sake_wasm::wide::dispatch::{Profile, WideTranslator};
    use sake_wasmi::Wasmi;

    /// PE の見出しの機械の種類が x64 か。
    fn is_x64(exe: &[u8]) -> bool {
        let at = exe.get(0x3C..0x40).and_then(|bytes| bytes.try_into().ok()).map(u32::from_le_bytes);
        at.and_then(|at| exe.get(usize::try_from(at).ok()?.checked_add(4)?..)?.get(..2)).is_some_and(|machine| machine == [0x64, 0x86])
    }

    fn dual(profile: Profile) -> Dual {
        sake_jit::Dual {
            narrow: sake_jit::Jit(Translator::new(Wasmi::new().unwrap(), TargetProfile::OPTIMIZING, Limits::DEFAULT)),
            x64: sake_jit::WideJit(WideTranslator::new(WideWasmi::new().unwrap(), profile, Limits::DEFAULT)),
        }
    }

    fn run(exe: &'static [u8], executor: &mut impl Runner) -> (sake::run::Outcome, sake_host_fake::Seen) {
        let mut host = FakeHost::new(Behavior::default());
        let outcome = executor.run_on(&mut host, &mut sake_windows::All::default(), Program::exe(exe), Options::default());
        (outcome, host.seen())
    }

    /// 一つのゲストを両方で動かして比べる。
    fn compare(guest: &sake_testkit::Guest) {
        let expected = run(guest.exe, &mut Reference);
        let mut translator = dual(Profile { translate_after: 0, ..Profile::OPTIMIZING });
        assert_eq!(run(guest.exe, &mut translator), expected, "{}", guest.name);
        assert!(translator.x64.0.stats().compiled > 0, "{}: 翻訳したコードを実行していない", guest.name);
    }

    #[test]
    fn translated_x64_guests_end_as_the_reference() {
        let guests: Vec<_> = sake_testkit::GUESTS.iter().filter(|guest| is_x64(guest.exe)).collect();
        assert!(!guests.is_empty(), "x64 のゲストが一覧に無い");
        // ゲストは互いに無関係なので、空いた数だけのスレッドで分けて走らせる (ゲストが増えても試験の時間の予算に収める)。
        let workers = std::thread::available_parallelism().map_or(1, std::num::NonZeroUsize::get);
        std::thread::scope(|scope| {
            for first in 0..workers {
                let guests = &guests;
                scope.spawn(move || guests.iter().skip(first).step_by(workers).for_each(|guest| compare(guest)));
            }
        });
    }

    // 両方の形を同じ実行器の型で動かす。メモリへの経路だけを選び、他の問いを元の Dual へ渡す。
    struct ModeDual {
        inner: Dual,
        path: sake_wasm::wide::MemoryPath,
    }

    impl Executor for ModeDual {
        const METERED: bool = <Dual as sake::run::Executor>::METERED;
        type Region = <Dual as sake::run::Executor>::Region;

        fn begin(&mut self) -> Self::Region {
            self.inner.x64.0.forget_with_memory(self.path);
            self.inner.narrow.begin()
        }

        fn blocks(region: &Self::Region) -> Option<u32> { <Dual as sake::run::Executor>::blocks(region) }
        fn blocks_x64(region: &Self::Region) -> Option<u32> { <Dual as sake::run::Executor>::blocks_x64(region) }

        fn run_into<R: sake_meter::Meter + ?Sized>(&mut self, cpu: &mut sake_cpu::Cpu, memory: &mut sake::mem::Memory<'_>, gate: Option<sake_cpu::exec::Gate>, budget: u64, meter: &mut R) -> Result<sake_cpu::exec::Ran, &'static str> {
            self.inner.run_into(cpu, memory, gate, budget, meter)
        }

        fn run_x64_into<R: sake_meter::Meter + ?Sized>(&mut self, cpu: &mut sake_x64::Cpu, memory: &mut sake::mem::Memory<'_>, gate: Option<sake_isa::Gate<sake_isa::Addr64>>, budget: u64, meter: &mut R) -> Result<sake_x64::exec::Ran, &'static str> {
            self.inner.run_x64_into(cpu, memory, gate, budget, meter)
        }

        fn meter(&mut self) -> Option<&mut dyn sake_meter::Meter> { self.inner.meter() }
        fn counts(&self) -> Option<sake_meter::jit::Stats> { self.inner.counts() }
        fn identity(&self) -> String { self.inner.identity() }
    }

    impl Runner for ModeDual {
        fn run_on(&mut self, host: &mut FakeHost, leaves: &mut dyn sake::win::leaf::Leaves, program: Program<'_>, options: Options) -> sake::run::Outcome {
            sake::run::run_program(leaves, host, self, program, options)
        }
    }

    #[test]
    fn paired_import_only_on_real_guests() {
        use sake_wasm::wide::MemoryPath::{Guarded, ImportOnly};
        for name in ["x64fdicopy", "x64cryptdec", "x64guid"] {
            let guest = sake_testkit::GUESTS.iter().find(|guest| guest.name == name).unwrap();
            assert!(is_x64(guest.exe));
            let began = std::time::Instant::now();
            let expected = run(guest.exe, &mut Reference);
            let reference_us = began.elapsed().as_micros();
            for (sample, path) in [Guarded, ImportOnly, ImportOnly, Guarded].into_iter().enumerate() {
                let began = std::time::Instant::now();
                let mut executor = ModeDual {
                    inner: dual(Profile { translate_after: 0, ..Profile::OPTIMIZING }),
                    path,
                };
                let actual = run(guest.exe, &mut executor);
                let wide = executor.inner.x64.0.stats();
                let narrow = executor.inner.narrow.0.stats();
                let bytes = executor.inner.x64.0.bytes();
                drop(executor);
                let elapsed_us = began.elapsed().as_micros();
                assert_eq!(actual, expected, "{name}");
                assert!(wide.compiled > 0, "{name}");
                println!("x64-path guest={name} sample={sample} import_only={} elapsed_us={elapsed_us} compiled={} interpreted={} calls={} entries={} bytes={} flushes={} invalidated={} narrow_compiled={}",
                    path == ImportOnly, wide.compiled, wide.interpreted, wide.calls, wide.translated, bytes, wide.flushes, wide.invalidated, narrow.compiled);
            }
            let began = std::time::Instant::now();
            let again = run(guest.exe, &mut Reference);
            let reference_again_us = began.elapsed().as_micros();
            assert_eq!(again, expected, "{name}");
            println!("x64-path guest={name} reference_us={reference_us} reference_again_us={reference_again_us}");
        }
    }
}
