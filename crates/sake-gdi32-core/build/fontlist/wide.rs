//! W の書体の列挙 (EnumFontFamiliesExW) の表を、日本語の Windows (808 の PC) の guest/widefont.ja-golden と guest/meiryow.ja-golden から作る。
//!
//! 出力の列挙の塊 (書き方は guest/widefont.h): `enum.文字集合`、呼び戻しごとの `  font=` の行 (LOGFONTW の名前の前の 7 語、四つの
//! 名前の UTF-16 の単位、NEWTEXTMETRICEXW の 25 語、FontType、lParam)、`  returned=` の行 (答え、最後のエラー、呼び戻しの数)。
//! 名前は出力ごとに一つで、呼び戻しの一度も無い塊だけは無い書体。
//!
//! 同じ文字集合の塊が二つあれば、前は呼び戻しが 0 で止めた列挙で、後の列挙の初めの行だけを受けたことを確かめる。

use super::{field, fits, head, hex, list, listed_families, parse, words};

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
    // 空の名前の列挙は、どの名前の書体も受ける。
    if !asked.is_empty() && !asked.encode_utf16().map(u32::from).eq(face.iter().copied()) {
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
        "WideListed {{ kind: {:#x}, face: &[{}], full: &[{}], style: &[{}], script: &[{}], font: &[{}], metric: &[{}] }}",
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
fn lists(page: u16, asked: &str, output: &str) -> Result<Vec<String>, String> {
    let mut whole: Vec<Walk> = Vec::new();
    let mut stopped: Vec<Walk> = Vec::new();
    let mut entries = Vec::new();
    for walk in walks(output, asked)? {
        match (walk.result, walk.rows.is_empty()) {
            (0, false) => stopped.push(walk),
            (ANSWER, false) => whole.push(walk),
            (1, true) => entries.push(format!("({page}, {}, \"{MISSING}\", &[])", walk.charset)),
            (other, _) => return Err(format!("呼び戻しの答えでない答え: {other}")),
        }
    }
    for stop in &stopped {
        let same = whole.iter().find(|walk| walk.charset == stop.charset).ok_or("止めない列挙の無い文字集合")?;
        if stop.rows.len() != 1 || stop.rows.first() != same.rows.first() {
            return Err("呼び戻しの 0 が初めの行で止まらない".to_owned());
        }
    }
    entries.extend(whole.iter().map(|walk| format!("({page}, {}, \"{asked}\", &[\n        {},\n    ])", walk.charset, walk.rows.join(",\n        "))));
    Ok(entries)
}

/// 一つの列挙の行を二つに分けて書いた出力 `first` と `rest` を、一つの出力にする: `rest` の行は `first` の答えの行の前に入る。
pub fn joined(first: &str, rest: &str) -> String {
    let mut out = String::new();
    let mut answers = String::new();
    for line in first.lines() {
        let target = if line.trim_start().starts_with("returned=") { &mut answers } else { &mut out };
        target.push_str(line);
        target.push('\n');
    }
    for line in rest.lines() {
        if line.trim_start().starts_with("font=") {
            out.push_str(line);
            out.push('\n');
        }
    }
    out.push_str(&answers);
    out
}

/// `WIDE_LISTS` を、(コードページ、列挙した名前、出力) の並びから作る。
pub fn generate(outputs: &[(u16, &str, &str)]) -> Result<String, String> {
    let mut entries = Vec::new();
    for (page, asked, output) in outputs {
        entries.extend(lists(*page, asked, output).map_err(|error| format!("{asked}: {error}"))?);
    }
    Ok(format!(
        "/// 測った W の列挙: コードページ、LOGFONTW の文字集合、名前、受ける書体の順。\npub static WIDE_LISTS: [(u16, u8, &str, &[WideListed]); {}] = [\n    {},\n];\n",
        entries.len(),
        entries.join(",\n    ")
    ))
}

/// 表にする 1252 の家族の列挙: 行の名前、EnumFontsW か、名前 (`None` は NULL)。名前のある EnumFontsW の列挙は、同じ名前の
/// EnumFontFamiliesW と同じ (出力の same の行)。
const FAMILIES: [(&str, bool, Option<&str>); 5] = [
    ("all", false, None),
    ("fonts.all", true, None),
    ("empty", false, Some("")),
    ("arial", false, Some("Arial")),
    ("missing", false, Some("No Such Font")),
];

/// 家族の列挙と同じ数の呼び戻しを受けなければならない列挙: 行の名前、同じはずの列挙。
const FAMILY_SAME_AS: [(&str, &str); 6] =
    [("fonts.empty", "empty"), ("fonts.arial", "arial"), ("fonts.missing", "missing"), ("upper", "arial"), ("screen.all", "all"), ("answer.five", "arial")];

/// 1252 の家族の列挙の一つの書体の行 (ENUMLOGFONTW と、NEWTEXTMETRICW の 19 語か TEXTMETRICW の 15 語)。
#[derive(Clone, PartialEq, Eq)]
struct FamilyRow {
    kind: u32,
    names: [String; 3],
    font: Vec<u32>,
    metric: Vec<u32>,
}

fn family_row(text: &str) -> Result<FamilyRow, String> {
    let (kind, names, rest) = head(text)?;
    let (font, rest) = field(rest, "lf", 7)?;
    let (metric, rest) = field(rest, "tm", if kind & super::TRUETYPE == 0 { 15 } else { 19 })?;
    if !rest.is_empty() {
        return Err(format!("余りがある: {text}"));
    }
    let [face, full, style] = &names;
    fits(&[(face, 32), (full, 64), (style, 32)])?;
    if names.iter().any(|name| !name.is_ascii() || name.contains('\\')) {
        return Err(format!("ASCII でない名前: {text}"));
    }
    Ok(FamilyRow { kind, names, font, metric })
}

/// CI の 1252 の Windows (guest/fontfamw.golden) の EnumFontFamiliesW と EnumFontsW の出力から `WIDE_FAMILY_ROWS` と
/// `WIDE_FAMILY_LISTS` を作る。答え・最後のエラー・呼び戻しの数の事実も確かめる。
pub fn generate_families(output: &[u8]) -> Result<String, String> {
    let parsed = parse(output, "fontfamw", 1252, family_row)?;
    if output.windows(4).filter(|window| window == b"same").count() != 3 {
        return Err("名前のある EnumFontsW が EnumFontFamiliesW と違う書体を渡した".to_owned());
    }
    let (unique, lists) = listed_families(&parsed, &FAMILY_SAME_AS, &FAMILIES.map(|(label, fonts, face)| (label, format!("{fonts}, {face:?}"))))?;
    let mut out = format!("/// 測った W の家族の列挙の書体 (同じ行は一度だけ)。\npub static WIDE_FAMILY_ROWS: [WideFamily; {}] = [\n", unique.len());
    for row in &unique {
        let [face, full, style] = &row.names;
        out.push_str(&format!(
            "    WideFamily {{ kind: {:#x}, names: [{face:?}, {full:?}, {style:?}], font: [{}], metric: &[{}] }},\n",
            row.kind,
            list(&row.font),
            list(&row.metric)
        ));
    }
    out.push_str(&format!("];\n\n/// 測った W の家族の列挙: EnumFontsW か、名前 (`None` は NULL)、受ける書体の `WIDE_FAMILY_ROWS` の番号の順。\npub static WIDE_FAMILY_LISTS: [(bool, Option<&str>, &[u16]); {}] = [\n{lists}];\n", FAMILIES.len()));
    Ok(out)
}
