//! 組み上がった関数の表を数える。

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use sake::win::api::{Dll, Widths};
use sake::win::ole32::com::Slot;
use sake_linux::abi::Abi;
use sake_mac_core::{appkit, foundation, libsystem, objc};
use sake_progress_core::api::{self, Functions, Methods};
use sake_progress_core::page::Count;
use sake_windows::SHELF;

use crate::read;
use crate::tree::files;

/// guest/exports*.golden の公開する名前 (32 ビットの DLL。x64 の記録は名前が違う)。
fn exported(root: &Path) -> Result<BTreeMap<String, BTreeSet<String>>, String> {
    let mut found = BTreeMap::new();
    for path in files(&root.join("guest"))? {
        let name = path.file_name().and_then(|name| name.to_str());
        if name.is_some_and(|name| name.starts_with("exports") && name.ends_with(".golden")) {
            api::exports(&read(&path)?, &mut found);
        }
    }
    Ok(found)
}

/// ゲストの中で動く C の DLL が持つ関数 (呼ばれる DLL の名前と、.def)。
const GUEST_DLLS: [(&str, &str); 2] = [("kernel32", "guest/crt/kernelbase.def"), ("msvcrt", "guest/crt/msvcrt.def")];

pub(crate) fn windows(root: &Path) -> Result<(Vec<Functions>, Vec<Methods>), String> {
    let exported = exported(root)?;
    let mut tables: BTreeMap<String, (BTreeSet<String>, BTreeSet<String>)> = BTreeMap::new();
    let mut methods = Vec::new();
    for &dll in Dll::ALL {
        if !dll.is_hosted() {
            let (ours, wide) = tables.entry(dll.name().to_owned()).or_default();
            for one in SHELF.apis(dll) {
                ours.insert(one.name.to_owned());
                if one.widths != Widths::Narrow {
                    wide.insert(one.name.to_owned());
                }
            }
        }
        for interface in SHELF.interfaces(dll) {
            let missing: Vec<String> = interface
                .slots
                .iter()
                .filter_map(|slot| match slot {
                    Slot::Missing(name) => Some((*name).to_owned()),
                    Slot::Api(_) => None,
                })
                .collect();
            methods.push(Methods { dll: dll.name().to_owned(), interface: interface.name.to_owned(), implemented: interface.slots.iter().filter(|slot| matches!(slot, Slot::Api(_))).count(), missing });
        }
    }
    for (dll, def) in GUEST_DLLS {
        tables.entry(dll.to_owned()).or_default().0.extend(api::definitions(&read(&root.join(def))?));
    }
    for line in read(&root.join("crates/sake/src/win/win64/apis.tsv"))?.lines() {
        let mut cells = line.split('\t');
        if let (Some(dll), Some(name)) = (cells.next(), cells.next()) {
            tables.entry(dll.to_owned()).or_default().1.insert(name.to_owned());
        }
    }
    let functions = tables.iter().map(|(dll, (ours, wide))| api::functions(dll, ours, wide, exported.get(dll))).collect();
    Ok((functions, methods))
}

/// Linux の i386 のシステムコールの番号の数 (Linux 6.8 の arch/x86/entry/syscalls/syscall_32.tbl から作る asm/unistd_32.h の `__NR_` の数)。
const LINUX_I386: usize = 451;

/// `guest/<directory>` の、拡張子 `extension` のプログラムの数。
fn programs(root: &Path, directory: &str, extension: &str) -> Result<usize, String> {
    Ok(files(&root.join("guest").join(directory))?.iter().filter(|path| path.extension().is_some_and(|found| found == extension)).count())
}

fn counted(what: &str, have: usize, of: Option<usize>) -> Count {
    Count { what: what.to_owned(), have, of }
}

pub(crate) fn linux(root: &Path) -> Result<Vec<Count>, String> {
    Ok(vec![
        counted("i386 のシステムコール", sake_linux::implemented::implemented(Abi::I386), Some(LINUX_I386)),
        counted("Arm64 のシステムコール", sake_linux::implemented::implemented(Abi::Arm64), None),
        counted("実機と比べている C のプログラム", programs(root, "linux", "c")?, None),
    ])
}

pub(crate) fn mac(root: &Path) -> Result<Vec<Count>, String> {
    const BASE: u64 = 0x1000_0000;
    let c = libsystem::library(BASE);
    let runtime = objc::library::library(BASE);
    let framework = foundation::library::framework(BASE, objc::library::Root(runtime.object));
    let imports = appkit::library::Imports { object: objc::library::Root(runtime.object), send: appkit::library::Send(BASE), exit: appkit::library::Exit(BASE) };
    let application = appkit::library::appkit(BASE, imports);
    Ok(vec![
        counted("libSystem の名前", c.symbols.len(), None),
        counted("libobjc の名前", runtime.symbols.len(), None),
        counted("Foundation・CoreFoundation の名前", framework.symbols.len(), None),
        counted("AppKit の名前", application.symbols.len(), None),
        counted("実機と比べている Objective-C のプログラム", programs(root, "mac", "m")?, None),
    ])
}

#[cfg(test)]
mod tests {
    use super::{Path, linux, mac, windows};

    /// リポジトリの表と記録から、空でない数が出て、実装の数は公開する数を超えない。
    #[test]
    fn the_repository_is_counted() {
        let root = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
        let counted = windows(root).map(|(functions, methods)| {
            let kernel32 = functions.iter().any(|one| one.dll == "kernel32" && one.implemented > 0 && one.exported.is_some());
            let within = functions.iter().all(|one| one.exported.is_none_or(|exported| one.implemented <= exported) && one.wide <= one.implemented);
            (kernel32, within, methods.is_empty())
        });
        assert_eq!(counted, Ok((true, true, false)));
        assert!(linux(root).is_ok_and(|rows| rows.iter().all(|row| row.have > 0)));
        assert!(mac(root).is_ok_and(|rows| rows.iter().all(|row| row.have > 0)));
    }
}
