//! 書体の列挙 (EnumFontFamiliesExA) の表を、Windows 実機の出力から作る: CI の 1252 の Windows の guest/fontenum.golden
//! (`FONT_ROWS`・`FONT_LISTS`) と、932 の日本語の Windows の PC で同じゲストを動かした guest/fontenum.932.txt
//! (`FONT_ROWS_932`・`FONT_LISTS_932`)。名前はそのコードページのバイトのまま。
//!
//! 出力の行 (書き方は guest/fontenum.c。初めに acp=GetACP の行):
//! - LABEL.font type=T data=D face="F" full="N" style="S" script="C" lf=7 語 tm=14 語 [ntm=4 語 sig=6 語]: 列挙 LABEL の
//!   呼び戻しが受けた一つの書体 (T は FontType、D は lParam を受けたら 1、ntm と sig は TrueType のときだけ)。
//! - LABEL=R error=E calls=N: 列挙 LABEL の答え、最後のエラー、呼び戻しの数。
//!
//! 表は実機の出力だけから作り、推測で埋めない。測った列挙 (`MEASURED` の文字集合と名前の組) の行を、同じ行を一度だけ
//! 置いた `FONT_ROWS` と、組ごとの番号の列 `FONT_LISTS` にする。sake が規則にする事実も確かめ、合わなければビルドを
//! 失敗させる: 名前の大文字と小文字を区別しない (upper と arial)、DC の種類に依らない (screen.*)、dwFlags を見ない
//! (flags)、文字集合と名前の他の欄を見ない (fields・pitch)、呼び戻しの 0 で止めて 0、他の答えはそのまま返す (answer.five)、
//! 最後のエラーを変えない、lParam をそのまま渡す。

#[path = "fontlist/wide.rs"]
pub mod wide;

/// 表にする列挙: 行の名前、LOGFONTA の文字集合、名前。
const MEASURED: [(&str, u32, &str); 7] = [
    ("default", 1, ""),
    ("shiftjis", 128, ""),
    ("ansi", 0, ""),
    ("arial", 1, "Arial"),
    ("arial.ansi", 0, "Arial"),
    ("system", 1, "System"),
    ("missing", 1, "No Such Font"),
];

/// 測った列挙と同じ行を受けなければならない列挙 (呼び戻しの数だけを書いた列挙を含む): 行の名前、同じはずの列挙。
const SAME_AS: [(&str, &str); 7] = [
    ("shiftjis.pitch", "shiftjis"),
    ("upper", "arial"),
    ("screen.default", "default"),
    ("screen.arial", "arial"),
    ("flags", "arial"),
    ("fields", "arial.ansi"),
    ("pitch", "arial.ansi"),
];

/// 最後のエラーの印 (変えなければこのまま)。
const MARK: u32 = 1234;
/// ERROR_INVALID_HANDLE。
const INVALID_HANDLE: u32 = 6;
/// TrueType の FontType。
const TRUETYPE: u32 = 4;

/// 一つの書体の行。
#[derive(Clone, PartialEq, Eq)]
struct Row {
    kind: u32,
    strings: [String; 4],
    font: Vec<u32>,
    metric: Vec<u32>,
    truetype: Option<Vec<u32>>,
}

/// 列挙の答えの行: 答え、最後のエラー、呼び戻しの数。
struct Summary {
    result: u32,
    error: u32,
    calls: usize,
}

fn hex(text: &str) -> Result<u32, String> {
    u32::from_str_radix(text.trim_start_matches("0x"), 16).map_err(|error| format!("16 進でない {text}: {error}"))
}

fn words(text: &str, count: usize) -> Result<Vec<u32>, String> {
    let values = text.split(',').map(hex).collect::<Result<Vec<_>, _>>()?;
    if values.len() == count { Ok(values) } else { Err(format!("{count} 語でない: {text}")) }
}

