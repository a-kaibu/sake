//! sake-bench の実行ファイルの link の形 (build.rs と sake/build/no_pie.rs)。

/// Linux の x86-64 では、測る実行ファイル (wasmi を含む) が non-PIE (ELF の種類 ET_EXEC) で link され、起動の
/// 再配置 (R_X86_64_RELATIVE) が無い。PIE に戻ると全ての場面の一度だけの命令の数が約 31 万増える。
#[test]
fn the_bench_executable_is_linked_without_pie() {
    let bytes = std::fs::read(env!("CARGO_BIN_EXE_sake-bench")).unwrap();
    let linux_x86_64 = cfg!(all(target_os = "linux", target_arch = "x86_64"));
    let kind = linux_x86_64.then(|| (bytes.get(..4) == Some(b"\x7FELF".as_slice()), u16::from_le_bytes([bytes[16], bytes[17]])));
    assert!(kind.is_none_or(|kind| kind == (true, 2)), "ELF の印と種類 {kind:?} (2 = ET_EXEC、3 = ET_DYN の PIE)");
}
