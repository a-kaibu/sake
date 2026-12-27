use crate::folders::is_system_dll;
use sake::host::HostPath;
use sake::text::Wtf8;

#[test]
fn system_dlls_live_in_their_directories() {
    let path = |parts: &[&str]| HostPath::new(parts.iter().map(|part| Wtf8::from(*part)).collect());
    for found in [&["Windows", "SYSTEM32", "Kernel32.DLL"][..], &["windows", "syswow64", "user32.dll"], &["Windows", "TWAIN_32.dll"]] {
        assert!(is_system_dll(&path(found)), "{found:?}");
    }
    for absent in [&["Windows", "kernel32.dll"][..], &["Windows", "System32", "twain_32.dll"], &["Windows", "System32", "kernel32"], &["System32", "kernel32.dll"], &["Windows", "System32", "missing.tmp"], &[]] {
        assert!(!is_system_dll(&path(absent)), "{absent:?}");
    }
}
