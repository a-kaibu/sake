//! 任意のバイト列の解析は止まらない。解析できた実行ファイルは、短い実行の上限の中で動かしても
//! ランタイム内部の障害にならない。
#![no_main]

use libfuzzer_sys::fuzz_target;
use sake::end::End;
use sake::host::fake::{Behavior, FakeHost};
use sake::run::{Options, run};

fuzz_target!(|bytes: &[u8]| {
    if sake::pe::parse(bytes).is_ok() {
        let mut host = FakeHost::new(Behavior::default());
        let outcome = run(&mut host, bytes, Options { step_limit: 100_000, ..Options::default() });
        assert!(!matches!(outcome.end, End::Broken(_)), "{:?}", outcome.end);
    }
});
