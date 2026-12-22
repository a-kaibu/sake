//! W の書体の列挙 (EnumFontFamiliesExW) の表を、日本語の Windows (808 の PC) の guest/widefont.ja-golden と guest/meiryow.ja-golden から作る。
//!
//! 出力の列挙の塊 (書き方は guest/widefont.h): `enum.文字集合`、呼び戻しごとの `  font=` の行 (LOGFONTW の名前の前の 7 語、四つの
//! 名前の UTF-16 の単位、NEWTEXTMETRICEXW の 25 語、FontType、lParam)、`  returned=` の行 (答え、最後のエラー、呼び戻しの数)。
//! 名前は出力ごとに一つで、呼び戻しの一度も無い塊だけは無い書体。
//!
//! 同じ文字集合の塊が二つあれば、前は呼び戻しが 0 で止めた列挙で、後の列挙の初めの行だけを受けたことを確かめる。

use super::{hex, list, words};

/// 無い書体の列挙の名前。
const MISSING: &str = "NoSuchFace";
/// 最後のエラーの印と、呼び戻しの 0 でない答え。
const MARK: u32 = 1234;
const ANSWER: u32 = 7;

/// 一つの列挙: 文字集合、受けた行、答え。
struct Walk {
    charset: u32,
    rows: Vec<String>,
    result: u32,
}

/// `name=` の値 (次の空白まで) と残り。
fn value<'a>(text: &'a str, name: &str) -> Result<(&'a str, &'a str), String> {
    let rest = text.strip_prefix(name).and_then(|rest| rest.strip_prefix('=')).ok_or_else(|| format!("{name} が無い: {text}"))?;
    Ok(rest.split_once(' ').unwrap_or((rest, "")))
}

/// 名前の欄 (`0x....` を点で区切った単位)。`room` 単位の欄に NUL と収まらなければ誤り。
fn units<'a>(text: &'a str, name: &str, room: usize) -> Result<(Vec<u32>, &'a str), String> {
    let (units, rest) = value(text, name)?;
    let units = units.split_terminator('.').map(hex).collect::<Result<Vec<_>, _>>()?;
    if units.len() >= room { Err(format!("{name} が {room} 単位の欄に収まらない")) } else { Ok((units, rest)) }
}

/// 呼び戻しの行を表の一行にする。
fn row(text: &str, asked: &str) -> Result<String, String> {
    let (font, rest) = value(text, "font")?;
    let font = words(font.trim_end_matches(','), 7)?;
    let (face, rest) = units(rest, "face", 32)?;
    if !asked.encode_utf16().map(u32::from).eq(face.iter().copied()) {
        return Err(format!("{asked} でない書体: {text}"));
    }
    let (full, rest) = units(rest, "full", 64)?;
    let (style, rest) = units(rest, "style", 32)?;
    let (script, rest) = units(rest, "script", 32)?;
    let (metrics, rest) = value(rest, "metrics")?;
    let metrics = words(metrics.trim_end_matches(','), 25)?;
    let (kind, rest) = value(rest, "type")?;
    if rest != "lparam=0x00000055" {
        return Err(format!("lParam をそのまま受けていない: {text}"));
    }
    Ok(format!(
        "WideListed {{ kind: {:#x}, face: &[{}], full: &[{}], style: &[{}], script: &[{}], font: [{}], metric: [{}] }}",
        hex(kind)?,
        list(&face),
        list(&full),
        list(&style),
        list(&script),
        list(&font),
        list(&metrics)
    ))
}

/// 答えの行: 答えと呼び戻しの数。
fn returned(text: &str) -> Result<(u32, usize), String> {
    let (result, rest) = value(text, "returned")?;
    let (error, rest) = value(rest, "error")?;
    let (calls, _) = value(rest, "calls")?;
    if hex(error)? != MARK {
        return Err(format!("最後のエラーを変えた: {text}"));
    }
    Ok((hex(result)?, usize::try_from(hex(calls)?).map_err(|error| error.to_string())?))
}

/// 出力の列挙の塊の全て。
fn walks(output: &str, asked: &str) -> Result<Vec<Walk>, String> {
    let mut walks = Vec::new();
    let mut lines = output.lines();
    while let Some(line) = lines.next() {
        let Some(charset) = line.strip_prefix("enum.") else { continue };
        let mut rows = Vec::new();
        let (result, calls) = loop {
            let line = lines.next().map(str::trim_start).ok_or("答えの無い列挙")?;
            if line.starts_with("returned=") {
                break returned(line)?;
            }
            rows.push(row(line, asked)?);
        };
        if rows.len() != calls {
            return Err(format!("{charset} の行の数が呼び戻しの数と違う"));
        }
        walks.push(Walk { charset: hex(charset)?, rows, result });
    }
    Ok(walks)
}

/// 書体 `asked` を列挙した出力 `output` の、止めない列挙ごとの表の項目。
fn lists(asked: &str, output: &str) -> Result<Vec<String>, String> {
    let mut whole: Vec<Walk> = Vec::new();
    let mut stopped: Vec<Walk> = Vec::new();
    let mut entries = Vec::new();
    for walk in walks(output, asked)? {
        match (walk.result, walk.rows.is_empty()) {
            (0, false) => stopped.push(walk),
            (ANSWER, false) => whole.push(walk),
            (1, true) => entries.push(format!("({}, \"{MISSING}\", &[])", walk.charset)),
            (other, _) => return Err(format!("呼び戻しの答えでない答え: {other}")),
        }
    }
    for stop in &stopped {
        let same = whole.iter().find(|walk| walk.charset == stop.charset).ok_or("止めない列挙の無い文字集合")?;
        if stop.rows.len() != 1 || stop.rows.first() != same.rows.first() {
            return Err("呼び戻しの 0 が初めの行で止まらない".to_owned());
        }
    }
    entries.extend(whole.iter().map(|walk| format!("({}, \"{asked}\", &[\n        {},\n    ])", walk.charset, walk.rows.join(",\n        "))));
    Ok(entries)
}

/// `WIDE_LISTS_932` を、(列挙した書体、出力) の並びから作る。
pub fn generate(outputs: &[(&str, &str)]) -> Result<String, String> {
    let mut entries = Vec::new();
    for (asked, output) in outputs {
        entries.extend(lists(asked, output).map_err(|error| format!("{asked}: {error}"))?);
    }
    Ok(format!(
        "/// 測った W の列挙: LOGFONTW の文字集合、名前、受ける書体の順。\nstatic WIDE_LISTS_932: [(u8, &str, &[WideListed]); {}] = [\n    {},\n];\n",
        entries.len(),
        entries.join(",\n    ")
    ))
}
