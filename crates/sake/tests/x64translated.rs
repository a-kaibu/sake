//! x64 の翻訳した実行: 一覧 (guest/guests.toml) の x64 のゲストを、参照実行器と、翻訳したブロックを wasmi で動かす
//! 統括 ([`sake_jit::Dual`]) で動かし、終わり方・命令の数・ホストから見えた全て ([`sake_host_fake::Seen`]) が等しいことを確かめる。

#[cfg(test)]
mod translated {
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
}
