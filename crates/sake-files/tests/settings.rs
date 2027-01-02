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

#[test]
fn nobody_changes_the_mode_of_what_the_kernel_shows() {
    // (実機の Linux で、root でない利用者の chmod はどれも EPERM)
    let mut files = common::files().unwrap();
    for name in [&b"/proc"[..], b"/proc/sys", b"/proc/sys/kernel/ostype", b"/proc/meminfo", b"/proc/self", b"/proc/self/status", b"/proc/self/fd", b"/dev/null"] {
        assert_eq!(files.set_mode(Path::here(name), 0o755).err(), Some(Refusal::NotPermitted.into()), "{}", String::from_utf8_lossy(name));
    }
}
