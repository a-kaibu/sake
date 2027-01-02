//! 初めの形: 予め決まったキーと、その下の Windows の持つキー (lib.rs の先頭の説明)。

mod defaults;
pub(crate) mod listed;
mod windows;
#[cfg(test)]
mod tests;

use sake_kernel32_core::handles::key::KeyId;

use defaults::Width;

pub(crate) use windows::SESSION_MANAGER;

use crate::tree::{Data, Known, Listed, REG_DWORD, Registry, Root, TextKind, units};

/// CI の Windows 実機の HKEY_CURRENT_USER\Software の下のキー (動かすたびに見えたものの和)。Microsoft は別に足す。
const USER_VENDORS: [&str; 7] = ["appdatalow", "ChangeTracker", "Google", "Mozilla", "Policies", "RegisteredApplications", "Wow6432Node"];
/// CI の Windows 実機の HKEY_LOCAL_MACHINE\Software (32 ビットのプロセスから見たもの) の下のキー。Microsoft は別に足す。
const MACHINE_VENDORS: [&str; 12] = ["Clients", "dotnet", "Google", "Intel", "LLVM", "NuGet", "ODBC", "Policies", "Python", "RegisteredApplications", "SNIA", "Xamarin"];
/// CI の Windows 実機の HKEY_LOCAL_MACHINE\Software\Microsoft\Direct3D (32 ビットのプロセスから見たもの) の子のキー。
const DIRECT3D_KEYS: [&str; 3] = ["Drivers", "DX6TextureEnumInclusionList", "MostRecentApplication"];

/// HKEY_CURRENT_USER のキーの番号。
const USER_ROOT: KeyId = KeyId(1);
/// HKEY_LOCAL_MACHINE のキーの番号。
const MACHINE_ROOT: KeyId = KeyId(2);
/// 64 ビットの見え方 (KEY_WOW64_64KEY) の HKEY_LOCAL_MACHINE のキーの番号。
const MACHINE_ROOT_64: KeyId = KeyId(3);

/// 見せる CPU。Windows は起動のときに CPUID の答えを HARDWARE\DESCRIPTION の値にする (guest/cpukey.golden)。
#[derive(Clone, Copy, Debug)]
pub struct Processor {
    /// CPUID の番号 0 の答えの EBX・EDX・ECX (製造者の名前)。
    pub vendor: [u32; 3],
    /// CPUID の番号 0x80000002 から 0x80000004 の名前 (0 で終わる)。
    pub name: [u8; 48],
    /// RDTSC の一秒の刻み。
    pub hertz: u64,
}

impl Registry {
    /// 予め決まったキーの番号。Windows の持つキーをまだ作っていなければ作る。
    ///
    /// # 契約
    /// - 後: `root` のキーの番号。予め決まったキーは、Windows 実機で見えた Software の下のキーを持つ @test(the_roots_are_planted_once) @test(sake::guests regopen::the_default_host_matches_windows) @test(sake::guests registry::the_default_host_matches_windows) @test(sake::guests wincurver::the_default_host_matches_windows)
    pub(crate) fn root(&mut self, root: Root, processor: Processor) -> KeyId {
        if self.is_bare() {
            plant(self, processor);
        }
        match root {
            Root::User => USER_ROOT,
            Root::Machine => MACHINE_ROOT,
            Root::Machine64 => MACHINE_ROOT_64,
        }
    }
}

/// 全ての予め決まったキーと、その下を足す。
fn plant(registry: &mut Registry, processor: Processor) {
    for (id, name) in [(USER_ROOT, "HKEY_CURRENT_USER"), (MACHINE_ROOT, "HKEY_LOCAL_MACHINE"), (MACHINE_ROOT_64, "HKEY_LOCAL_MACHINE")] {
        registry.plant(id, name);
    }

    let microsoft = software(registry, USER_ROOT, Known::Names, &USER_VENDORS);
    let current = registry.path(microsoft, &["Windows", "CurrentVersion"]);
    registry.add(current, &units("Uninstall"), Known::Installed);
    windows::add_accessibility(registry, microsoft);
    if let Some(user) = registry.node_mut(USER_ROOT) {
        user.missing = vec!["HARDWARE".to_owned()];
    }

    let microsoft = software(registry, MACHINE_ROOT, Known::Names, &MACHINE_VENDORS);
    // 値が無く、子のキーは三つ (guest/regopen.golden の d3d.*)。
    let direct3d = registry.add(microsoft, &units("Direct3D"), Known::All);
    for child in DIRECT3D_KEYS {
        registry.add(direct3d, &units(child), Known::Partial);
    }
    windows::add(registry, microsoft, &windows::VALUES_32);
    windows::add_system(registry, MACHINE_ROOT);

    let microsoft = software(registry, MACHINE_ROOT_64, Known::Partial, &[]);
    windows::add(registry, microsoft, &windows::VALUES_64);
    windows::add_cryptography(registry, microsoft);
    registry.share(MACHINE_ROOT, MACHINE_ROOT_64, &units("SYSTEM"));

    for (machine, width) in [(MACHINE_ROOT, Width::Narrow), (MACHINE_ROOT_64, Width::Wide)] {
        let classes = registry.path(machine, &["Software", "Classes"]);
        defaults::add(registry, classes, width);
        describe(registry, machine, processor);
    }
}

/// 根 `root` の下に `known` だけを知っている Software と、会社 `vendors` と Microsoft のキーを足す。答えは Microsoft のキー。
fn software(registry: &mut Registry, root: KeyId, known: Known, vendors: &[&str]) -> KeyId {
    let software = registry.add(root, &units("Software"), known);
    for vendor in vendors {
        registry.add(software, &units(vendor), Known::Partial);
    }
    let list = if root == USER_ROOT { Listed::UserClasses } else { Listed::MachineClasses };
    registry.list(software, &units("Classes"), list);
    registry.add(software, &units("Microsoft"), Known::Partial)
}

/// 根 `machine` の下に、一つ目の CPU の説明 HARDWARE\DESCRIPTION\System\CentralProcessor\0 を足す。
///
/// # 契約
/// - 後: 製造者の名前と CPU の名前と速さの値を知っているキー @test(sake::guests cpukey::the_default_host_matches_windows)
fn describe(registry: &mut Registry, machine: KeyId, Processor { vendor, name, hertz }: Processor) {
    let at = registry.path(machine, &["HARDWARE", "DESCRIPTION", "System", "CentralProcessor", "0"]);
    let vendor = letters(&vendor.map(u32::to_le_bytes).concat());
    let name = letters(&name);
    let [a, b, c, d, ..] = hertz.div_euclid(1_000_000).to_le_bytes();
    if let Some(node) = registry.node_mut(at) {
        for (label, text) in [("VendorIdentifier", vendor), ("ProcessorNameString", name)] {
            node.values.store(units(label), Data::Text(TextKind::Plain, text));
        }
        node.values.store(units("~MHz"), Data::Bytes(REG_DWORD, vec![a, b, c, d]));
    }
}

/// 0 までのバイトの単位。
fn letters(bytes: &[u8]) -> Vec<u16> {
    let mut units = Vec::new();
    for byte in bytes {
        if *byte == 0 {
            break;
        }
        units.push(u16::from(*byte));
    }
    units
}