/// `name="..."` の中身と残り。
fn quoted<'a>(text: &'a str, name: &str) -> Result<(String, &'a str), String> {
    let rest = text.strip_prefix(&format!("{name}=\"")).ok_or_else(|| format!("{name} が無い: {text}"))?;
    let (value, rest) = rest.split_once('"').ok_or_else(|| format!("{name} が閉じない: {text}"))?;
    Ok((value.to_owned(), rest.trim_start()))
}

/// `name=` の語の列と残り。
fn field<'a>(text: &'a str, name: &str, count: usize) -> Result<(Vec<u32>, &'a str), String> {
    let rest = text.strip_prefix(&format!("{name}=")).ok_or_else(|| format!("{name} が無い: {text}"))?;
    let (value, rest) = rest.split_once(' ').unwrap_or((rest, ""));
    Ok((words(value, count)?, rest))
}

/// 行の初めの欄 (FontType、lParam、名前、全体の名前、形の名前) と残り。
fn head(text: &str) -> Result<(u32, [String; 3], &str), String> {
    let rest = text.strip_prefix("type=").ok_or_else(|| format!("type が無い: {text}"))?;
    let (kind, rest) = rest.split_once(' ').ok_or_else(|| format!("type の後が無い: {text}"))?;
    let kind = hex(kind)?;
    let rest = rest.strip_prefix("data=0x00000001 ").ok_or_else(|| format!("lParam をそのまま受けていない: {text}"))?;
    let (face, rest) = quoted(rest, "face")?;
    let (full, rest) = quoted(rest, "full")?;
    let (style, rest) = quoted(rest, "style")?;
    Ok((kind, [face, full, style], rest))
}

/// 行の終わりの欄 (LOGFONTA の 7 語、TEXTMETRICA の文字集合の語の前の 13 語、TrueType なら ntm の 4 語と、`sig` なら FONTSIGNATURE の 6 語)。
fn tail(text: &str, kind: u32, rest: &str, sig: bool) -> Result<(Vec<u32>, Vec<u32>, Option<Vec<u32>>), String> {
    let (font, rest) = field(rest, "lf", 7)?;
    let (mut metric, rest) = field(rest, "tm", 14)?;
    // TEXTMETRICA の最後の語 (文字集合のバイト) は LOGFONTA の文字集合と同じなので、表には書かない (fontlist.rs の charset_word)。
    let charset = metric.pop();
    if charset != font.get(5).map(|word| word >> 24) {
        return Err(format!("TEXTMETRICA と LOGFONTA の文字集合が違う: {text}"));
    }
    let truetype = if kind & TRUETYPE != 0 {
        let (mut words, mut rest) = field(rest, "ntm", 4)?;
        if sig {
            let (signature, after) = field(rest, "sig", 6)?;
            words.extend(signature);
            rest = after;
        }
        if !rest.is_empty() {
            return Err(format!("余りがある: {text}"));
        }
        Some(words)
    } else if rest.is_empty() {
        None
    } else {
        return Err(format!("TrueType でないのに ntm がある: {text}"));
    };
    Ok((font, metric, truetype))
}

/// 名前が欄 (終わりの NUL を含む大きさ) に収まるか。
fn fits(names: &[(&String, usize)]) -> Result<(), String> {
    for (value, room) in names {
        if value.chars().count() >= *room {
            return Err(format!("{room} バイトの欄に収まらない名前: {value}"));
        }
    }
    Ok(())
}

fn row(text: &str) -> Result<Row, String> {
    let (kind, [face, full, style], rest) = head(text)?;
    let (script, rest) = quoted(rest, "script")?;
    let (font, metric, truetype) = tail(text, kind, rest, true)?;
    fits(&[(&face, 32), (&full, 64), (&style, 32), (&script, 32)])?;
    Ok(Row { kind, strings: [face, full, style, script], font, metric, truetype })
}

fn summary(text: &str) -> Result<Summary, String> {
    let (result, rest) = text.split_once(" error=").ok_or_else(|| format!("error が無い: {text}"))?;
    let (error, calls) = rest.split_once(" calls=").ok_or_else(|| format!("calls が無い: {text}"))?;
    let calls = usize::try_from(hex(calls)?).map_err(|error| error.to_string())?;
    Ok(Summary { result: hex(result)?, error: hex(error)?, calls })
}

