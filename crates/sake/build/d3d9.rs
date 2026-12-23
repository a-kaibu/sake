//! Windows 実機 (CI の描画装置 Microsoft Basic Render Driver) で測った Direct3D 9 のアダプターの答え
//! (guest/d3d9caps.golden) と、振る舞いの旗ごとの装置の能力 (guest/d3d9init.golden) から、sake の表
//! (`OUT_DIR/d3d9_table.rs`) を作る。表の形は crates/sake/src/win/d3d9/adapter.rs の `Answer`・`Caps` と同じ。
//!
//! guest/d3d9caps.golden の行 (語は全て 16 進):
//! - `display=HR W,H,R,F,残り`: 今の表示モード (D3DDISPLAYMODE)。残りは書かれなかった印。
//! - `identifier.A F=HR` と、成功なら三つの文字列 (` text=S after=0x00000000`)、` numbers=HR V,..`: 旗 F の D3DADAPTER_IDENTIFIER9 の
//!   文字列と、DriverVersion の上位の語から後ろ。残りは書かれなかった印。
//! - `modes.F count=N` と、その後の N 個の ` mode=0x0 W,H,R,F` と、範囲の外の番号の一行 (失敗しなければならない)。
//! - `convert=HR F`: HAL の、形式 F から X8R8G8B8 への CheckDeviceFormatConversion。
//! - `caps.T=HR W0,..,W75`: 装置の種類 T の GetDeviceCaps と書かれた D3DCAPS9。
//! - `type.T adapter=F D..`: CheckDeviceType。[`DISPLAY`] の形式ごとに全画面と窓の二桁。
//! - `format.T A F D..`: アダプターの形式 A の CheckDeviceFormat。[`USES`] の使い道ごとに一桁。
//! - `depth.T A F D..`: CheckDepthStencilMatch (描く先 F)。[`DEPTHS`] の形式ごとに一桁。
//! - `samples.T F W D,Q ..`: CheckDeviceMultiSampleType。標本の数 0 から 16 ごとに答えと質の数。
//!
//! 一桁は、成功 0、D3DERR_NOTAVAILABLE 1、他の失敗 2、D3DOK_NOAUTOGEN 3、D3DERR_INVALIDCALL 4、D3DERR_INVALIDDEVICE 5。
//! 2 は番号を書かないので、在ればビルドを失敗させる。
//!
//! guest/d3d9init.golden の、` caps.differ=I V` は装置の D3DCAPS9 の I 番目の語が HAL の表と違って V であること、その前の
//! `behavior.B=` (最初の装置は無い) と後の `creation=` の四語目は振る舞いの旗。
//!
//! guest/d3d9state.golden の `render.I=HR,V`・`stage.S.I=HR,V`・`sampler.S.I=HR,V` は、作ったばかりの装置の描画の状態・段 S の
//! 状態・標本 S の取り方の番号 I を読んだ答えと値 ([`states`])。

use crate::emit::{Lines, debug_table, table};
use crate::indexed::hex;

/// guest/d3d9caps.c の `display` の形式。
const DISPLAY: [u32; 8] = [22, 21, 35, 23, 24, 25, 26, 20];
/// guest/d3d9caps.c の `depths` の形式。
const DEPTHS: [u32; 10] = [80, 73, 77, 75, 79, 71, 70, 82, 83, 15];
/// guest/d3d9caps.c の `uses` の (使い道、資源の種類)。
const USES: [(u32, u32); 18] = [
    (0, 3), (0, 1), (0, 5), (0, 4), (1, 1), (1, 3), (2, 1), (2, 3), (0x200, 3), (0x200, 1), (0x400, 3), (0x80000, 3),
    (0x80001, 1), (0x20000, 3), (0x40000, 3), (0x10000, 3), (0x4000, 3), (0x0010_0000, 3),
];
/// 書かれなかった語の印。
pub const UNTOUCHED: u32 = 0xCCCC_CCCC;
/// D3DCAPS9 の語の数。
const CAPS: usize = 76;
/// 測った標本の数 (0 から 16)。
const COUNTS: usize = 17;

/// `,` で区切った 16 進の語。
pub fn commas(text: &str) -> Result<Vec<u32>, String> {
    text.split(',').map(hex).collect()
}

