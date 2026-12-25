//! Windows 実機 (CI の描画装置 Microsoft Basic Render Driver) で測った、作ったばかりの Direct3D 9 の装置の状態 (guest/d3d9state.golden) と、
//! 状態のブロックの種類ごとに戻す番号 (guest/d3d9block.golden) から、sake の表を作る。
//!
//! guest/d3d9state.golden の `render.I=HR,V`・`stage.S.I=HR,V`・`sampler.S.I=HR,V` は、作ったばかりの装置の描画の状態・段 S の
//! 状態・標本 S の取り方の番号 I を読んだ答えと値 ([`states`])。

use sake_tablegen::{Lines, UNTOUCHED, after, commas, hex, numbered, put_tables, table};

/// 読んだ答え `HR,V` の字句: 読めれば `Some(値)`、D3DERR_INVALIDCALL で何も書かれなければ `None`。
fn first_value(text: &str) -> Result<String, String> {
    match commas(text)?.as_slice() {
        [0, value] => Ok(format!("Some({value:#x})")),
        [0x8876_086C, UNTOUCHED] => Ok("None".to_owned()),
        _ => Err(format!("測った書き方でない状態の値: {text}")),
    }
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
