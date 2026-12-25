//! Windows 実機で観測した同じ i686 ゲストを、参照実行器と二つの Wasm 段で比較する。

use std::fmt::Write as _;

use sake::end::End;
use sake_host_fake::{Behavior, FakeHost};
use sake::run::{Arguments, Options, Program, Reference};
use sake_runner::Runner;
use sake_testkit::METRICS_LOADSTRING_OUTCOMES_CAPTURE;
use sake_wasm::{TargetProfile, dispatch::{Limits, Translator}};
use sake_wasmi::Wasmi;

const NATIVE: &str = include_str!("data/metricwide-native.txt");

fn observed(mode: usize, scope: &str) -> Result<(u32, String), &'static str> {
    let prefix = format!("scope={scope} ");
    let mut output = format!("mode=0x{mode:08x}\r\n");
    let mut exit = None;
    for line in NATIVE.lines().filter_map(|line| line.strip_prefix(&prefix)) {
        let (name, value) = line.split_once('=').ok_or("missing observed key")?;
        let value: u32 = value.parse().map_err(|_| "invalid observed value")?;
        if name == "exit" {
            if exit.replace(value).is_some() { return Err("duplicate observed exit"); }
        } else {
            write!(output, "{name}=0x{value:08x}\r").map_err(|_| "cannot format observed value")?;
            output.push('\n');
        }
    }
    Ok((exit.ok_or("missing observed exit")?, output))
}

fn matches<X: Runner>(executor: &mut X, program: Program<'_>, exit: u32, stdout: &str, scope: &str) -> sake::run::Outcome {
    let mut host = FakeHost::new(Behavior::default());
    let outcome = executor.run_on(&mut host, &mut sake_windows::All::default(), program, Options::default());
    assert_eq!(outcome.end, End::Exited { code: exit, exception: None }, "{scope}");
    assert_eq!(host.stdout(), stdout.as_bytes(), "{scope}");
    assert!(host.stderr().is_empty(), "{scope}");
    outcome
}

#[test]
fn observed_metric_transitions_match_windows() {
    let scopes = ["bare", "two-full", "tight-full-en-us", "positive-truncated", "room-one", "empty-slot", "missing-block", "warm-full"];
    for (mode, scope) in scopes.into_iter().enumerate() {
        let (exit, stdout) = observed(mode, scope).unwrap();
        let digit = mode.to_string();
        let program = Program::exe(METRICS_LOADSTRING_OUTCOMES_CAPTURE).with_arguments(Arguments::new(&digit).unwrap());
        let expected = matches(&mut Reference, program, exit, &stdout, scope);
        for profile in [TargetProfile::BASELINE, TargetProfile::OPTIMIZED_AT_ONCE] {
            let mut translator = sake_jit::Jit(Translator::new(Wasmi::new().unwrap(), profile, Limits::DEFAULT));
            assert_eq!(matches(&mut translator, program, exit, &stdout, scope), expected, "{scope}");
            let stats = translator.stats();
            assert!(stats.compiled > 0, "{scope}: {stats:?}");
            if profile == TargetProfile::OPTIMIZED_AT_ONCE {
                assert!(stats.optimized_steps > 0, "{scope}: {stats:?}");
            }
        }
    }
}