/// 一桁の答えの字句。
fn answer(digit: char) -> Result<&'static str, String> {
    match digit {
        '0' => Ok("Answer::Ok"),
        '1' => Ok("Answer::NotAvailable"),
        '3' => Ok("Answer::NoAutogen"),
        '4' => Ok("Answer::InvalidCall"),
        '5' => Ok("Answer::InvalidDevice"),
        other => Err(format!("番号の分からない答え: {other}")),
    }
}

/// HRESULT `hr` の答えの字句。
pub fn answer_of(hr: u32) -> Result<&'static str, String> {
    match hr {
        0 => Ok("Answer::Ok"),
        0x8876_086A => Ok("Answer::NotAvailable"),
        0x8876_086B => Ok("Answer::InvalidDevice"),
        0x8876_086C => Ok("Answer::InvalidCall"),
        other => Err(format!("名前の無い HRESULT: {other:#010x}")),
    }
}

/// 桁の並びの答えの字句。`count` 桁でなければ失敗する。
pub fn answers(text: &str, count: usize) -> Result<Vec<&'static str>, String> {
    let found = text.chars().map(answer).collect::<Result<Vec<_>, _>>()?;
    if found.len() == count { Ok(found) } else { Err(format!("答えが {count} 桁でない: {text}")) }
}

/// 名前 `prefix` の後ろの残りの行。
pub fn after<'a>(golden: &'a str, prefix: &'a str) -> impl Iterator<Item = &'a str> {
    golden.lines().filter_map(move |line| line.strip_prefix(prefix))
}

/// 空白で区切った初めの `N` 個の語と、その残り。
pub fn keys<const N: usize>(line: &str) -> Result<([u32; N], &str), String> {
    let mut rest = line;
    let mut found = [0; N];
    for key in &mut found {
        let (first, left) = rest.split_once(' ').ok_or_else(|| format!("語の足りない行: {line}"))?;
        *key = hex(first)?;
        rest = left;
    }
    Ok((found, rest))
}

/// 今の表示モードの四語。
pub fn display(golden: &str) -> Result<Vec<u32>, String> {
    let line = after(golden, "display=0x00000000 ").next().ok_or("display の行が無い")?;
    match commas(line)?.as_slice() {
        [w, h, rate, format, UNTOUCHED] => Ok(vec![*w, *h, *rate, *format]),
        _ => Err(format!("D3DDISPLAYMODE の外を書いた display の行: {line}")),
    }
}

/// 旗 0 と D3DENUM_WHQL_LEVEL の D3DADAPTER_IDENTIFIER8・9 の、`count` 個の文字列と DriverVersion の上位の語から後ろの字句。
pub fn identifiers(golden: &str, count: usize) -> Result<Vec<String>, String> {
    let mut found = Vec::new();
    for flags in [0, 2] {
        let mut lines = golden.lines().skip_while(|line| *line != format!("identifier.0x00000000 {flags:#010x}=0x00000000"));
        lines.next().ok_or_else(|| format!("旗 {flags} の identifier の行が無い"))?;
        let mut texts = Vec::new();
        for _ in 0..count {
            let line = lines.next().unwrap_or("");
            let text = line.strip_prefix(" text=").and_then(|rest| rest.strip_suffix(" after=0x00000000")).ok_or_else(|| format!("text の行でない: {line}"))?;
            texts.push(text);
        }
        let line = lines.next().unwrap_or("");
        let words = commas(line.strip_prefix(" numbers=0x00000000 ").ok_or_else(|| format!("numbers の行でない: {line}"))?)?;
        let (Some(own), Some(past)) = (words.get(..10), words.get(10..)) else { return Err(format!("語の足りない numbers の行: {line}")) };
        if past.is_empty() || past.iter().any(|word| *word != UNTOUCHED) {
            return Err(format!("構造体の外を書いた numbers の行: {line}"));
        }
        found.push(format!("Identifier {{ flags: {flags}, texts: {texts:?}, words: {own:?} }}"));
    }
    Ok(found)
}

