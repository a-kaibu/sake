//! Windows 実機の DLL が export する名前 (guest/exports*.golden から build/exports.rs が作る表)。
//!
//! 互換層が関数の表で作る DLL と、Windows に在って互換層が表を持たない DLL (kernelbase・kernel.appcore・combase など) の
//! `GetProcAddress` は、この表に在る名前だけを在るものとして扱う。

include!(concat!(env!("OUT_DIR"), "/exports_table.rs"));
include!(concat!(env!("OUT_DIR"), "/x64_exports_table.rs"));
include!(concat!(env!("OUT_DIR"), "/ordinals_table.rs"));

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

/// Windows の x64 の DLL `stem` (".dll" を外した小文字の名前) が `name` を export するか。
///
/// # 契約
/// - 後: 測った x64 の DLL (guest/x64exports.golden) なら `name` が在るか。測っていなければ `None` @test(sake::guests x64proc::the_default_host_matches_windows)
pub(in crate::win) fn exported_wide(stem: &str, name: &str) -> Option<bool> {
    let at = X64_EXPORTS.binary_search_by(|(dll, _, _)| (*dll).cmp(stem)).ok()?;
    let (_, added, gone) = X64_EXPORTS.get(at)?;
    if added.binary_search(&name).is_ok() {
        return Some(true);
    }
    Some(exported(stem, name)? && gone.binary_search(&name).is_err())
}

/// Windows の DLL の一つの序数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win) enum Exported {
    /// 名前のある入口。
    Named(&'static str),
    /// 序数だけの入口。
    Nameless,
    /// 入口が無い。
    Absent,
}

/// Windows の DLL `stem` (".dll" を外した小文字の名前) の序数 `number`。
///
/// # 契約
/// - 拒む: 序数を測っていない DLL なら `None`
/// - 後: guest/ordinals.golden のその序数の入口 @test(sake::guests xinput::the_default_host_matches_windows) @test(sake::ordinals every_measured_ordinal_is_answered)
///
/// 篩型で絞らない: 序数はどの値でも (表を引くだけ)
pub(in crate::win) fn by_ordinal(stem: &str, number: u16) -> Option<Exported> {
    let at = WINDOWS_ORDINALS.binary_search_by(|(dll, _)| (*dll).cmp(stem)).ok()?;
    let (_, entries) = WINDOWS_ORDINALS.get(at)?;
    let Ok(index) = entries.binary_search_by_key(&number, |(ordinal, _)| *ordinal) else { return Some(Exported::Absent) };
    match entries.get(index) {
        Some((_, Some(name))) => Some(Exported::Named(name)),
        Some((_, None)) => Some(Exported::Nameless),
        None => Some(Exported::Absent),
    }
}
