//! Windows 実機の DLL が export する名前 (guest/exports.golden) から、sake の表 (`OUT_DIR/exports_table.rs`) を作る。
//!
//! guest/exports.golden の行 (書き方は guest/exports.c):
//! - `<dll> functions=0x.. names=0x..`: DLL の行。続く行がその DLL の名前。
//! - ` <名前>`: 一つ前の DLL の行の DLL が export する名前 (export の表の順、名前の順)。
//! - `<dll> missing`: 読み込めなかった DLL (表に入れない)。
//!
//! 表は実機の出力だけから作る。名前が DLL の行より前にあるか、DLL の名前の数が行の names= と合わなければ、ビルドを失敗させる。

use std::fmt::Write as _;

/// 一つの DLL の名前の並び。
struct Exported {
    /// ".dll" を外した小文字の名前。
    stem: String,
    /// DLL の行の names= の数。
    declared: usize,
    /// 続く行の名前。
    names: Vec<String>,
}

/// guest/exports.golden を DLL ごとの名前に分ける。
fn parse(golden: &str) -> Result<Vec<Exported>, String> {
    let mut dlls: Vec<Exported> = Vec::new();
    for line in golden.lines() {
        let line = line.strip_suffix('\r').unwrap_or(line);
        if let Some(name) = line.strip_prefix(' ') {
            let dll = dlls.last_mut().ok_or_else(|| format!("名前 {name} が DLL の行より前にある"))?;
            dll.names.push(name.to_owned());
            continue;
        }
        let mut words = line.split(' ');
        let (Some(file), Some(second)) = (words.next(), words.next()) else { continue };
        let Some(stem) = file.strip_suffix(".dll") else { continue };
        if second == "missing" {
            continue;
        }
        let names = words.next().and_then(|word| word.strip_prefix("names=0x")).ok_or_else(|| format!("names= の無い DLL の行: {line}"))?;
        let declared = usize::from_str_radix(names, 16).map_err(|error| format!("{line}: {error}"))?;
        dlls.push(Exported { stem: stem.to_ascii_lowercase(), declared, names: Vec::new() });
    }
    for dll in &dlls {
        if dll.names.len() != dll.declared {
            return Err(format!("{}.dll の名前が {} 個で、names= の {} と合わない", dll.stem, dll.names.len(), dll.declared));
        }
    }
    Ok(dlls)
}

/// guest/exports.golden から `WINDOWS_EXPORTS` (DLL の ".dll" を外した小文字の名前と、export の名前の昇順の並び) を作る。
pub fn generate(golden: &str) -> Result<String, String> {
    let mut dlls = parse(golden)?;
    dlls.sort_by(|a, b| a.stem.cmp(&b.stem));
    let mut out = String::new();
    writeln!(out, "/// guest/exports.golden の DLL ごとの export の名前 (DLL の名前の順、名前はバイトの昇順)。").map_err(|error| error.to_string())?;
    writeln!(out, "pub(in crate::win) static WINDOWS_EXPORTS: [(&str, &[&str]); {}] = [", dlls.len()).map_err(|error| error.to_string())?;
    for dll in &mut dlls {
        dll.names.sort();
        dll.names.dedup();
        write!(out, "({:?}, &[", dll.stem).map_err(|error| error.to_string())?;
        for name in &dll.names {
            write!(out, "{name:?},").map_err(|error| error.to_string())?;
        }
        out.push_str("]),\n");
    }
    out.push_str("];\n");
    Ok(out)
}
