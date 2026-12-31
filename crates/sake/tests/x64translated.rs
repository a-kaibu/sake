//! x64 の翻訳した実行: 一覧 (guest/guests.toml) の x64 のゲストを、参照実行器と、翻訳したブロックを wasmi で動かす
//! 統括 ([`sake_jit::Dual`]) で動かし、終わり方・命令の数・ホストから見えた全て ([`sake_host_fake::Seen`]) が等しいことを確かめる。

#[cfg(test)]
mod translated {
    use std::time::{Duration, Instant};
    use sake::run::{Options, Program, Reference};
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

    #[derive(Default)]
    struct Timing {
        count: usize,
        reference: Duration,
        narrow: Duration,
        wide: Duration,
        translated: Duration,
        teardown: Duration,
        narrow_compiled: u64,
        // 翻訳したコードで終えたゲスト命令の数と、読み込みへ進めた翻訳の入口の数。
        // 後者は同じ番地の再翻訳も含み、一つの入口にいくつもの SSA ブロックをまとめることがある。
        wide_compiled: u64,
        wide_blocks: u64,
        lane: Duration,
    }

    impl Timing {
        fn merge(&mut self, other: &Self) {
            self.count = self.count.saturating_add(other.count);
            self.reference = self.reference.saturating_add(other.reference);
            self.narrow = self.narrow.saturating_add(other.narrow);
            self.wide = self.wide.saturating_add(other.wide);
            self.translated = self.translated.saturating_add(other.translated);
            self.teardown = self.teardown.saturating_add(other.teardown);
            self.narrow_compiled = self.narrow_compiled.saturating_add(other.narrow_compiled);
            self.wide_compiled = self.wide_compiled.saturating_add(other.wide_compiled);
            self.wide_blocks = self.wide_blocks.saturating_add(other.wide_blocks);
            self.lane = self.lane.max(other.lane);
        }
    }

    fn dual(profile: Profile, timing: &mut Timing) -> Dual {
        let start = Instant::now();
        let narrow = sake_jit::Jit(Translator::new(Wasmi::new().unwrap(), TargetProfile::OPTIMIZING, Limits::DEFAULT));
        timing.narrow = timing.narrow.saturating_add(start.elapsed());
        let start = Instant::now();
        let x64 = sake_jit::WideJit(WideTranslator::new(WideWasmi::new().unwrap(), profile, Limits::DEFAULT));
        timing.wide = timing.wide.saturating_add(start.elapsed());
        sake_jit::Dual { narrow, x64 }
    }

    fn run(exe: &'static [u8], executor: &mut impl Runner) -> (sake::run::Outcome, sake_host_fake::Seen) {
        let mut host = FakeHost::new(Behavior::default());
        let outcome = executor.run_on(&mut host, &mut sake_windows::All::default(), Program::exe(exe), Options::default());
        (outcome, host.seen())
    }

    /// 一つのゲストを両方で動かして比べる。
    fn compare(guest: &sake_testkit::Guest, timing: &mut Timing) {
        let start = Instant::now();
        let expected = run(guest.exe, &mut Reference);
        timing.reference = timing.reference.saturating_add(start.elapsed());
        let mut translator = dual(Profile { translate_after: 0, ..Profile::OPTIMIZING }, timing);
        let start = Instant::now();
        assert_eq!(run(guest.exe, &mut translator), expected, "{}", guest.name);
        timing.translated = timing.translated.saturating_add(start.elapsed());
        let wide = translator.x64.0.stats();
        assert!(wide.compiled > 0, "{}: 翻訳したコードを実行していない", guest.name);
        timing.narrow_compiled = timing.narrow_compiled.saturating_add(translator.narrow.0.stats().compiled);
        timing.wide_compiled = timing.wide_compiled.saturating_add(wide.compiled);
        timing.wide_blocks = timing.wide_blocks.saturating_add(wide.translated);
        let start = Instant::now();
        drop(translator);
        timing.teardown = timing.teardown.saturating_add(start.elapsed());
        timing.count = timing.count.saturating_add(1);
    }

    #[test]
    fn translated_x64_guests_end_as_the_reference() {
        let guests: Vec<_> = sake_testkit::GUESTS.iter().filter(|guest| is_x64(guest.exe)).collect();
        assert!(!guests.is_empty(), "x64 のゲストが一覧に無い");
        // ゲストは互いに無関係なので、空いた数だけのスレッドで分けて走らせる (ゲストが増えても試験の時間の予算に収める)。
        let workers = std::thread::available_parallelism().map_or(1, std::num::NonZeroUsize::get);
        let start = Instant::now();
        let pending = std::sync::Mutex::new(guests.iter().copied());
        let timing = std::thread::scope(|scope| {
            let lanes: Vec<_> = (0..workers).map(|_| {
                let pending = &pending;
                scope.spawn(move || {
                    let start = Instant::now();
                    let mut timing = Timing::default();
                    loop {
                        // 次のゲストを一つ取るだけ。比較を走らせる間は錠を持たない。
                        let guest = {
                            let mut guard = pending.lock().unwrap();
                            guard.next()
                        };
                        let Some(guest) = guest else { break };
                        compare(guest, &mut timing);
                    }
                    timing.lane = start.elapsed();
                    timing
                })
            }).collect();
            let mut total = Timing::default();
            for lane in lanes {
                total.merge(&lane.join().unwrap());
            }
            total
        });
        assert_eq!(timing.count, guests.len());
        // 各相の和はスレッドごとの経過時間の和で、CPU 時間や試験全体の経過時間ではない。
        let summary = format!("x64translated guests={} workers={} wall_ms={} lane_max_ms={} ref_sum_ms={} narrow_new_sum_ms={} wide_new_sum_ms={} translated_sum_ms={} teardown_sum_ms={} narrow_compiled={} wide_compiled={} wide_blocks={}",
            timing.count, workers, start.elapsed().as_millis(), timing.lane.as_millis(), timing.reference.as_millis(),
            timing.narrow.as_millis(), timing.wide.as_millis(), timing.translated.as_millis(), timing.teardown.as_millis(),
            timing.narrow_compiled, timing.wide_compiled, timing.wide_blocks);
        eprintln!("{summary}");
        // nextest は通った試験の出力を隠すので、CI の試験の段が読む一行を別に残す。
        if let Some(path) = std::env::var_os("SAKE_X64_TRANSLATED_TIMING") {
            let path = std::path::PathBuf::from(path);
            let temporary = path.with_extension("writing");
            if std::fs::write(&temporary, format!("{summary}\n")).and_then(|()| std::fs::rename(temporary, path)).is_err() {
                // 計測の保存に失敗しても、元の試験の合否は変えない。
                eprintln!("x64translated timing unavailable");
            }
        }
    }
}
