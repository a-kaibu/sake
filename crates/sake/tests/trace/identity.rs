//! 記録の、ビルドとランタイムの名前。

use proptest::prelude::*;
use sake_host_fake::Behavior;
use sake::run::{Options, Reference};
use sake_trace::ReplayError;
use sake_trace as trace;
use sake_testkit::HEADLESS;
use crate::tools::*;

/// ワークスペースの根からの相対パスで、`dir` 以下の全てのファイル。
fn sources(root: &std::path::Path, dir: &std::path::Path, out: &mut Vec<String>) -> Result<(), Box<dyn std::error::Error>> {
    let mut pending = vec![dir.to_path_buf()];
    while let Some(next) = pending.pop() {
        let Ok(entries) = std::fs::read_dir(&next) else { continue };
        for entry in entries {
            let path = entry?.path();
            if path.is_dir() {
                pending.push(path);
            } else {
                out.push(path.strip_prefix(root)?.to_str().ok_or("UTF-8 でないパス")?.replace('\\', "/"));
            }
        }
    }
    Ok(())
}

/// ビルドの識別は、実行結果に効く全てのファイル (各 crate の src・build script・Cargo.toml、
/// guest/ の C のランタイムのソースと表の元の測った出力、固定した依存) を含み、その内容のハッシュである。
/// 含めるべきファイルは、build.rs の選び方を写さずに、ディレクトリを見て数える (レビュー c874c9f §1.4)。
#[test]
fn the_build_identity_names_the_sources_it_was_built_from() {
    use sha2::{Digest, Sha256};
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap();
    let listed: sake_ordered::BTreeSet<&str> = sake_windows::trace::BUILD_FILES.lines().collect();
    let mut wanted = vec!["Cargo.toml".to_owned(), "Cargo.lock".to_owned(), "guest/cp932.golden".to_owned()];
    sources(&root, &root.join("guest/crt"), &mut wanted).unwrap();
    for entry in std::fs::read_dir(root.join("crates")).unwrap() {
        let dir = entry.unwrap().path();
        for file in ["Cargo.toml", "build.rs"] {
            if dir.join(file).is_file() {
                wanted.push(dir.join(file).strip_prefix(&root).unwrap().to_str().unwrap().replace('\\', "/"));
            }
        }
        sources(&root, &dir.join("src"), &mut wanted).unwrap();
        sources(&root, &dir.join("build"), &mut wanted).unwrap();
    }
    // guest/crt の C が import する関数の表も、DLL の中身を決める。
    for def in ["guest/kernel32.def", "guest/sake.def", "guest/sakequartz.def", "guest/sakeuser32.def"] {
        wanted.push(def.to_owned());
    }
    let missing: Vec<_> = wanted.iter().filter(|file| !listed.contains(file.as_str())).collect();
    assert!(missing.is_empty(), "ビルドの識別に入っていない: {missing:?}");
    assert!(listed.iter().any(|file| file.ends_with("/build.rs")) && listed.contains("guest/crt/msvcrt.c"));
    // 識別は、一覧のファイルの内容のハッシュ。
    let mut hash = Sha256::new();
    for file in &listed {
        let bytes = std::fs::read(root.join(file)).unwrap();
        hash.update(file.as_bytes());
        hash.update([0]);
        hash.update(u64::try_from(bytes.len()).unwrap().to_le_bytes());
        hash.update(&bytes);
    }
    let expected: String = hash.finalize().iter().fold(String::new(), |mut text, byte| { text.push_str(&format!("{byte:02x}")); text });
    assert_eq!(sake_windows::trace::BUILD, expected, "ビルドの識別がいまのソースのハッシュでない");
    assert!(sake_windows::trace::runtime().contains(&format!(" build {expected} ")));
    // 同じ版・同じ kome で、ビルドだけが違う記録も断る。
    let (_, recorded) = record(HEADLESS, Behavior::default(), Options::default());
    let mut other = recorded;
    other.header.runtime = sake_windows::trace::runtime().replace(sake_windows::trace::BUILD, &"0".repeat(64));
    assert!(matches!(sake_windows::trace::replay(&other, &mut Reference, HEADLESS, Options::default()), Err(ReplayError::Runtime(_))));
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 256, ..ProptestConfig::default() })]

    /// 組み込んだ C のランタイムの DLL のどのバイトが変わっても、ランタイムの識別が変わる (ソースのハッシュが同じでも、組み込みの DLL だけが違うランタイムを見分ける。レビュー c874c9f §1.4)。
    #[test]
    fn the_runtime_identity_changes_with_any_byte_of_the_embedded_crt(which in any::<prop::sample::Index>(), at in any::<prop::sample::Index>(), flip in 1u8..=255) {
        let ours = trace::embedded(&sake_crt::EMBEDDED);
        let named = format!(" crt {ours}");
        prop_assert!(sake_windows::trace::runtime().ends_with(&named));
        let slot = which.index(sake_crt::EMBEDDED.len());
        let (name, bytes) = sake_crt::EMBEDDED[slot];
        let mut changed = bytes.to_vec();
        let position = at.index(changed.len());
        changed[position] ^= flip;
        let mut others = sake_crt::EMBEDDED.to_vec();
        others[slot] = (name, &changed);
        prop_assert_ne!(&trace::embedded(&others), &ours);
        // 名前だけが違っても違う。
        others[slot] = ("msvcr71.dll", bytes);
        prop_assert_ne!(trace::embedded(&others), ours);
    }
}

/// 組み込んだ C のランタイムの DLL だけが違うランタイムの記録は、再生を断る。
#[test]
fn a_trace_of_another_embedded_crt_is_refused() {
    let ours = trace::embedded(&sake_crt::EMBEDDED);
    let mut changed = sake_crt::WEB_BROWSER.to_vec();
    changed[0] ^= 1;
    let mut others = sake_crt::EMBEDDED.to_vec();
    others[3].1 = &changed;
    let theirs = trace::embedded(&others);
    let (_, recorded) = record(HEADLESS, Behavior::default(), Options::default());
    let mut other = recorded;
    other.header.runtime = sake_windows::trace::runtime().replace(&ours, &theirs);
    assert_ne!(other.header.runtime, sake_windows::trace::runtime());
    assert!(matches!(sake_windows::trace::replay(&other, &mut Reference, HEADLESS, Options::default()), Err(ReplayError::Runtime(_))));
}
