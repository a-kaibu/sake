//! Windows 実機の DLL が export する名前 (guest/exports*.golden から build/exports.rs が作る表)。
//!
//! 互換層が関数の表で作る DLL と、Windows に在って互換層が表を持たない DLL (kernelbase・kernel.appcore・combase など) の
//! `GetProcAddress` は、この表に在る名前だけを在るものとして扱う。

include!(concat!(env!("OUT_DIR"), "/exports_table.rs"));

/// Windows の DLL `stem` (".dll" を外した小文字の名前) が `name` を export するか。
///
/// # 契約
/// - 拒む: なし
/// - 後: 表に DLL が在れば、その名前の並びに `name` が在るか。DLL が表に無ければ (測っていなければ) `None` @test(sake::guests loadexw::the_default_host_matches_windows) @test(sake::exports every_table_function_is_exported_by_windows)
pub(in crate::win) fn exported(stem: &str, name: &str) -> Option<bool> {
    let at = WINDOWS_EXPORTS.binary_search_by(|(dll, _)| (*dll).cmp(stem)).ok()?;
    let (_, names) = WINDOWS_EXPORTS.get(at)?;
    Some(names.binary_search(&name).is_ok())
}
