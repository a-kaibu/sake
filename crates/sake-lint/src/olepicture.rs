//! OleLoadPicture の絵と流れの、Windows 実機 (guest/olepicture.golden) で測った規則を実装が守る。
//!
//! - 絵は下から上の DIB (実機の DIB の先頭の行は絵の一番下の行): 行を逆の順に書く。
//! - CreateStreamOnHGlobal・OleLoadPicture・流れの Release (参照が 0) は最後のエラーを 0 にし、Render は変えない。
//! - HIMETRIC の大きさは MulDiv(画素, 2540, 96)。
//! - OleLoadPicture は流れの参照を増やさない (後の Release が 0)。
//!
//! 意味は上の縦断シナリオの試験が Windows 実機の結果と比べる。

use crate::accel::body;
use crate::{Repo, Report, Rule};

/// 絵と流れ。
const PICTURE: &str = "crates/sake/src/win/picture/mod.rs";
/// 絵の DIB を作る所。
const GDI: &str = "crates/sake/src/win/gdi/api.rs";
/// 下から上に並べる行。
const BOTTOM_UP: &str = "for (line, target) in rows.rev().zip(";
/// 最後のエラーを 0 にする行。
const ZERO: &str = "win.set_last_error(env, at.thread, WinError::SUCCESS)?;";
/// HIMETRIC の換算。
const HIMETRIC: &str = "mul_div(pixels, HIMETRIC_INCH, SCREEN_DPI)";

/// 絵と流れの関数が測った規則を守る。
pub fn ole_picture(repo: &Repo, report: &mut Report) {
    if !body(repo.text(GDI), "picture_dib").contains(BOTTOM_UP) {
        report.add(GDI, 1, "picture_dib が行を下から上に並べない (実機の絵は下から上の DIB)");
    }
    let text = repo.text(PICTURE);
    for name in ["create_stream_on_hglobal", "ole_load_picture", "stream_release"] {
        if !body(text, name).contains(ZERO) {
            report.add(PICTURE, 1, format!("{name} が最後のエラーを 0 にしない (実機は 0 にする)"));
        }
    }
    for name in ["render", "picture_release", "get_handle", "get_type", "get_width", "get_height"] {
        if body(text, name).contains("set_last_error") {
            report.add(PICTURE, 1, format!("{name} が最後のエラーを変える (実機は変えない)"));
        }
    }
    if !body(text, "himetric").contains(HIMETRIC) {
        report.add(PICTURE, 1, "himetric が MulDiv(画素, 2540, 96) でない");
    }
    if body(text, "ole_load_picture").contains("refs") {
        report.add(PICTURE, 1, "ole_load_picture が流れの参照の数に触れる (実機は増やさない)");
    }
}

/// 自己試験: 絵を上から下に並べる。
pub(crate) fn top_down(repo: &mut Repo) {
    repo.edit(GDI, |text| text.replacen(BOTTOM_UP, "for (line, target) in rows.zip(", 1));
}

/// 自己試験: OleLoadPicture が最後のエラーを変えない。
pub(crate) fn load_keeps_error(repo: &mut Repo) {
    repo.edit(PICTURE, |text| text.replacen(&format!("    match put(win, env, at, API, out, &addr.to_le_bytes(), 0x8000_4003)? {{\n        Ok(()) => {{}}\n        Err(reply) => return Ok(reply),\n    }}\n    {ZERO}\n"), "    match put(win, env, at, API, out, &addr.to_le_bytes(), 0x8000_4003)? {\n        Ok(()) => {}\n        Err(reply) => return Ok(reply),\n    }\n", 1));
}

/// 自己試験: Render が最後のエラーを 0 にする。
pub(crate) fn render_zeroes(repo: &mut Repo) {
    repo.edit(PICTURE, |text| text.replacen("    super::gdi::draw_bitmap(win, env, API, dc, origin, picture.bitmap)?;\n", "    super::gdi::draw_bitmap(win, env, API, dc, origin, picture.bitmap)?;\n    win.set_last_error(env, at.thread, WinError::SUCCESS)?;\n", 1));
}

/// 自己試験: HIMETRIC を 72 DPI で換算する。
pub(crate) fn wrong_dpi(repo: &mut Repo) {
    repo.edit(PICTURE, |text| text.replacen(HIMETRIC, "mul_div(pixels, HIMETRIC_INCH, 72)", 1));
}

/// 自己試験: OleLoadPicture が流れの参照を増やす。
pub(crate) fn retains_stream(repo: &mut Repo) {
    repo.edit(PICTURE, |text| text.replacen("    if size != 0 {\n        return Err(unsupported(API, \"0 でない lSize\"));", "    if let Some(object) = win.pictures.objects.get_mut(&stream) {\n        object.refs = object.refs.wrapping_add(1);\n    }\n    if size != 0 {\n        return Err(unsupported(API, \"0 でない lSize\"));", 1));
}

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "ole-picture",
    about: "OleLoadPicture の絵は下から上の DIB、CreateStreamOnHGlobal・OleLoadPicture・流れの最後の Release は最後のエラーを 0 にし Render・get・絵の Release は変えない、HIMETRIC は MulDiv(画素, 2540, 96)、流れの参照は増やさない (Windows 実機 guest/olepicture)",
    check: ole_picture,
    breaks: &[top_down, load_keeps_error, render_zeroes, wrong_dpi, retains_stream],
};
