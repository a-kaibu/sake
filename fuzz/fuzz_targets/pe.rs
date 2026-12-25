//! 任意のバイト列の解析は止まらない。解析できた実行ファイルは、短い実行の上限の中で動かしても
//! ランタイム内部の障害にならない。DLL として解析できたものは、DLL の縦断シナリオの下の DLL
//! (dllbase.dll) の代わりに置いて動かしても、ランタイム内部の障害にならない。x64 (PE32+) としての解析は、関数の表を
//! 引き終えるまで止まらない。
#![no_main]

use libfuzzer_sys::fuzz_target;
use sake::end::End;
use sake_host_fake::{Behavior, FakeHost};
use sake::run::{Library, Options, Program, Reference};
use sake_windows::{run, run_program};

fuzz_target!(|bytes: &[u8]| {
    for image in [sake::pe::parse::<u64>(bytes), sake::pe::parse_dll::<u64>(bytes)].into_iter().flatten() {
        assert_eq!(image.functions.get(&image.contents, image.functions.count()), None);
        for rva in [0, image.entry.unwrap_or(0), u32::MAX] {
            assert!(image.functions.find(&image.contents, rva).is_none_or(|function| (function.start..function.end).contains(&rva)));
        }
    }
    let options = Options { step_limit: 100_000, ..Options::default() };
    if sake::pe::parse::<u32>(bytes).is_ok() {
        let mut host = FakeHost::new(Behavior::default());
        let outcome = run(&mut host, bytes, options);
        assert!(!matches!(outcome.end, End::Broken(_)), "{:?}", outcome.end);
    }
    if sake::pe::parse_dll::<u32>(bytes).is_ok() {
        let libraries = [Library { name: "dllbase.dll", bytes: bytes.into() }, Library { name: "dllmod.dll", bytes: sake_testkit::DLLMOD.into() }];
        let mut host = FakeHost::new(Behavior::default());
        let outcome = run_program(&mut host, &mut Reference, Program::exe(sake_testkit::DLL).with_libraries(&libraries), options);
        assert!(!matches!(outcome.end, End::Broken(_)), "{:?}", outcome.end);
    }
});
