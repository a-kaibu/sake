//! 視覚スタイルの進み具合の棒 ("Progress") の部品 8 (流れる光) の絵を、日本語版 Windows 実機の黒と白の地の画素 (guest/themebar.ja-golden) から、部品 7 (塗りを明るくする絵) の絵を、
//! 幅 100 に描いた黒と白の地の画素 (guest/wizrange.ja-golden) から作る。

use sake_tablegen::debug_table;

/// 光の幅と高さ (画素)。
const SIZE: (usize, usize) = (127, 19);

/// 光の一行の 16 進の桁の数。
const DIGITS: usize = SIZE.0 * 4;

/// 見出しの行 (`head` で始まり `tail` で終わる最初の行) の後の、`SIZE.1` + 1 行。
fn after<'golden>(golden: &'golden str, head: &str, tail: &str) -> Vec<&'golden str> {
    let mut found = false;
    let mut rows = Vec::new();
    for line in golden.lines() {
        if found && rows.len() <= SIZE.1 {
            rows.push(line.trim());
        }
        found = found || line.starts_with(head) && line.ends_with(tail);
    }
    rows
}

/// 地 `ground` に部品 8 を描いた見出しの後の、行ごとの赤と緑の成分 (画素ごとに 16 進 4 桁)。
fn rows<'golden>(golden: &'golden str, ground: &str) -> Result<Vec<&'golden str>, String> {
    let mut rows = after(golden, "draw part=0x00000008 ", &format!(" ground={ground} result=0x00000000 error=0x000004d2"));
    let odd = rows.pop();
    if odd != Some("odd=0x00000000") || rows.len() != SIZE.1 {
        return Err(format!("地 {ground} の光の行の数が違う"));
    }
    for row in &rows {
        if row.len() != DIGITS {
            return Err(format!("地 {ground} の光の行の桁が {}", row.len()));
        }
    }
    Ok(rows)
}

/// `LIGHT_WIDTH` と、上の行から左の列からの、先に不透明度を掛けた 0xAARRGGBB の画素 `LIGHT` を作る。黒い地の画素が色で、白い地の画素との差を 255 から
/// 引いたものが不透明度。赤と緑で不透明度が違うか、白い地が黒い地より暗ければ失敗。
pub fn light(golden: &str) -> Result<String, String> {
    let (black, white) = (rows(golden, "0x00000000")?, rows(golden, "0x00ffffff")?);
    let byte = |row: &str, at: usize| {
        let digits = row.get(at..at.saturating_add(2)).ok_or("短い行")?;
        u8::from_str_radix(digits, 16).map_err(|error| format!("16 進でない {digits}: {error}"))
    };
    let mut pixels: Vec<u32> = Vec::new();
    for (_, (black, white)) in black.iter().zip(&white).enumerate().filter(|(row, _)| *row != REPEATED) {
        for at in (0..DIGITS).step_by(4) {
            let (red, green) = (byte(black, at)?, byte(black, at.saturating_add(2))?);
            let share = |white: u8, black: u8| white.checked_sub(black).ok_or("白い地が黒い地より暗い");
            let (left, same) = (share(byte(white, at)?, red)?, share(byte(white, at.saturating_add(2))?, green)?);
            if left != same {
                return Err(format!("成分で違う不透明度: {left} {same}"));
            }
            pixels.push(u32::from_be_bytes([!left, red, green, red]));
        }
    }
    let mut out = format!("/// 流れる光の絵の幅 (guest/themebar.ja-golden から build.rs が作る)。\nconst LIGHT_WIDTH: usize = {};\n", SIZE.0);
    out.push_str(&debug_table("流れる光の画素 (上の行から、先に不透明度を掛けた 0xAARRGGBB)。", "static LIGHT", "u32", &pixels));
    Ok(out)
}

/// 高さ 19 で描いた絵の、元の高さ 18 の絵の行を二度描いた下の方の行 (guest/progcc6.golden: 測った高さ 10 から 48 の全ての行が、この行を除いた
/// 絵の伸び縮みになる)。
const REPEATED: usize = 9;

/// 部品 7 の絵の、左と右の縁の幅。間は一列。
const SIDES: (usize, usize) = (21, 20);

/// 部品 7 を描いた幅と、その中の右の縁の始まり、縁と間の一列の幅。
const DRAWN: usize = 100;
const RIGHT: usize = DRAWN - SIDES.1;
const PULSE_WIDTH: usize = SIDES.0 + SIDES.1 + 1;

/// 地 `ground` に部品 7 を幅 100 で描いた見出しの後の、行ごとの画素 (続く同じ画素は `色*数`)。
fn runs(golden: &str, ground: &str) -> Result<Vec<Vec<u32>>, String> {
    let mut lines = after(golden, &format!("pulse width=0x00000064 ground={ground} result=0x00000000 error=0x000004d2 "), "");
    lines.truncate(SIZE.1);
    let mut rows = Vec::new();
    for line in lines {
        let mut row = Vec::new();
        for run in line.split_whitespace() {
            let (color, count) = run.strip_prefix("0x").and_then(|run| run.split_once('*')).ok_or_else(|| format!("画素でない {run}"))?;
            let color = u32::from_str_radix(color, 16).map_err(|error| format!("16 進でない {color}: {error}"))?;
            row.extend(std::iter::repeat_n(color, count.parse().map_err(|error| format!("数でない {count}: {error}"))?));
        }
        if row.len() != DRAWN {
            return Err(format!("地 {ground} の行の画素が {}", row.len()));
        }
        rows.push(row);
    }
    if rows.len() == SIZE.1 { Ok(rows) } else { Err(format!("地 {ground} の行が {}", rows.len())) }
}

/// `PULSE_WIDTH` と、上の行から左の列からの、先に不透明度を掛けた 0xAARRGGBB の画素 `PULSE` を作る。縁の間の全ての列が同じか、白い絵の
/// 不透明度が黒と白の地で同じかを確かめ、違えば失敗。
pub fn pulse(golden: &str) -> Result<String, String> {
    let (black, white) = (runs(golden, "0x00000000")?, runs(golden, "0x00ffffff")?);
    let mut pixels: Vec<u32> = Vec::new();
    for (_, (black, white)) in black.iter().zip(&white).enumerate().filter(|(row, _)| *row != REPEATED) {
        for (black, white) in black.iter().zip(white) {
            if *black != (black >> 24).wrapping_mul(0x0101_0101) || *white != (black | 0x00FF_FFFF) {
                return Err("白くない明るくする絵".to_owned());
            }
        }
        let first = black.get(SIDES.0).ok_or("縁の間が無い")?;
        for (at, pixel) in black.iter().enumerate() {
            if at <= SIDES.0 || at >= RIGHT {
                pixels.push(*pixel);
            } else if pixel != first {
                return Err("縁の間の列が違う".to_owned());
            }
        }
    }
    let mut out = format!("/// 塗りを明るくする絵の幅 (guest/wizrange.ja-golden から build.rs が作る)。\nconst PULSE_WIDTH: usize = {PULSE_WIDTH};\n");
    out.push_str(&debug_table("塗りを明るくする絵の画素 (上の行から、先に不透明度を掛けた 0xAARRGGBB)。", "static PULSE", "u32", &pixels));
    Ok(out)
}
