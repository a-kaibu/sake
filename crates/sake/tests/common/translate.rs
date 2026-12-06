//! 翻訳した実行を参照実行器と比べる道具 (translated.rs・translated_api.rs が使う)。

use sake::host::fake::{Behavior, FakeHost, Seen};
use sake::run::{Options, Outcome, Program, Reference, run_program};
use sake_testkit::HEADLESS_DATA;
use sake_wasm::TargetProfile;
use sake_wasm::dispatch::{Limits as CacheLimits, Translator};
use sake_wasmi::{Instance, Wasmi};

pub type Jit = Translator<Wasmi, Instance>;

pub fn jit(profile: TargetProfile, limits: CacheLimits) -> Jit {
    Translator::new(Wasmi::new().unwrap(), profile, limits)
}

/// 実行の結果と、ホストから見えた全て (出力・画面・音・ファイル・開いたファイル・要求の数)。
pub fn execute<X: sake::run::Executor>(program: Program<'_>, behavior: Behavior, options: Options, executor: &mut X) -> (Outcome, Seen) {
    let mut host = FakeHost::new(behavior);
    host.add_file("data.txt", HEADLESS_DATA);
    let outcome = run_program(&mut host, executor, program, options);
    (outcome, host.seen())
}

/// 参照実行器と、baseline だけの翻訳した実行と、最適化の段へ上げる翻訳した実行を比べ、
/// 最適化の段へ上げる実行の結果を返す。
pub fn same<'p>(program: impl Into<Program<'p>>, behavior: Behavior, options: Options, limits: CacheLimits) -> (Outcome, Seen, Jit) {
    let program = program.into();
    let expected = execute(program, behavior, options, &mut Reference);
    let mut baseline = jit(TargetProfile::BASELINE, limits);
    assert_eq!(execute(program, behavior, options, &mut baseline), expected, "baseline");
    let mut translator = jit(TargetProfile::OPTIMIZING, limits);
    let got = execute(program, behavior, options, &mut translator);
    assert_eq!(got, expected, "最適化の段");
    (got.0, got.1, translator)
}
