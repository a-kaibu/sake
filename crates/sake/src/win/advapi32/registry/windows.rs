//! HKEY_LOCAL_MACHINE\Software\Microsoft\Windows\CurrentVersion (32 ビットのプロセスの既定の見え方と、KEY_WOW64_64KEY の見え方) の値。
//! CI の Windows 実機 (guest/wincurver.golden) で測った全ての値を、RegEnumValueA の番号の順に持つ。

use super::{Data, KeyId, Known, Registry, TextKind, Value};

/// 値の名前・種類・中身。
type Row = (&'static str, TextKind, &'static str);

/// 64 ビットの見え方の値 (番号の順)。
pub(super) const VALUES_64: [Row; 11] = [
    ("ProgramFilesDir", TextKind::Plain, r"C:\Program Files"),
    ("CommonFilesDir", TextKind::Plain, r"C:\Program Files\Common Files"),
    ("ProgramFilesDir (x86)", TextKind::Plain, r"C:\Program Files (x86)"),
    ("CommonFilesDir (x86)", TextKind::Plain, r"C:\Program Files (x86)\Common Files"),
    ("CommonW6432Dir", TextKind::Plain, r"C:\Program Files\Common Files"),
    ("DevicePath", TextKind::Expand, r"%SystemRoot%\inf"),
    ("MediaPathUnexpanded", TextKind::Expand, r"%SystemRoot%\Media"),
    ("ProgramFilesPath", TextKind::Expand, "%ProgramFiles%"),
    ("ProgramW6432Dir", TextKind::Plain, r"C:\Program Files"),
    ("SM_ConfigureProgramsName", TextKind::Plain, "Set Program Access and Defaults"),
    ("SM_GamesName", TextKind::Plain, "Games"),
];

/// 32 ビットの見え方の値 (番号の順)。
pub(super) const VALUES_32: [Row; 11] = [
    ("CommonFilesDir", TextKind::Plain, r"C:\Program Files (x86)\Common Files"),
    ("CommonFilesDir (x86)", TextKind::Plain, r"C:\Program Files (x86)\Common Files"),
    ("CommonW6432Dir", TextKind::Plain, r"C:\Program Files\Common Files"),
    ("DevicePath", TextKind::Expand, r"%SystemRoot%\inf"),
    ("MediaPathUnexpanded", TextKind::Expand, r"%SystemRoot%\Media"),
    ("ProgramFilesDir", TextKind::Plain, r"C:\Program Files (x86)"),
    ("ProgramFilesDir (x86)", TextKind::Plain, r"C:\Program Files (x86)"),
    ("ProgramFilesPath", TextKind::Expand, "%ProgramFiles%"),
    ("ProgramW6432Dir", TextKind::Plain, r"C:\Program Files"),
    ("SM_ConfigureProgramsName", TextKind::Plain, "Set Program Access and Defaults"),
    ("SM_GamesName", TextKind::Plain, "Games"),
];

/// Windows NT\CurrentVersion に無いと測った値の名前 (Windows を入れた人と会社)。
const NO_OWNER: [&str; 2] = ["RegisteredOwner", "RegisteredOrganization"];

/// キーに値を足す。
///
/// # 契約
/// - 前: `key` は `registry` にあるキー @caller
/// - 後: `values` を番号の順に足す
/// - 変える: registry
///
/// 篩型で絞らない: 整数を受け取らず返さない
#[flux_rs::spec(fn(&mut Registry, KeyId, &[Row]))]
fn fill(registry: &mut Registry, key: KeyId, values: &[Row]) {
    if let Some(node) = registry.node_mut(key) {
        for (name, kind, text) in values {
            node.values.push(Value { name: (*name).to_owned(), data: Data::Text(*kind, text.encode_utf16().collect()) });
        }
    }
}

/// Software\Microsoft の下に Windows と CurrentVersion のキーを足す。
///
/// # 契約
/// - 前: `microsoft` に Windows の子は無い @caller
/// - 後: 子を知らない Windows の下に、値 `values` の全てを知っている CurrentVersion (と、入れたアプリの鍵の親 Uninstall) と、無い値 [`NO_OWNER`] だけを知っている Windows NT の CurrentVersion を足す @test(sake::guests wincurver::the_default_host_matches_windows)
/// - 変える: registry
///
/// 篩型で絞らない: 整数を受け取らず返さない
#[flux_rs::spec(fn(&mut Registry, KeyId, &[Row]))]
pub(super) fn add(registry: &mut Registry, microsoft: KeyId, values: &[Row]) {
    let windows = registry.add(microsoft, "Windows", Known::Partial);
    let current = registry.add(windows, "CurrentVersion", Known::Values);
    fill(registry, current, values);
    registry.add(current, "Uninstall", Known::Installed);
    let nt = registry.add(microsoft, "Windows NT", Known::Partial);
    let current = registry.add(nt, "CurrentVersion", Known::Partial);
    if let Some(node) = registry.node_mut(current) {
        node.absent = &NO_OWNER;
    }
}
