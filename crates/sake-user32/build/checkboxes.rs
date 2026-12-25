//! 系のビットマップ OBM_CHECKBOXES (Delphi のフォームが使う絵) の表を、日本語版 Windows 実機の出力 guest/wizfont.ja-golden から作る。

use sake_tablegen::{MARK, debug_table, field, hex, u32_table, value_error};

/// 見出し `boxes=` から後の行から `CHECK_BOXES_SIZE` (幅と高さ)、`CHECK_BOXES_COLORS` (0x00RRGGBB の色)、
/// `CHECK_BOXES_PIXELS` (上の行からの色の番号) を作る。32 ビットの装置のビットマップでないか、行か列の数が大きさと違うか、
/// 最後のエラーを変えたなら失敗。
pub fn check_boxes(golden: &str) -> Result<String, String> {
    let mut lines = golden.lines().skip_while(|line| !line.starts_with("boxes="));
    let mut next = || lines.next().ok_or("途中で終わる");
    let (made, error) = value_error(next()?.trim_start_matches("boxes="))?;
    let object = next()?;
    if (made, error) != (1, MARK) || field(object, "bits")? != 32 || field(object, "planes")? != 1 || field(object, "error")? != MARK {
        return Err(format!("測った形でない: {object}"));
    }
    let (width, height) = (field(object, "width")?, field(object, "height")?);
    if value_error(next()?.trim_start_matches("pixels="))? != (height.cast_signed(), MARK) {
        return Err("読んだ行の数が高さと違う".to_owned());
    }
    let mut pixels: Vec<u8> = Vec::new();
    for _ in 0..height {
        let row = next()?.as_bytes();
        if u32::try_from(row.len()).ok() != Some(width) {
            return Err(format!("行の幅が {width} でない: {}", row.len()));
        }
        for &name in row {
            pixels.push(name.checked_sub(b'a').ok_or("色の名前でない")?);
        }
    }
    let mut colors: Vec<u32> = Vec::new();
    while let Some(color) = next()?.strip_prefix("color=") {
        colors.push(hex(color)?);
    }
    if pixels.iter().any(|&pixel| usize::from(pixel) >= colors.len()) {
        return Err("色の表の外の番号".to_owned());
    }
    let mut out = format!("/// OBM_CHECKBOXES の幅と高さ (guest/wizfont.ja-golden から build.rs が作る)。\npub const CHECK_BOXES_SIZE: (u32, u32) = ({width}, {height});\n");
    out.push_str(&u32_table("OBM_CHECKBOXES の色 (0x00RRGGBB)。", "CHECK_BOXES_COLORS", &colors));
    out.push_str(&debug_table("OBM_CHECKBOXES の画素 (上の行から、CHECK_BOXES_COLORS の番号)。", "pub static CHECK_BOXES_PIXELS", "u8", &pixels));
    Ok(out)
}