/// 名前のバイト列 (行の文字は 1 バイトずつの値) の Rust のバイト列の書き方。
fn bytes_literal(text: &str) -> String {
    let mut out = String::from("b\"");
    for ch in text.chars() {
        match ch {
            ' '..='~' if ch != '"' && ch != '\\' => out.push(ch),
            _ => out.push_str(&format!("\\x{:02x}", u32::from(ch))),
        }
    }
    out.push('"');
    out
}

fn list(text: &[u32]) -> String {
    text.iter().map(|word| format!("{word:#x}")).collect::<Vec<_>>().join(", ")
}

/// 列挙 `label` の行 (書いた順)。
fn rows_of<R: Clone>(rows: &[(String, R)], label: &str) -> Vec<R> {
    let mut out = Vec::new();
    for (name, row) in rows {
        if name == label {
            out.push(row.clone());
        }
    }
    out
}

/// 列挙 `label` の答えの行。
fn summary_of<'a>(summaries: &'a [(String, Summary)], label: &str) -> Result<&'a Summary, String> {
    for (name, summary) in summaries {
        if name == label {
            return Ok(summary);
        }
    }
    Err(format!("{label} の答えが無い"))
}

/// ゲストの出力 (`guest` は初めと終わりの行の名前) を、書体の行 (`row` で読む) と答えの行に分ける。初めの acp の行が
/// `acp_page` でなければ誤り。名前はコードページのバイトのまま扱う (行の各々のバイトを一つの文字にして読む)。
fn parse<R>(output: &[u8], guest: &str, acp_page: u32, row: fn(&str) -> Result<R, String>) -> Result<Parsed<R>, String> {
    let golden: String = output.iter().map(|&byte| char::from(byte)).collect();
    let mut rows: Vec<(String, R)> = Vec::new();
    let mut summaries: Vec<(String, Summary)> = Vec::new();
    let marker = format!("{guest}: ");
    for line in golden.lines() {
        if line.starts_with(&marker) {
            continue;
        }
        if let Some(acp) = line.strip_prefix("acp=") {
            if hex(acp)? != acp_page {
                return Err(format!("{acp_page} の Windows で測った出力でない (GetACP {acp})"));
            }
            continue;
        }
        if let Some((label, rest)) = line.split_once(".font ") {
            rows.push((label.to_owned(), row(rest)?));
        } else if let Some((label, rest)) = line.split_once('=') {
            summaries.push((label.to_owned(), summary(rest)?));
        } else {
            return Err(format!("読めない行: {line}"));
        }
    }
    for (label, summary) in &summaries {
        if label.rsplit('.').next() == Some("dc") {
            if (summary.result, summary.error, summary.calls) != (0, INVALID_HANDLE, 0) {
                return Err(format!("{label} が、DC でないハンドルの答えでない"));
            }
            continue;
        }
        if summary.error != MARK {
            return Err(format!("{label} が最後のエラーを変えた"));
        }
        let expected = if label.starts_with("stop.") || label.starts_with("fonts.stop.") { 0 } else if label == "answer.five" { 5 } else { 1 };
        if summary.result != expected {
            return Err(format!("{label} の答えが {expected} でない"));
        }
    }
    for (label, stop) in [("stop.first", 1), ("stop.third", 3)] {
        if summary_of(&summaries, label)?.calls != stop {
            return Err(format!("{label} が呼び戻しの 0 で止まらない"));
        }
    }
    Ok((rows, summaries))
}

/// 列挙 `label` の行を `unique` (同じ行は一度だけ) の番号の列にする。行の数が呼び戻しの数と違えば誤り。
fn numbered<R: Clone + PartialEq>(rows: &[(String, R)], summaries: &[(String, Summary)], label: &str, unique: &mut Vec<R>) -> Result<String, String> {
    let listed = rows_of(rows, label);
    if listed.len() != summary_of(summaries, label)?.calls {
        return Err(format!("{label} の行の数が呼び戻しの数と違う"));
    }
    let mut indices = Vec::with_capacity(listed.len());
    for row in listed {
        let index = if let Some(index) = unique.iter().position(|known| *known == row) { index } else {
            unique.push(row);
            unique.len().saturating_sub(1)
        };
        indices.push(index.to_string());
    }
    Ok(indices.join(", "))
}

