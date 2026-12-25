//! 互換層の関数を任意の引数で呼ぶ実行ファイル (sake_testkit::synth) は、ランタイム内部の障害に
//! ならず、資源を残さずに終わる。crates/sake/tests/gate.rs と同じ入力の読み方を使う。
#![no_main]

use libfuzzer_sys::fuzz_target;
use sake::end::End;
use sake_host_fake::{Behavior, FakeHost};
use sake::run::Options;
use sake_windows::{SHELF, run};
use sake::win::api::Dll;
use sake_testkit::synth::{Signature, from_bytes, program};

fuzz_target!(|bytes: &[u8]| {
    let signatures: Vec<Signature> = SHELF.tables(Dll::Kernel32).iter().flat_map(|apis| apis.iter()).map(|api| (api.name, api.args)).collect();
    let (calls, data) = from_bytes(bytes, &signatures);
    let mut host = FakeHost::new(Behavior::default());
    host.add_file("data.txt", sake_testkit::HEADLESS_DATA);
    let outcome = run(&mut host, &program(&calls, &data), Options { step_limit: 200_000, ..Options::default() });
    assert!(!matches!(outcome.end, End::Broken(_) | End::BadImage(_)), "{calls:?}: {:?}", outcome.end);
});
