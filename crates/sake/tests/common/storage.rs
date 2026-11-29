//! 記憶域の試験の値 (native_host.rs と fake_host.rs が使う)。

use proptest::prelude::*;
use sake::host::Create;

/// どの作り方も。
pub fn creates() -> impl Strategy<Value = Create> {
    prop_oneof![Just(Create::Never), Just(Create::IfMissing), Just(Create::New)]
}