/// Windows 実機の出力 (`acp` の ANSI のコードページの Windows で測った guest/fontenum.golden か guest/fontenum.932.txt) から
/// `FONT_ROWS{suffix}` と `FONT_LISTS{suffix}` を作る。名前はコードページのバイトのまま扱う (行の各々のバイトを一つの文字にして読む)。
pub fn generate(output: &[u8], acp_page: u32, suffix: &str) -> Result<String, String> {
    let (rows, summaries) = parse(output, "fontenum", acp_page, row)?;
    for (label, same) in SAME_AS {
        let count = summary_of(&summaries, same)?.calls;
        if summary_of(&summaries, label)?.calls != count {
            return Err(format!("{label} の呼び戻しの数が {same} と違う"));
        }
        let listed = rows_of(&rows, label);
        if !listed.is_empty() && listed != rows_of(&rows, same) {
            return Err(format!("{label} の行が {same} と違う"));
        }
    }
    if summary_of(&summaries, "answer.five")?.calls != summary_of(&summaries, "arial.ansi")?.calls {
        return Err("answer.five が 5 の答えで止まった".to_owned());
    }
    let mut unique: Vec<Row> = Vec::new();
    let mut lists = String::new();
    for (label, charset, face) in MEASURED {
        let indices = numbered(&rows, &summaries, label, &mut unique)?;
        lists.push_str(&format!("    ({charset}, \"{face}\", &[{indices}]),\n"));
    }
    let mut out = format!("/// 測った列挙の書体 (同じ行は一度だけ)。\npub(crate) static FONT_ROWS{suffix}: [Listed; {}] = [\n", unique.len());
    for row in &unique {
        let [face, full, style, script] = &row.strings;
        let truetype = row.truetype.as_ref().map_or_else(|| "None".to_owned(), |words| format!("Some(&[{}])", list(words)));
        out.push_str(&format!(
            "    Listed {{ kind: {:#x}, face: {}, full: {}, style: {}, script: {}, font: &[{}], metric: &[{}], truetype: {truetype} }},\n",
            row.kind,
            bytes_literal(face),
            bytes_literal(full),
            bytes_literal(style),
            bytes_literal(script),
            list(&row.font),
            list(&row.metric)
        ));
    }
    out.push_str("];\n\n");
    out.push_str(&format!("/// 測った列挙: LOGFONTA の文字集合、名前、受ける書体の `FONT_ROWS` の番号の順。\npub(crate) static FONT_LISTS{suffix}: [(u8, &str, &[u16]); {}] = [\n{lists}];\n", MEASURED.len()));
    Ok(out)
}

/// 表にする家族の列挙 (EnumFontFamiliesA): 行の名前、名前 (`None` は NULL)。
const FAMILIES: [(&str, Option<&[u8]>); 7] = [
    ("all", None),
    ("empty", Some(b"")),
    ("arial", Some(b"Arial")),
    ("missing", Some(b"No Such Font")),
    ("pgothic", Some(b"\x82\x6C\x82\x72 \x82\x6F\x83\x53\x83\x56\x83\x62\x83\x4E")),
    ("microsoft", Some(b"Microsoft Sans Serif")),
    ("raster", Some(b"MS Sans Serif")),
];

/// 家族の列挙と同じ数の呼び戻しを受けなければならない列挙: 行の名前、同じはずの列挙。
const FAMILY_SAME_AS: [(&str, &str); 4] = [("upper", "arial"), ("screen.all", "all"), ("answer.five", "arial"), ("screen.pgothic", "pgothic")];

