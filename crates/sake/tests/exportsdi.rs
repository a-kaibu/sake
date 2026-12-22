//! 後から測った dinput.dll・dinput8.dll の export の名前 (guest/exportsdi.golden) の形を確かめる。名前と互換層の関数の表の突き合わせは
//! crates/sake/tests/exports.rs が guest/exports.golden と合わせて行う。

use sake_testkit::EXPORTSDI_GOLDEN;

/// golden は dinput.dll と dinput8.dll の行だけを持ち、それぞれに names= の数だけ、重なりの無い名前の行が続く。
#[test]
fn both_directinput_dlls_are_listed_with_their_declared_names() -> Result<(), String> {
    let text = std::str::from_utf8(EXPORTSDI_GOLDEN).map_err(|error| format!("guest/exportsdi.golden が UTF-8 でない: {error}"))?;
    let mut lines = text.split("\r\n").filter(|line| !line.is_empty()).peekable();
    if lines.next() != Some("exportsdi: start") {
        return Err("初めの行が exportsdi: start でない".to_owned());
    }
    for (head, declared) in [("dinput.dll functions=0x00000007 names=0x00000007", 7), ("dinput8.dll functions=0x00000006 names=0x00000006", 6)] {
        if lines.next() != Some(head) {
            return Err(format!("DLL の行 {head} が無い"));
        }
        let mut names = std::collections::BTreeSet::new();
        let mut count = 0usize;
        while let Some(name) = lines.next_if(|line| line.starts_with(' ')) {
            names.insert(name);
            count += 1;
        }
        if count != declared || names.len() != count {
            return Err(format!("{head}: 名前が {count} 個 (重なりを除いて {} 個)", names.len()));
        }
    }
    if lines.collect::<Vec<_>>() != ["exportsdi: end"] {
        return Err("終わりの行が exportsdi: end だけでない".to_owned());
    }
    Ok(())
}