/// 形式ごとの表示モードの字句。
fn modes(golden: &str) -> Result<Vec<String>, String> {
    let mut lines = golden.lines().skip_while(|line| !line.starts_with("modes.0x"));
    let mut found = Vec::new();
    for format in DISPLAY {
        let head = lines.next().unwrap_or("");
        let count = head.strip_prefix(&format!("modes.{format:#010x} count=")).ok_or_else(|| format!("形式 {format} の modes の行でない: {head}"))?;
        let mut listed = Vec::new();
        for _ in 0..hex(count)? {
            let line = lines.next().unwrap_or("");
            let words = commas(line.strip_prefix(" mode=0x00000000 ").ok_or_else(|| format!("mode の行でない: {line}"))?)?;
            if words.len() != 4 {
                return Err(format!("四語でない mode の行: {line}"));
            }
            listed.push(format!("{words:?}"));
        }
        let past = lines.next().unwrap_or("");
        if past != " mode=0x8876086c" {
            return Err(format!("範囲の外の番号が D3DERR_INVALIDCALL でない: {past}"));
        }
        found.push(format!("({format}, &[{}])", listed.join(", ")));
    }
    Ok(found)
}

/// 装置の種類ごとの GetDeviceCaps の字句。`count` 語の後ろは書かれなかった印だけ。
pub fn caps(golden: &str, count: usize) -> Result<Vec<String>, String> {
    let mut found = Vec::new();
    for line in after(golden, "caps.0x") {
        let (kind, rest) = line.split_once('=').ok_or_else(|| format!("= の無い caps の行: {line}"))?;
        let kind = hex(&format!("0x{kind}"))?;
        let ([hr], words) = keys(rest)?;
        let words = commas(words)?;
        let (Some(own), Some(past)) = (words.get(..count), words.get(count..)) else { return Err(format!("語の足りない caps の行: {line}")) };
        if own.contains(&UNTOUCHED) || past.iter().any(|word| *word != UNTOUCHED) {
            return Err(format!("{count} 語をちょうど書いていない caps の行: {line}"));
        }
        found.push(format!("Caps {{ kind: {kind}, answer: {}, words: {own:?} }}", answer_of(hr)?));
    }
    Ok(found)
}

/// CheckDeviceType の ((装置の種類、アダプターの形式)、`columns` 個の形式ごとの全画面と窓の答え) の字句。
pub fn types(golden: &str, columns: usize) -> Result<Vec<String>, String> {
    let mut found = Vec::new();
    for line in after(golden, "type.0x") {
        let line = format!("0x{}", line.replace("adapter=", ""));
        let ([kind, adapter], digits) = keys(&line)?;
        let got = answers(digits, columns.saturating_mul(2))?;
        let pairs: Vec<String> = got.chunks(2).map(|both| format!("[{}]", both.join(", "))).collect();
        found.push(format!("(({kind}, {adapter}), [{}])", pairs.join(", ")));
    }
    Ok(found)
}

/// `prefix` の行の、三つの語の組と `count` 桁の答えの字句。
pub fn checks(golden: &str, prefix: &str, count: usize) -> Result<Vec<String>, String> {
    let mut found = Vec::new();
    for line in after(golden, prefix) {
        let line = format!("0x{line}");
        let ([kind, adapter, format], digits) = keys(&line)?;
        found.push(format!("(({kind}, {adapter}, {format}), [{}])", answers(digits, count)?.join(", ")));
    }
    Ok(found)
}

/// CheckDeviceMultiSampleType の ((装置の種類、形式、窓か)、標本の数ごとの答えと質の数) の字句。
fn samples(golden: &str) -> Result<Vec<String>, String> {
    let mut found = Vec::new();
    for line in after(golden, "samples.0x") {
        let line = format!("0x{line}");
        let ([kind, format, windowed], rest) = keys(&line)?;
        let mut counts = Vec::new();
        for one in rest.split(' ') {
            let (digit, quality) = one.split_once(',').ok_or_else(|| format!("質の無い samples の行: {line}"))?;
            counts.push(format!("({}, {})", answers(digit, 1)?.concat(), hex(quality)?));
        }
        if counts.len() != COUNTS {
            return Err(format!("標本の数が {COUNTS} 通りでない samples の行: {line}"));
        }
        found.push(format!("(({kind}, {format}, {}), [{}])", windowed != 0, counts.join(", ")));
    }
    Ok(found)
}

