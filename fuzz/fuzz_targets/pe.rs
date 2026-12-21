//! 任意のバイト列の解析は止まらない。解析できた実行ファイルは、短い実行の上限の中で動かしても
//! ランタイム内部の障害にならない。DLL として解析できたものは、DLL の縦断シナリオの下の DLL
//! (dllbase.dll) の代わりに置いて動かしても、ランタイム内部の障害にならない。
#![no_main]

use libfuzzer_sys::fuzz_target;
use sake::end::End;
use sake_host_fake::{Behavior, FakeHost};
use sake::run::{Library, Options, Program, Reference, run, run_program};

fuzz_target!(|bytes: &[u8]| {
    let options = Options { step_limit: 100_000, ..Options::default() };
    if sake::pe::parse(bytes).is_ok() {
        let mut host = FakeHost::new(Behavior::default());
        let outcome = run(&mut host, bytes, options);
        assert!(!matches!(outcome.end, End::Broken(_)), "{:?}", outcome.end);
    }
    if sake::pe::parse_dll(bytes).is_ok() {
        let libraries = [Library { name: "dllbase.dll", bytes: bytes.into() }, Library { name: "dllmod.dll", bytes: sake_testkit::DLLMOD.into() }];
        let mut host = FakeHost::new(Behavior::default());
        let outcome = run_program(&mut host, &mut Reference, Program::exe(sake_testkit::DLL).with_libraries(&libraries), options);
        assert!(!matches!(outcome.end, End::Broken(_)), "{:?}", outcome.end);
    }
});
