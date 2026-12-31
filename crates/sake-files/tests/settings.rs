//! `/proc/sys` に無い設定は、無い名前として断る。

mod common;

use sake_files::{Path, Refusal};

#[test]
fn a_kernel_without_fips_has_no_crypto_settings() {
    let mut files = common::files().unwrap();
    for name in [&b"/proc/sys/crypto"[..], b"/proc/sys/crypto/fips_enabled"] {
        assert_eq!(files.spelling(Path::here(name)).err(), Some(Refusal::NoEntry.into()));
    }
    assert!(files.spelling(Path::here(b"/proc/sys/kernel/ostype")).is_ok());
}