/// CheckDeviceFormatConversion の (HAL の X8R8G8B8 へ写す元の形式、答え) の字句。
fn conversions(golden: &str) -> Result<Vec<String>, String> {
    after(golden, "convert=").map(|line| {
        let (hr, format) = line.split_once(' ').ok_or_else(|| format!("形式の無い convert の行: {line}"))?;
        Ok(format!("({}, {})", hex(format)?, answer_of(hex(hr)?)?))
    }).collect()
}

/// 振る舞いの旗ごとの、HAL の D3DCAPS9 と違う語の字句。
pub fn devices(init: &str) -> Result<Vec<String>, String> {
    let mut found = Vec::new();
    let mut differ = Vec::new();
    for line in init.lines().map(str::trim_start) {
        if let Some(rest) = line.strip_prefix("caps.differ=") {
            let ([index], value) = keys(rest)?;
            differ.push(format!("({index}, {:#x})", hex(value)?));
        } else if let Some(rest) = line.strip_prefix("creation=0x00000000 ") {
            let [_, _, _, behavior] = commas(rest)?.try_into().map_err(|_| format!("四語でない creation の行: {line}"))?;
            found.push(format!("({behavior:#x}, &[{}])", std::mem::take(&mut differ).join(", ")));
        }
    }
    Ok(found)
}

/// 今の表示モードと、検査した対象 `subjects` (表示の形式、深度の形式、使い道と資源の種類) の表を `out` へ書く。
///
/// # 契約
/// - 拒む: 表示モードの行が無いか、書き方が違えば `Err`
/// - 後: `DISPLAY_MODE`・`DISPLAY_FORMATS`・`DEPTH_FORMATS`・`USES` の Rust のソースが `out` の後ろに続く
/// - 変える: out
/// - 失敗: 何も変えない
pub fn put_subjects(out: &mut String, golden: &str, subjects: (&[u32], &[u32], &[(u32, u32)])) -> Result<(), String> {
    out.put(format_args!("{}", debug_table("今の表示モード (D3DDISPLAYMODE の幅・高さ・更新の速さ・形式)。", "pub(super) const DISPLAY_MODE", "u32", &display(golden)?)));
    out.put(format_args!("{}", debug_table("検査した表示の形式。", "const DISPLAY_FORMATS", "u32", subjects.0)));
    out.put(format_args!("{}", debug_table("検査した深度の形式。", "const DEPTH_FORMATS", "u32", subjects.1)));
    out.put(format_args!("{}", debug_table("検査した使い道と資源の種類。", "const USES", "(u32, u32)", subjects.2)));
    Ok(())
}

/// 表 `tables` (説明、前置き、行の型、行) を `out` へ続けて書く。
///
/// # 契約
/// - 拒む: 行の無い表があれば `Err`
/// - 後: 全ての表の Rust のソースが `out` の後ろに続く
/// - 変える: out
/// - 失敗: 変えうる out — 途中の表まで書いて止まる
pub fn put_tables<'a>(out: &mut String, tables: impl IntoIterator<Item = (&'a str, &'a str, String, Vec<String>)>) -> Result<(), String> {
    for (doc, head, ty, items) in tables {
        if items.is_empty() {
            return Err(format!("{doc} の行が無い"));
        }
        out.put(format_args!("{}", table(doc, head, &ty, &items)));
    }
    Ok(())
}

