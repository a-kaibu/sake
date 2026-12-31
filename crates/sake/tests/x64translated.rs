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


    // 測る段だけ時計を読み、他の枠の入れ子は保つ。標本・出来事・ブロックごとの記録は作らない。
    const PHASES: [sake_meter::Phase; 20] = sake_meter::Phase::ALL;

    struct OpenPhase {
        timed: Option<(usize, std::time::Instant)>,
        children_ns: u128,
    }

    #[derive(Default)]
    struct PhaseMeter {
        open: Vec<OpenPhase>,
        ns: [u128; 20],
        own_ns: [u128; 20],
        calls: [u64; 20],
        unbalanced: u64,
    }

    impl PhaseMeter {
        fn close(&mut self) {
            let Some(frame) = self.open.pop() else { return };
            let covered_ns = if let Some((index, began)) = frame.timed {
                let elapsed_ns = began.elapsed().as_nanos();
                self.ns[index] = self.ns[index].saturating_add(elapsed_ns);
                self.own_ns[index] = self.own_ns[index].saturating_add(elapsed_ns.saturating_sub(frame.children_ns));
                self.calls[index] = self.calls[index].saturating_add(1);
                elapsed_ns
            } else {
                frame.children_ns
            };
            if let Some(parent) = self.open.last_mut() {
                parent.children_ns = parent.children_ns.saturating_add(covered_ns);
            }
        }
    }

    impl sake_meter::Meter for PhaseMeter {
        fn enter(&mut self, frame: sake_meter::Frame) -> sake_meter::Open {
            let timed = if let sake_meter::Frame::Phase(phase) = frame {
                PHASES.iter().position(|&wanted| wanted == phase).map(|index| (index, std::time::Instant::now()))
            } else {
                None
            };
            self.open.push(OpenPhase { timed, children_ns: 0 });
            sake_meter::Open::at(self.open.len())
        }

        fn leave(&mut self, open: sake_meter::Open) {
            let depth = open.depth();
            if depth == 0 || depth > self.open.len() {
                self.unbalanced = self.unbalanced.saturating_add(1);
                return;
            }
            while self.open.len() > depth {
                self.close();
                self.unbalanced = self.unbalanced.saturating_add(1);
            }
            self.close();
        }

        fn steps(&mut self, _steps: u64) {}
        fn sampling(&self) -> Option<std::num::NonZeroU64> { None }
        fn module(&mut self, _name: &str, _at: std::ops::Range<u32>) {}
        fn symbol(&mut self, _addr: u32, _name: &str) {}
        fn event(&mut self, _at_ns: u64, _event: sake_meter::Event) {}
        fn block(&mut self, _run: sake_meter::BlockRun) {}
        fn wants_args(&mut self, _module: &str, _name: &str) -> bool { false }
        fn missing(&mut self, _module: &str, _symbol: &str, _called: bool) {}
        fn stat(&mut self, _key: &'static str, _value: u64) {}
    }


    // 診断のための実行器。x64 の実行器へ渡す前後だけ計り、他の問いは元の Dual へ渡す。
    struct TimedDual {
        inner: Dual,
        wide_ns: u128,
        wide_calls: u64,
    }

    impl Executor for TimedDual {
        const METERED: bool = <Dual as Executor>::METERED;
        type Region = <Dual as Executor>::Region;

        fn begin(&mut self) -> Self::Region { self.inner.begin() }
        fn blocks(region: &Self::Region) -> Option<u32> { <Dual as Executor>::blocks(region) }
        fn blocks_x64(region: &Self::Region) -> Option<u32> { <Dual as Executor>::blocks_x64(region) }

        fn run_into<R: sake_meter::Meter + ?Sized>(&mut self, cpu: &mut sake_cpu::Cpu, memory: &mut sake::mem::Memory<'_>, gate: Option<sake_cpu::exec::Gate>, budget: u64, meter: &mut R) -> Result<sake_cpu::exec::Ran, &'static str> {
            self.inner.run_into(cpu, memory, gate, budget, meter)
        }

        fn run_x64_into<R: sake_meter::Meter + ?Sized>(&mut self, cpu: &mut sake_x64::Cpu, memory: &mut sake::mem::Memory<'_>, gate: Option<sake_isa::Gate<sake_isa::Addr64>>, budget: u64, meter: &mut R) -> Result<sake_x64::exec::Ran, &'static str> {
            let open = meter.enter(sake_meter::Frame::Phase(sake_meter::Phase::Execute));
            let began = std::time::Instant::now();
            let ran = self.inner.run_x64_into(cpu, memory, gate, budget, meter);
            self.wide_ns = self.wide_ns.saturating_add(began.elapsed().as_nanos());
            self.wide_calls = self.wide_calls.saturating_add(1);
            meter.leave(open);
            ran
        }

        fn meter(&mut self) -> Option<&mut dyn sake_meter::Meter> { self.inner.meter() }
        fn counts(&self) -> Option<sake_meter::jit::Stats> { self.inner.counts() }
        fn identity(&self) -> String { self.inner.identity() }
    }

    struct MeasuredGuest {
        index: usize,
        reference_ns: u128,
        translated_ns: u128,
        wide_ns: u128,
        wide_calls: u64,
        phase_ns: [u128; 20],
        phase_own_ns: [u128; 20],
        phase_calls: [u64; 20],
        compiled: u64,
        translated: u64,
    }

    fn measure_guest(index: usize, guest: &sake_testkit::Guest) -> MeasuredGuest {
        use sake::run::{Metered, run_program};

        let began = std::time::Instant::now();
        let expected = run(guest.exe, &mut Reference);
        let reference_ns = began.elapsed().as_nanos();

        let began = std::time::Instant::now();
        let mut executor = Metered {
            inner: TimedDual { inner: dual(Profile { translate_after: 0, ..Profile::OPTIMIZING }), wide_ns: 0, wide_calls: 0 },
            meter: PhaseMeter::default(),
        };
        let mut host = FakeHost::new(Behavior::default());
        let outcome = {
            let mut all = sake_windows::All::default();
            let leaves: &mut dyn sake::win::leaf::Leaves = &mut all;
            run_program(leaves, &mut host, &mut executor, Program::exe(guest.exe), Options::default())
        };
        let actual = (outcome, host.seen());
        assert_eq!(actual, expected, "{}", guest.name);
        let stats = executor.inner.inner.x64.0.stats();
        let wide_ns = executor.inner.wide_ns;
        let wide_calls = executor.inner.wide_calls;
        assert!(stats.compiled > 0, "{}: 翻訳したコードを実行していない", guest.name);
        assert!(executor.meter.open.is_empty());
        assert_eq!(executor.meter.unbalanced, 0);
        let phase_ns = executor.meter.ns;
        let phase_own_ns = executor.meter.own_ns;
        let phase_calls = executor.meter.calls;
        drop(executor);
        MeasuredGuest {
            index, reference_ns, translated_ns: began.elapsed().as_nanos(), wide_ns, wide_calls,
            phase_ns, phase_own_ns, phase_calls, compiled: stats.compiled, translated: stats.translated,
        }
    }

    #[test]
    fn translated_x64_guests_end_as_the_reference() {
        let guests: Vec<_> = sake_testkit::GUESTS.iter().enumerate().filter(|(_, guest)| is_x64(guest.exe)).collect();
        assert!(!guests.is_empty(), "x64 のゲストが一覧に無い");
        let workers = std::thread::available_parallelism().map_or(1, std::num::NonZeroUsize::get);
        let began = std::time::Instant::now();
        let mut measured = std::thread::scope(|scope| {
            let mut lanes = Vec::new();
            for first in 0..workers {
                let guests = &guests;
                lanes.push(scope.spawn(move || guests.iter().skip(first).step_by(workers)
                    .map(|&(index, guest)| measure_guest(index, guest)).collect::<Vec<_>>()));
            }
            lanes.into_iter().flat_map(|lane| lane.join().unwrap()).collect::<Vec<_>>()
        });
        let wall_ns = began.elapsed().as_nanos();
        assert_eq!(measured.len(), guests.len());
        let mut indices = measured.iter().map(|row| row.index).collect::<Vec<_>>();
        indices.sort_unstable();
        assert_eq!(indices, guests.iter().map(|(index, _)| *index).collect::<Vec<_>>());
        let mut phase_ns = [0u128; 20];
        let mut phase_own_ns = [0u128; 20];
        let mut phase_calls = [0u64; 20];
        let mut reference_ns = 0u128;
        let mut translated_ns = 0u128;
        let mut wide_ns = 0u128;
        let mut wide_calls = 0u64;
        let mut compiled = 0u64;
        let mut translated = 0u64;
        for row in &measured {
            reference_ns = reference_ns.saturating_add(row.reference_ns);
            translated_ns = translated_ns.saturating_add(row.translated_ns);
            wide_ns = wide_ns.saturating_add(row.wide_ns);
            wide_calls = wide_calls.saturating_add(row.wide_calls);
            compiled = compiled.saturating_add(row.compiled);
            translated = translated.saturating_add(row.translated);
            for ((ns, calls), (&part_ns, &part_calls)) in phase_ns.iter_mut().zip(&mut phase_calls).zip(row.phase_ns.iter().zip(&row.phase_calls)) {
                *ns = ns.saturating_add(part_ns);
                *calls = calls.saturating_add(part_calls);
            }
            for (own, part_own) in phase_own_ns.iter_mut().zip(row.phase_own_ns) {
                *own = own.saturating_add(part_own);
            }
        }
        println!("x64-phase guests={} workers={workers} wall_ns={wall_ns} ref_lane_ns={reference_ns} translated_lane_ns={translated_ns} wide_engine_lane_ns={wide_ns} wide_calls={wide_calls} compiled={compiled} entries={translated}", measured.len());
        println!("x64-phase inclusive_lane_ns={phase_ns:?} own_lane_ns={phase_own_ns:?} calls={phase_calls:?}");
        measured.sort_by_key(|row| std::cmp::Reverse(row.reference_ns.saturating_add(row.translated_ns)));
        for row in measured.iter().take(5) {
            println!("x64-phase guest_index={} ref_ns={} translated_ns={} wide_engine_ns={} wide_calls={} inclusive_phase_ns={:?} own_phase_ns={:?} compiled={} entries={}",
                row.index, row.reference_ns, row.translated_ns, row.wide_ns, row.wide_calls, row.phase_ns, row.phase_own_ns, row.compiled, row.translated);
        }
    }
}