/// 家族の列挙の一つの書体の行 (ENUMLOGFONTA と NEWTEXTMETRICA: 文字集合の名前と FONTSIGNATURE が無い)。
#[derive(Clone, PartialEq, Eq)]
struct FamilyRow {
    kind: u32,
    strings: [String; 3],
    font: Vec<u32>,
    metric: Vec<u32>,
    truetype: Option<Vec<u32>>,
}

fn family_row(text: &str) -> Result<FamilyRow, String> {
    let (kind, strings, rest) = head(text)?;
    let (font, metric, truetype) = tail(text, kind, rest, false)?;
    let [face, full, style] = &strings;
    fits(&[(face, 32), (full, 64), (style, 32)])?;
    Ok(FamilyRow { kind, strings, font, metric, truetype })
}

/// [`parse`] の答え: 列挙の名前の付いた行と、列挙ごとの答え。
type Parsed<R> = (Vec<(String, R)>, Vec<(String, Summary)>);

/// 表にする家族の列挙 (行の名前と、表の鍵の書き方) の、同じ行を一度だけにした書体と、鍵と書体の番号の表の行。
/// `same_as` の二つの列挙の呼び戻しの数が同じことも確かめる。
fn listed_families<R: Clone + PartialEq>((rows, summaries): &Parsed<R>, same_as: &[(&str, &str)], families: &[(&str, String)]) -> Result<(Vec<R>, String), String> {
    for (label, same) in same_as {
        if summary_of(summaries, label)?.calls != summary_of(summaries, same)?.calls {
            return Err(format!("{label} の呼び戻しの数が {same} と違う"));
        }
    }
    let mut unique: Vec<R> = Vec::new();
    let mut lists = String::new();
    for (label, key) in families {
        let indices = numbered(rows, summaries, label, &mut unique)?;
        lists.push_str(&format!("    ({key}, &[{indices}]),\n"));
    }
    Ok((unique, lists))
}

/// 家族の名前の、表の鍵の書き方 (932 のバイトの列)。
fn family_key(face: Option<&[u8]>) -> String {
    face.map_or_else(|| "None".to_owned(), |face| format!("Some({})", bytes_literal(&face.iter().map(|&byte| char::from(byte)).collect::<String>())))
}

/// 932 の日本語の Windows (guest/fontfam.ja-golden) の EnumFontFamiliesA の出力から `FAMILY_ROWS_932` と `FAMILY_LISTS_932` を作る。
/// 名前は 932 のバイトのまま扱う。答え・最後のエラー・呼び戻しの数の事実 (大文字と小文字を区別しない、DC の種類に依らない、
/// 呼び戻しの 0 で止めて 0、他の答えはそのまま返す、最後のエラーを変えない) も確かめる。
pub fn generate_families(output: &[u8]) -> Result<String, String> {
    let parsed = parse(output, "fontfam", 932, family_row)?;
    let (unique, lists) = listed_families(&parsed, &FAMILY_SAME_AS, &FAMILIES.map(|(label, face)| (label, family_key(face))))?;
    let mut out = format!("/// 測った家族の列挙の書体 (同じ行は一度だけ)。\npub(crate) static FAMILY_ROWS_932: [Family; {}] = [\n", unique.len());
    for row in &unique {
        let [face, full, style] = &row.strings;
        let truetype = row.truetype.as_ref().map_or_else(|| "None".to_owned(), |words| format!("Some(&[{}])", list(words)));
        out.push_str(&format!(
            "    Family {{ kind: {:#x}, face: {}, full: {}, style: {}, font: &[{}], metric: &[{}], truetype: {truetype} }},\n",
            row.kind,
            bytes_literal(face),
            bytes_literal(full),
            bytes_literal(style),
            list(&row.font),
            list(&row.metric)
        ));
    }
    out.push_str("];\n\n");
    out.push_str(&format!("/// 測った家族の列挙: 名前 (`None` は NULL)、受ける書体の `FAMILY_ROWS_932` の番号の順。\npub(crate) static FAMILY_LISTS_932: [(Option<&[u8]>, &[u16]); {}] = [\n{lists}];\n", FAMILIES.len()));
    Ok(out)
}