/// guest/d3d9caps.golden (`golden`) と guest/d3d9init.golden (`init`) から表を作る。
///
/// # 契約
/// - 拒む: 書き方の違う行、欠けた行、番号の分からない答えなら `Err`
/// - 後: `DISPLAY_MODE`・`IDENTIFIERS`・`CONVERSIONS`・`DISPLAY_FORMATS`・`DEPTH_FORMATS`・`USES`・`MODES`・`ADAPTER_CAPS`・`TYPES`・`FORMATS`・`DEPTHS`・`SAMPLES`・`DEVICE_CAPS` の Rust のソース
pub fn generate(golden: &str, init: &str) -> Result<String, String> {
    let mut out = String::new();
    put_subjects(&mut out, golden, (&DISPLAY, &DEPTHS, &USES))?;
    let (display, depth, uses) = (DISPLAY.len(), DEPTHS.len(), USES.len());
    let tables: [(&str, &str, String, Vec<String>); 9] = [
        ("CheckDeviceFormatConversion の、HAL の X8R8G8B8 へ写す元の形式と答え。", "static CONVERSIONS", "(u32, Answer)".to_owned(), conversions(golden)?),
        ("旗ごとの D3DADAPTER_IDENTIFIER9。", "pub(super) static IDENTIFIERS", "Identifier<3>".to_owned(), identifiers(golden, 3)?),
        ("形式ごとの表示モード。", "static MODES", "(u32, &[[u32; 4]])".to_owned(), modes(golden)?),
        ("装置の種類ごとの GetDeviceCaps。", "static ADAPTER_CAPS", "Caps".to_owned(), caps(golden, CAPS)?),
        ("CheckDeviceType の、装置の種類とアダプターの形式ごとの、DISPLAY_FORMATS の順の全画面と窓の答え。", "static TYPES", format!("((u32, u32), [[Answer; 2]; {display}])"), types(golden, DISPLAY.len())?),
        ("CheckDeviceFormat の、装置の種類とアダプターの形式と形式ごとの、USES の順の答え。", "static FORMATS", format!("((u32, u32, u32), [Answer; {uses}])"), checks(golden, "format.0x", uses)?),
        ("CheckDepthStencilMatch の、装置の種類とアダプターの形式と描く先の形式ごとの、DEPTH_FORMATS の順の答え。", "static DEPTHS", format!("((u32, u32, u32), [Answer; {depth}])"), checks(golden, "depth.0x", depth)?),
        ("CheckDeviceMultiSampleType の、装置の種類と形式と窓かごとの、標本の数の順の答えと質の数。", "static SAMPLES", format!("((u32, u32, bool), [(Answer, u32); {COUNTS}])"), samples(golden)?),
        ("振る舞いの旗ごとの、HAL の D3DCAPS9 と違う語の番号と値。", "static DEVICE_CAPS", "(u32, &[(usize, u32)])".to_owned(), devices(init)?),
    ];
    put_tables(&mut out, tables)?;
    Ok(out)
}

/// 読んだ答え `HR,V` の字句: 読めれば `Some(値)`、D3DERR_INVALIDCALL で何も書かれなければ `None`。
fn first_value(text: &str) -> Result<String, String> {
    match commas(text)?.as_slice() {
        [0, value] => Ok(format!("Some({value:#x})")),
        [0x8876_086C, UNTOUCHED] => Ok("None".to_owned()),
        _ => Err(format!("測った書き方でない状態の値: {text}")),
    }
}

/// 番号 (16 進) と `mark` で始まる行 `line` の、番号が `next` のときの残り。
///
/// # 契約
/// - 拒む: `mark` が無いか、番号が `next` でなければ `Err`
/// - 後: `mark` の後ろ
pub fn numbered(line: &str, mark: char, next: usize) -> Result<&str, String> {
    let (index, rest) = line.split_once(mark).ok_or_else(|| format!("{mark:?} の無い状態の行: {line}"))?;
    if usize::try_from(hex(index)?).ok() == Some(next) { Ok(rest) } else { Err(format!("番号の順に並ばない状態の行: {line}")) }
}

/// 名前 `prefix` の後ろの `I=HR,V` の並びの字句。番号は 0 から順に並ぶ。
fn first_values(golden: &str, prefix: &str) -> Result<Vec<String>, String> {
    let mut found = Vec::new();
    for line in after(golden, prefix) {
        found.push(first_value(numbered(line, '=', found.len())?)?);
    }
    if found.is_empty() { Err(format!("{prefix} の行が無い")) } else { Ok(found) }
}

