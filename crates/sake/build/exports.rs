//! Windows 実機の DLL が export する名前 (guest/exports*.golden の全て) から、sake の表 (`OUT_DIR/exports_table.rs`) を作る。
//!
//! guest/exports*.golden の行 (書き方は guest/exports.c):
//! - `<dll> functions=0x.. names=0x..`: DLL の行。続く行がその DLL の名前。
//! - ` <名前>`: 一つ前の DLL の行の DLL が export する名前 (export の表の順、名前の順)。
//! - `<dll> missing`: 読み込めなかった DLL (表に入れない)。
//!
//! 表は実機の出力だけから作る。名前が DLL の行より前にあるか、DLL の名前の数が行の names= と合わなければ、ビルドを失敗させる。

use crate::emit::Lines;
use std::path::{Path, PathBuf};

/// `guest` の下の、export の名前の golden (`exports*.golden`) のパス (名前の順)。
///
/// # 契約
/// - 拒む: ディレクトリを読めないか、一つも無ければ `Err`
/// - 後: 名前が `exports` で始まり `.golden` で終わるファイルのパス
pub fn goldens(guest: &Path) -> Result<Vec<PathBuf>, String> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(guest).map_err(|error| format!("{}: {error}", guest.display()))? {
        let path = entry.map_err(|error| format!("{}: {error}", guest.display()))?.path();
        let name = path.file_name().and_then(|name| name.to_str()).unwrap_or_default();
        if name.starts_with("exports") && name.ends_with(".golden") {
            found.push(path);
        }
    }
    found.sort();
    if found.is_empty() { Err(format!("{}: exports*.golden が無い", guest.display())) } else { Ok(found) }
}

/// 一つの DLL の名前の並び。
struct Exported {
    /// ".dll" を外した小文字の名前 (他の拡張子はそのまま)。
    stem: String,
    /// DLL の行の names= の数。
    declared: usize,
    /// 続く行の名前。
    names: Vec<String>,
}

/// guest/exports*.golden をつないだものを DLL ごとの名前に分ける。
fn parse(golden: &str) -> Result<Vec<Exported>, String> {
    let mut dlls: Vec<Exported> = Vec::new();
    for line in golden.lines() {
        let line = line.strip_suffix('\r').unwrap_or(line);
        if let Some(name) = line.strip_prefix(' ') {
            let dll = dlls.last_mut().ok_or_else(|| format!("名前 {name} が DLL の行より前にある"))?;
            dll.names.push(name.to_owned());
            continue;
        }
        // DLL の行でない行 (`exports: start` と `exports: end`)。
        let mut words = line.split(' ');
        let (Some(file), Some(second)) = (words.next(), words.next()) else { continue };
        if file.ends_with(':') || second == "missing" {
            continue;
        }
        let stem = file.strip_suffix(".dll").unwrap_or(file);
        let names = words.next().and_then(|word| word.strip_prefix("names=0x")).ok_or_else(|| format!("names= の無い DLL の行: {line}"))?;
        let declared = usize::from_str_radix(names, 16).map_err(|error| format!("{line}: {error}"))?;
        dlls.push(Exported { stem: stem.to_ascii_lowercase(), declared, names: Vec::new() });
    }
    for dll in &dlls {
        if dll.names.len() != dll.declared {
            return Err(format!("{} の名前が {} 個で、names= の {} と合わない", dll.stem, dll.names.len(), dll.declared));
        }
    }
    Ok(dlls)
}

/// guest/exports*.golden をつないだものから `WINDOWS_EXPORTS` (DLL の ".dll" を外した小文字の名前と、export の名前の昇順の並び) を作る。
pub fn generate(golden: &str) -> Result<String, String> {
    let mut dlls = parse(golden)?;
    dlls.sort_by(|a, b| a.stem.cmp(&b.stem));
    if let Some(twice) = dlls.windows(2).find_map(|pair| match pair {
        [a, b] if a.stem == b.stem => Some(&a.stem),
        _ => None,
    }) {
        return Err(format!("{twice} が二つの golden にある"));
    }
    let mut out = String::new();
    out.item("guest/exports*.golden の DLL ごとの export の名前 (DLL の名前の順、名前はバイトの昇順)。", format_args!("pub(in crate::win) static WINDOWS_EXPORTS: [(&str, &[&str]); {}] = [", dlls.len()));
    for dll in &mut dlls {
        dll.names.sort();
        dll.names.dedup();
        out.put(format_args!("({:?}, &[", dll.stem));
        for name in &dll.names {
            out.put(format_args!("{name:?},"));
        }
        out.push_str("]),\n");
    }
    out.push_str("];\n");
    Ok(out)
}

/// 序数の golden (`guest/ordinals.golden`) の一つの DLL: ".dll" を外した小文字の名前と、入口のある序数とその名前。
struct Numbered {
    stem: String,
    entries: Vec<(u16, Option<String>)>,
}

/// guest/ordinals.golden を DLL ごとに分ける。DLL の行は `<dll> first=0x.. functions=0x..`、続く ` 0x<序数>[ <名前>]` がその入口。
fn parse_ordinals(golden: &str) -> Result<Vec<Numbered>, String> {
    let mut dlls: Vec<Numbered> = Vec::new();
    for line in golden.lines() {
        let line = line.strip_suffix('\r').unwrap_or(line);
        if let Some(entry) = line.strip_prefix(' ') {
            let (number, name) = entry.split_once(' ').map_or((entry, None), |(number, name)| (number, Some(name.to_owned())));
            let digits = number.strip_prefix("0x").ok_or_else(|| format!("序数でない行: {line}"))?;
            let number = u16::from_str_radix(digits.trim_start_matches('0'), 16).map_err(|error| format!("{line}: {error}"))?;
            let dll = dlls.last_mut().ok_or_else(|| format!("序数 {number} が DLL の行より前にある"))?;
            if dll.entries.last().is_some_and(|(before, _)| *before >= number) {
                return Err(format!("{} の序数 {number} が昇順でない", dll.stem));
            }
            dll.entries.push((number, name));
        } else if let Some((file, rest)) = line.split_once(' ')
            && rest.starts_with("first=")
        {
            dlls.push(Numbered { stem: file.strip_suffix(".dll").unwrap_or(file).to_ascii_lowercase(), entries: Vec::new() });
        }
    }
    if dlls.is_empty() { Err("guest/ordinals.golden に DLL が無い".to_owned()) } else { Ok(dlls) }
}

/// guest/ordinals.golden から `WINDOWS_ORDINALS` (DLL の名前と、入口のある序数とその名前の昇順の並び) を作る。
pub fn generate_ordinals(golden: &str) -> Result<String, String> {
    let mut dlls = parse_ordinals(golden)?;
    dlls.sort_by(|a, b| a.stem.cmp(&b.stem));
    let mut out = String::new();
    out.item(
        "guest/ordinals.golden の DLL ごとの、入口のある序数とその名前 (DLL の名前の順、序数の昇順)。",
        format_args!("pub(in crate::win) static WINDOWS_ORDINALS: [(&str, &[(u16, Option<&str>)]); {}] = [", dlls.len()),
    );
    for dll in &dlls {
        out.put(format_args!("({:?}, &[", dll.stem));
        for (number, name) in &dll.entries {
            out.put(format_args!("({number}, {name:?}),"));
        }
        out.push_str("]),\n");
    }
    out.push_str("];\n");
    Ok(out)
}
