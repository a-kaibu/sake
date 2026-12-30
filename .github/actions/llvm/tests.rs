use super::*;

#[test]
fn hosts_choose_their_own_archives() {
    for (os, arch, expected) in [
        ("windows", "x86_64", "x86_64"),
        ("linux", "x86_64", "ubuntu-22.04-x86_64"),
        ("linux", "aarch64", "ubuntu-22.04-aarch64"),
        ("macos", "x86_64", "macos-universal"),
        ("macos", "aarch64", "macos-universal"),
    ] {
        let (name, digest) = package(os, arch).unwrap();
        assert_eq!(name, expected);
        assert_eq!(digest.len(), 64);
        assert!(digest.bytes().all(|byte| byte.is_ascii_hexdigit()));
    }
    assert!(package("linux", "x86").is_err());
    assert!(package("other", "x86_64").is_err());
}

#[test]
fn changing_a_byte_is_rejected() {
    let file = env::temp_dir().join(format!("sake llvm test {}", process::id()));
    let digest = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
    fs::write(&file, b"abc").unwrap();
    verify(&file, digest).unwrap();
    fs::write(&file, b"abd").unwrap();
    assert!(verify(&file, digest).is_err());
    fs::remove_file(file).unwrap();
}