/// guest/d3d9block.golden (`golden`) の、種類 1・2・3 のブロックが戻した `name` の番号の範囲。一つの組の番号は `width` 個で、どの組も同じ。
///
/// # 契約
/// - 拒む: 種類ごとの行が三つ無いか、書き方が違うか、組ごとに違えば `Err`
/// - 後: 種類の順の、0 番の組の範囲の並びの字句
fn blocks(golden: &str, name: &str, count: u32, width: u32) -> Result<Vec<String>, String> {
    let mut found = Vec::new();
    // 初めは何も覆わない種類 0、四つ目からは記録したブロックの答え。
    for line in after(golden, &format!("applied.{name}=")).skip(1).take(3) {
        let mut taken = vec![false; usize::try_from(count).map_err(|error| error.to_string())?];
        for range in line.split_whitespace() {
            let (from, to) = range.split_once('-').ok_or_else(|| format!("範囲でない: {range}"))?;
            let ends = [from, to].map(|end| hex(end).and_then(|end| usize::try_from(end).map_err(|error| error.to_string())));
            let [from, to] = ends;
            taken.get_mut(from?..to?).ok_or_else(|| format!("番号の外の範囲: {range}"))?.fill(true);
        }
        let mut groups = taken.chunks(usize::try_from(width).map_err(|error| error.to_string())?);
        let first = groups.next().ok_or("番号の無い状態")?;
        if groups.any(|group| group != first) {
            return Err(format!("組ごとに違う {name} の範囲"));
        }
        let mut ranges = Vec::new();
        let mut start = None;
        for (index, taken) in first.iter().copied().chain([false]).enumerate() {
            match (start, taken) {
                (None, true) => start = Some(index),
                (Some(from), false) => {
                    ranges.push(format!("({from}, {index})"));
                    start = None;
                }
                (None, false) | (Some(_), true) => {}
            }
        }
        found.push(format!("&[{}]", ranges.join(", ")));
    }
    if found.len() == 3 { Ok(found) } else { Err(format!("三つの種類の無い {name} の行")) }
}

/// guest/d3d9block.golden (`golden`) から、状態のブロックの種類ごとに戻す番号の表 (`OUT_DIR/d3d9_blocks.rs`) を作る。
///
/// # 契約
/// - 拒む: 書き方の違う行か、欠けた行があれば `Err`
/// - 後: `RENDER_BLOCKS`・`STAGE_BLOCKS`・`SAMPLER_BLOCKS` の Rust のソース
pub fn state_blocks(golden: &str) -> Result<String, String> {
    let mut out = String::new();
    let ty = "&[(u32, u32)]".to_owned();
    put_tables(&mut out, [
        ("ブロックの種類 (1 から) ごとの、戻す描画の状態の番号の範囲。", "static RENDER_BLOCKS", ty.clone(), blocks(golden, "render", 210, 210)?),
        ("ブロックの種類 (1 から) ごとの、戻す段の状態の番号の範囲。", "static STAGE_BLOCKS", ty.clone(), blocks(golden, "stage", 264, 33)?),
        ("ブロックの種類 (1 から) ごとの、戻す標本の取り方の番号の範囲。", "static SAMPLER_BLOCKS", ty, blocks(golden, "sampler", 224, 14)?),
    ])?;
    Ok(out)
}

/// guest/d3d9state.golden (`golden`) から、作ったばかりの装置の状態の表 (`OUT_DIR/d3d9_state.rs`) を作る。
///
/// # 契約
/// - 拒む: 書き方の違う行、欠けた行、番号の順でない行、標本の番号で違う最初の値なら `Err`
/// - 後: `RENDER_STATES`・`TEXTURE_STAGES`・`SAMPLER_STATE` の Rust のソース
pub fn states(golden: &str) -> Result<String, String> {
    let stages = (0..8u32).map(|stage| Ok(format!("[{}]", first_values(golden, &format!("stage.{stage:#010x}."))?.join(", ")))).collect::<Result<Vec<_>, String>>()?;
    let samplers = (0..16u32).map(|sampler| first_values(golden, &format!("sampler.{sampler:#010x}."))).collect::<Result<Vec<_>, String>>()?;
    let sampler = samplers.first().ok_or("sampler の行が無い")?;
    if samplers.iter().any(|other| other != sampler) {
        return Err("標本の番号で違う最初の値".to_owned());
    }
    let mut out = String::new();
    out.put(format_args!("{}", table("描画の状態の番号ごとの最初の値 (読めない番号は `None`)。", "static RENDER_STATES", "Option<u32>", &first_values(golden, "render.")?)));
    out.put(format_args!("{}", table("段ごとの、段の状態の番号ごとの最初の値。", "static TEXTURE_STAGES", "[Option<u32>; 34]", &stages)));
    out.put(format_args!("{}", table("標本の取り方の番号ごとの最初の値 (どの標本も同じ)。", "static SAMPLER_STATE", "Option<u32>", sampler)));
    Ok(out)
}
