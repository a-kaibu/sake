//! タイトルバーのボタンの系のビットマップ (OBM_CLOSE・OBM_REDUCE・OBM_ZOOM・OBM_RESTORE) の表を、Windows 実機の出力
//! guest/oembmp.golden から作る。

use sake_tablegen::{MARK, field, hex, u32_table, value_error};

/// golden の見出しと表の名前。
const IMAGES: [(&str, &str); 4] = [("close", "CLOSE"), ("reduce", "REDUCE"), ("zoom", "ZOOM"), ("restore", "RESTORE")];

/// 次の行。
fn next<'a>(lines: &mut std::str::Lines<'a>) -> Result<&'a str, String> {
    lines.next().ok_or_else(|| "途中で終わる".to_owned())
}

/// 見出し `名前:` の後の行から、`*_SIZE` (幅と高さ) と `*_PIXELS` (上の行からの 32 ビット、0xSSRRGGBB) を作る。32 ビットの
/// 装置のビットマップでないか、行か列の数が大きさと違うか、最後のエラーを変えたなら失敗。
pub fn caption_buttons(golden: &str) -> Result<String, String> {
    let mut out = String::new();
    for (title, name) in IMAGES {
        let header = format!("{title}:");
        let mut lines = golden.lines();
        if !lines.any(|line| line == header) {
            return Err(format!("{header} の行が無い"));
        }
        if value_error(next(&mut lines)?.trim_start_matches("loaded="))? != (1, MARK) {
            return Err(format!("{title} を読めていない"));
        }
        let object = next(&mut lines)?;
        if field(object, "bits")? != 32 || field(object, "planes")? != 1 || field(object, "error")? != MARK {
            return Err(format!("測った形でない: {object}"));
        }
        let (width, height) = (field(object, "width")?, field(object, "height")?);
        if value_error(next(&mut lines)?.trim_start_matches("pixels="))? != (height.cast_signed(), MARK) {
            return Err(format!("{title} の読んだ行の数が高さと違う"));
        }
        let mut pixels: Vec<u32> = Vec::new();
        for _ in 0..height {
            let row = next(&mut lines)?;
            if u32::try_from(row.len()).ok() != width.checked_mul(8) || !row.is_ascii() {
                return Err(format!("{title} の行の幅が {width} でない: {}", row.len()));
            }
            for digits in row.as_bytes().chunks(8) {
                let digits = std::str::from_utf8(digits).map_err(|error| error.to_string())?;
                pixels.push(hex(&format!("0x{digits}"))?);
            }
        }
        out.push_str(&format!("/// OBM_{name} の幅と高さ (guest/oembmp.golden から build.rs が作る)。\npub const {name}_SIZE: (u32, u32) = ({width}, {height});\n"));
        out.push_str(&u32_table(&format!("OBM_{name} の画素 (上の行から、0xSSRRGGBB)。"), &format!("{name}_PIXELS"), &pixels));
    }
    Ok(out)
}
