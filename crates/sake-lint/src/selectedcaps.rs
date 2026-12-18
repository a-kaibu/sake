//! GetDeviceCaps はメモリ DC に選んだビットマップによらず画面の DC と同じ値を返す (Windows 実機 guest/dibcaps.golden:
//! 8・16・24・32 ビットの DIB、上から下の DIB、互換のビットマップの全ての番号)。build.rs は表を作る前に、その golden に
//! 違う番号の行が無いことを確かめる。
//!
//! 意味は上の縦断シナリオの試験が Windows 実機の結果と比べる。

use crate::pinned::body;
use crate::{Repo, Report, Rule};

/// GetDeviceCaps。
const DEVICE: &str = "crates/sake/src/win/gdi32/device.rs";
/// 表を作る所。
const INDEXED: &str = "crates/sake/build/indexed.rs";
/// 表を作る前に確かめる行。
const CHECKED: &str = "    selected_caps_match_screen(selected)?;";

/// GetDeviceCaps が選んだビットマップで値を変えず、build.rs が根拠の golden を確かめる。
pub fn selected_caps(repo: &Repo, report: &mut Report) {
    let caps = body(repo.text(DEVICE), "get_device_caps");
    if caps.contains("default_bitmap") || caps.contains("Surface::Bitmap") {
        report.add(DEVICE, 1, "get_device_caps が選んだビットマップで扱いを変える (実機はどのビットマップでも画面の DC と同じ)");
    }
    if !body(repo.text(INDEXED), "device_caps").contains(CHECKED) {
        report.add(INDEXED, 1, "device_caps が guest/dibcaps.golden (選んだビットマップでも同じ値) を確かめない");
    }
}

/// 自己試験: 既定でないビットマップを選んだメモリ DC を拒む。
pub(crate) fn refuses_selected(repo: &mut Repo) {
    repo.edit(DEVICE, |text| {
        text.replacen(
            "    if object.is_none() {",
            "    if matches!(object, Some(Object::Dc(dc)) if matches!(dc.state.surface, Surface::Bitmap(bitmap) if bitmap != win.gdi32.default_bitmap())) {\n        return Err(unsupported(API, \"既定でないビットマップを選んだメモリ DC\"));\n    }\n    if object.is_none() {",
            1,
        )
    });
}

/// 自己試験: 根拠の golden を確かめない。
pub(crate) fn unchecked(repo: &mut Repo) {
    repo.edit(INDEXED, |text| text.replacen(CHECKED, "    let _ = selected;", 1));
}

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "selected-caps",
    kind: crate::Kind::Pin,
    about: "GetDeviceCaps はメモリ DC に選んだビットマップによらず画面の DC と同じ値で、build.rs が guest/dibcaps.golden に違う番号の無いことを確かめる (Windows 実機)",
    check: selected_caps,
    breaks: &[refuses_selected, unchecked],
};
