//! GetTickCount64 の実機の出力と、仮想時計の 32 ビット境界を同じ x86 ABI で確かめる。
use kome::Instant;
use sake::end::End;
use sake::host::Clock;
use sake_host_fake::{Behavior, FakeHost};
use sake::run::{Options, Program};
use sake_runner::Runner;
use sake_testkit::{TICKCOUNT64, TICKCOUNT64_NATIVE, TICKCOUNT64_NATIVE_EXIT, TICKCOUNT64_NATIVE_GOLDEN};
use sake_windows::Run;
use sake_wasm::{TargetProfile, dispatch::{Limits, Translator}};
use sake_wasmi::{Failure, Wasmi};

fn check_both_stages(program: &[u8], host: impl Fn() -> FakeHost, code: u32, stdout: &[u8]) -> Result<(), Failure> {
    let mut reference = host();
    let expected = reference.run(program, Options::default());
    assert_eq!(expected.end, End::Exited { code, exception: None });
    assert_eq!(reference.stdout(), stdout);
    assert!(reference.stderr().is_empty());
    assert_eq!(reference.open_files(), 0);

    for profile in [TargetProfile::BASELINE, TargetProfile::OPTIMIZED_AT_ONCE] {
        let mut translated = host();
        let mut translator = sake_jit::Jit(Translator::new(Wasmi::new()?, profile, Limits::DEFAULT));
        assert_eq!(translator.run_on(&mut translated, &mut sake_windows::All::default(), Program::exe(program), Options::default()), expected, "{profile:?}");
        assert_eq!(translated.seen(), reference.seen(), "{profile:?}");
        let stats = translator.stats();
        assert!(stats.compiled > 0, "{stats:?}");
        if profile == TargetProfile::OPTIMIZED_AT_ONCE {
            assert!(stats.optimized_steps > 0, "{stats:?}");
        }
    }
    Ok(())
}

#[test]
fn native_clock_invariants_match_windows() -> Result<(), Failure> {
    check_both_stages(TICKCOUNT64_NATIVE, || FakeHost::new(Behavior::default()), TICKCOUNT64_NATIVE_EXIT, TICKCOUNT64_NATIVE_GOLDEN)
}

#[test]
fn the_64_bit_tick_keeps_counting_past_the_32_bit_wrap() -> Result<(), Failure> {
    fn near_wrap() -> FakeHost {
        let mut host = FakeHost::new(Behavior::default());
        host.sleep_until(Instant::from_nanos((u64::from(u32::MAX) - 1024) * 1_000_000));
        host
    }

    check_both_stages(TICKCOUNT64, near_wrap, 0, b"")
}
