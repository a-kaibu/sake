//! 実機の記録と試験の入力がそろっているか、ゲストを作る前に確かめる。

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use sake_guestbuild::{guests, linux, resource_files};
use sake_guestbuild::record::{Measured, matches, measured_there};

fn guest(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../guest").join(name)
}

#[test]
fn every_recorded_difference_applies_to_its_golden() {
    let list = guests::read(&guest("")).unwrap();
    let mut seen = 0_usize;
    for entry in std::fs::read_dir(guest("windows-2025")).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_stem().unwrap().to_str().unwrap();
        let entry = list.iter().find(|entry| entry.name == name).unwrap();
        let golden = std::fs::read(guest(&format!("{name}.golden"))).unwrap();
        let changes = std::fs::read_to_string(&path).unwrap();
        let native = measured_there(&golden, &changes).unwrap();
        let measured = Measured { changes: &changes, two_ways: entry.two_ways, same: &entry.same };
        assert_eq!(matches(&golden, Some(measured), &native), Ok(true), "{name}");
        assert_eq!(matches(&golden, Some(measured), &golden), Ok(entry.two_ways), "{name}");
        if entry.two_ways {
            // 二通りは CI の Windows だけ。片方の前半と他方の後半をつなげた結果は通さない。
            assert_eq!(matches(&golden, None, &native), Ok(false), "{name}");
            let mut mixed = native.clone();
            let at = golden.iter().zip(&native).position(|(a, b)| a != b).unwrap();
            mixed[at] = golden[at];
            if mixed != golden {
                assert_eq!(matches(&golden, Some(measured), &mixed), Ok(false), "{name}");
            }
        }
        seen += 1;
    }
    assert!(seen > 80);
}

/// 一覧から源へ、記録から一覧への両方向。逆の向きだけでは、一覧の行と一緒に源を消すと記録が残っても気付かない。
#[test]
fn windows_guests_have_sources_and_records_have_guests() {
    let names: BTreeSet<_> = guests::read(&guest("")).unwrap().into_iter().map(|entry| entry.name).collect();
    for name in &names {
        assert!(guest(&format!("{name}.c")).is_file(), "guest/{name}.c が無い");
    }
    let mut recorded = 0;
    for file in fs::read_dir(guest("")).unwrap() {
        let path = file.unwrap().path();
        if matches!(path.extension().and_then(|suffix| suffix.to_str()), Some("golden" | "stderr")) {
            assert!(names.contains(path.file_stem().unwrap().to_str().unwrap()), "{} に対応する guest/guests.toml の行が無い", path.display());
            recorded += 1;
        }
    }
    println!("Windows の登録 {} 件、標準出力と標準エラーの記録 {recorded} ファイル", names.len());
}

/// 資源の宣言からファイルへ、資源のディレクトリから宣言へ。他のゲストと共有するファイルも数える。
#[test]
fn windows_resources_are_reachable() {
    let mut used = BTreeSet::new();
    let mut stored = BTreeSet::new();
    for file in fs::read_dir(guest("")).unwrap() {
        let script = file.unwrap().path();
        if script.extension().is_none_or(|extension| extension != "rc") {
            continue;
        }
        let data = script.with_extension("");
        if data.is_dir() {
            stored.extend(sake_guestbuild::tool::walk(&data).unwrap().into_iter().filter(|path| path.is_file()));
        }
        for name in resource_files(&fs::read_to_string(&script).unwrap()) {
            let path = guest(name);
            if path.extension().is_some_and(|extension| extension == "dll") {
                // 出力ディレクトリで作る DLL には .c と .def がある。
                assert!(path.with_extension("c").is_file() && path.with_extension("def").is_file(), "{} が使う {name} の材料が無い", script.display());
            } else {
                assert!(path.is_file(), "{} が使う {name} が無い", script.display());
                used.insert(path);
            }
        }
    }
    let orphaned: Vec<_> = stored.difference(&used).collect();
    assert!(orphaned.is_empty(), ".rc から参照されない資源 {orphaned:?}");
    println!("Windows の .rc と同名のディレクトリの資源 {} ファイル", stored.len());
}

/// 標準出力が空でも記録である。SIGABRT の終了コードはシェルが書いた 134 のまま読む。
#[test]
fn macos_has_both_stdout_and_exit_for_every_recording() {
    let mut outputs = BTreeSet::new();
    let mut statuses = BTreeSet::new();
    for entry in fs::read_dir(guest("mac/golden")).unwrap() {
        let path = entry.unwrap().path();
        match path.extension().and_then(|extension| extension.to_str()) {
            Some("stdout") => {
                outputs.insert(path.with_extension(""));
            }
            Some("exit") => {
                assert!(fs::read_to_string(&path).unwrap().trim().parse::<u8>().is_ok(), "{} の終了コードが読めない", path.display());
                statuses.insert(path.with_extension(""));
            }
            _ => {}
        }
    }
    let missing: Vec<_> = outputs.symmetric_difference(&statuses).collect();
    assert!(missing.is_empty(), ".stdout と .exit がそろわない記録 {missing:?}");
    assert!(!outputs.is_empty());
    println!("macOS の標準出力と終了コード {} 組", outputs.len());
}

/// Linux は同じ C の源から CPU・スタックの印・動的リンカを変えて複数の ELF を作る。Rust のゲストは試験が別に作る。
#[test]
fn linux_builds_every_c_source_and_never_overwrites_a_program() {
    let fixed = linux::GUESTS.iter().map(|(_, source, name, _)| (*source, *name));
    let relative = linux::RELATIVE.iter().map(|(_, source, name, _)| (*source, *name));
    let mut made = BTreeSet::new();
    let mut listed = BTreeSet::new();
    for (source, name) in fixed.chain(relative) {
        assert!(made.insert(name), "linux-{name}.elf を二度作る");
        listed.insert(guest(&format!("linux/{source}.c")));
    }
    let present: BTreeSet<_> = fs::read_dir(guest("linux")).unwrap().map(|entry| entry.unwrap().path()).filter(|path| path.extension().is_some_and(|ext| ext == "c")).collect();
    let missing: Vec<_> = present.symmetric_difference(&listed).collect();
    assert!(missing.is_empty(), "guest/linux と sake_guestbuild::linux の一覧が違う {missing:?}");
    println!("Linux の C の源 {} ファイル、作る ELF {} 本", present.len(), made.len());
}
