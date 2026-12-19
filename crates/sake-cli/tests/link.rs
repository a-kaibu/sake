//! `sake` の実行ファイルの link の形 (build.rs と build/no_pie.rs)。

#[path = "../build/no_pie.rs"]
pub mod no_pie;

/// Linux の x86-64 では、測る実行ファイル (wasmi を含む) が non-PIE (ELF の種類 ET_EXEC) で link され、起動の
/// 再配置 (R_X86_64_RELATIVE) が無い。PIE に戻ると全ての場面の一度だけの命令の数が約 31 万増える。
#[test]
fn the_executable_is_linked_without_pie() {
    let bytes = std::fs::read(env!("CARGO_BIN_EXE_sake")).unwrap();
    let linux_x86_64 = cfg!(all(target_os = "linux", target_arch = "x86_64"));
    let kind = linux_x86_64.then(|| (bytes.get(..4) == Some(b"\x7FELF".as_slice()), u16::from_le_bytes([bytes[16], bytes[17]])));
    assert!(kind.is_none_or(|kind| kind == (true, 2)), "ELF の印と種類 {kind:?} (2 = ET_EXEC、3 = ET_DYN の PIE)");
}

/// `-no-pie` は Linux の x86-64 だけで、実行ファイルの link だけに付ける。wasm32 (sake-node) や macOS (PIE しか
/// 許さない) に付けると link できず、`rustc-link-arg` にすると試験や共有ライブラリの link (`-shared`) にも付く。
#[test]
fn only_linux_x86_64_executables_are_linked_without_pie() {
    assert_eq!(no_pie::link_line("linux", "x86_64"), Some("cargo::rustc-link-arg-bins=-no-pie"));
    for (os, arch) in [("linux", "aarch64"), ("linux", "x86"), ("macos", "x86_64"), ("macos", "aarch64"), ("windows", "x86_64"), ("unknown", "wasm32"), ("wasi", "wasm32")] {
        assert_eq!(no_pie::link_line(os, arch), None, "{os} {arch}");
    }
}
