//! Windows 実機で測った guest/icons.golden から、LoadIconA・LoadCursorA(NULL, 番号) の結果の表を作る。

use sake_tablegen::{Lines, MARK, hex};

/// guest/icons.golden から LoadIconA・LoadCursorA (NULL のモジュール) の番号ごとの結果の表 (`LOADED_ICONS`・
/// `LOADED_CURSORS`) を作る。
///
/// 行は `icon.I=P error=E again=A same_as=S` (書き方は guest/icons.c)。二度目に違う
/// ハンドルを返す番号と、前の番号と同じハンドルを返す番号は表の形 (番号ごとに別の共有のハンドル) に収まらないので失敗。
pub fn system_icons(golden: &str) -> Result<String, String> {
    let mut out = String::new();
    for (kind, name) in [("icon.", "LOADED_ICONS"), ("cursor.", "LOADED_CURSORS")] {
        let mut entries = Vec::new();
        for line in golden.lines() {
            let Some(rest) = line.strip_prefix(kind) else {
                continue;
            };
            let (id, rest) = rest.split_once('=').ok_or_else(|| format!("= の無い行: {line}"))?;
            let (present, rest) = rest.split_once(" error=").ok_or_else(|| format!("error の無い行: {line}"))?;
            let (error, rest) = rest.split_once(" again=").ok_or_else(|| format!("again の無い行: {line}"))?;
            let (again, same) = rest.split_once(" same_as=").ok_or_else(|| format!("same_as の無い行: {line}"))?;
            if hex(again)? != 1 || hex(same)? != u32::MAX {
                return Err(format!("番号ごとに別の共有のハンドルでない: {line}"));
            }
            let loaded = match (hex(present)?, hex(error)?) {
                (1, MARK) => "Loaded::Shared".to_owned(),
                (0, MARK) => "Loaded::Null".to_owned(),
                (0, error) => format!("Loaded::Missing(WinError::code::<{error:#x}>())"),
                (present, error) => return Err(format!("表に収まらない結果 {present:#x} {error:#x}: {line}")),
            };
            entries.push(format!("({}, {loaded})", hex(id)?));
        }
        out.line(format_args!("/// Windows 実機で測った {}A(NULL, 番号) の結果 (guest/icons.golden から build.rs が作る)。", if name == "LOADED_ICONS" { "LoadIcon" } else { "LoadCursor" }));
        out.line(format_args!("const {name}: [(u32, Loaded); {}] = [{}];", entries.len(), entries.join(", ")));
    }
    Ok(out)
}
