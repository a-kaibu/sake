//! HKEY_LOCAL_MACHINE\Software\Microsoft\Windows\CurrentVersion (32 ビットのプロセスの既定の見え方と、KEY_WOW64_64KEY の見え方) の値。
//! CI の Windows 実機 (guest/wincurver.golden) で測った全ての値を、RegEnumValueA の番号の順に持つ。

use sake::win::handles::key::KeyId;
use super::tree::{Data, Known, Registry, TextKind, Value, units};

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

/// Session Manager に無いと測った値の名前 (再起動を待つファイルの置き換え)。
const NOTHING_PENDING: [&str; 2] = ["PendingFileRenameOperations", "PendingFileRenameOperations2"];

/// Windows NT\CurrentVersion の InstallationType。sake が見せる Windows はワークステーションの Home。
const INSTALLATION_TYPE: &str = "Client";

/// キーに値を足す。
#[flux_rs::spec(fn(&mut Registry, KeyId, &[Row]))]
fn fill(registry: &mut Registry, key: KeyId, values: &[Row]) {
    if let Some(node) = registry.node_mut(key) {
        for (name, kind, text) in values {
            node.values.push(Value { name: units(name), data: Data::Text(*kind, units(text)) });
        }
    }
}

/// Software\Microsoft の下に Windows と CurrentVersion のキーを足す。
///
/// # 契約
/// - 前: `microsoft` に Windows の子は無い @caller
/// - 後: 子を知らない Windows の下に、値 `values` の全てを知っている CurrentVersion (と、入れたアプリの鍵の親 Uninstall) と、無い値 [`NO_OWNER`] と InstallationType を知っている Windows NT の CurrentVersion を足す @test(sake::guests wincurver::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Registry, KeyId, &[Row]))]
pub(super) fn add(registry: &mut Registry, microsoft: KeyId, values: &[Row]) {
    let windows = registry.add(microsoft, &units("Windows"), Known::Partial);
    let current = registry.add(windows, &units("CurrentVersion"), Known::Values);
    fill(registry, current, values);
    registry.add(current, &units("Uninstall"), Known::Installed);
    let nt = registry.add(microsoft, &units("Windows NT"), Known::Partial);
    let current = registry.add(nt, &units("CurrentVersion"), Known::Partial);
    if let Some(node) = registry.node_mut(current) {
        node.absent = NO_OWNER.map(str::to_owned).to_vec();
        node.values.push(Value { name: units("InstallationType"), data: Data::Text(TextKind::Plain, units(INSTALLATION_TYPE)) });
    }
}

/// HKEY_CURRENT_USER の Software\Microsoft の下に、値 TextScaleFactor が無いことだけを知っている Accessibility を足す。
///
/// # 契約
/// - 前: `microsoft` に Accessibility の子は無い @caller
/// - 後: キーは開けて、TextScaleFactor は無いと答える @test(sake::guests regaccess::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Registry, KeyId))]
pub(super) fn add_accessibility(registry: &mut Registry, microsoft: KeyId) {
    let key = registry.add(microsoft, &units("Accessibility"), Known::Partial);
    if let Some(node) = registry.node_mut(key) {
        node.absent = vec!["TextScaleFactor".to_owned()];
    }
}

/// HKEY_LOCAL_MACHINE に SYSTEM\CurrentControlSet\Control\Session Manager のキーを足す。
///
/// # 契約
/// - 前: `machine` に SYSTEM の子は無い @caller
/// - 後: 無い値 [`NOTHING_PENDING`] だけを知っている Session Manager と、その子だけを知っている上のキーを足す @test(sake::guests instcalls::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Registry, KeyId))]
pub(super) fn add_system(registry: &mut Registry, machine: KeyId) {
    let mut key = machine;
    for name in ["SYSTEM", "CurrentControlSet", "Control", "Session Manager"] {
        key = registry.add(key, &units(name), Known::Partial);
    }
    if let Some(node) = registry.node_mut(key) {
        node.absent = NOTHING_PENDING.map(str::to_owned).to_vec();
    }
}

/// MachineGuid の値。Windows は入れたときに機械ごとに作る。sake の機械はどれも同じ一台なので一つの値に決める。
const MACHINE_GUID: &str = "5a4b1c2d-7e8f-4a9b-8c1d-2e3f4a5b6c7d";

/// 64 ビットの見え方の Software\Microsoft の下に、値 MachineGuid だけを知っている Cryptography を足す。
///
/// # 契約
/// - 後: MachineGuid は 36 文字の REG_SZ @test(sake::guests x64guid::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Registry, KeyId))]
pub(super) fn add_cryptography(registry: &mut Registry, microsoft: KeyId) {
    let key = registry.add(microsoft, &units("Cryptography"), Known::Partial);
    if let Some(node) = registry.node_mut(key) {
        node.values.push(Value { name: units("MachineGuid"), data: Data::Text(TextKind::Plain, units(MACHINE_GUID)) });
    }
}
