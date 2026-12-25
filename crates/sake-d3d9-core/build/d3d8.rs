//! Windows 実機 (CI の描画装置 Microsoft Basic Render Driver) で測った Direct3D 8 の装置の状態 (guest/d3d8state.golden) から、sake の表を作る。
//!
//! guest/d3d8state.golden の行 (状態の初めの値の表 `OUT_DIR/d3d8_state.rs`):
//! - `behavior=0x00000080` の後の `render I V..`: 番号 I から八つの描画の状態の初めの値。`x` は読めない番号。
//! - `stage S V..`: 段 S (0・1・7) の三十の状態の初めの値。段の番号そのものの 11 番 (D3DTSS_TEXCOORDINDEX) の他は、1 と 7 は同じ。
//! - 二つ目からの `block.apply` の後の `block.kept I..` と `block.stage.kept I..`: 塊の種類 1 から 3 が戻さない番号。

use sake_tablegen::{Lines, after, hex, numbered, table};

/// 段の数。
const STAGES: usize = 8;
/// 段の状態の数。
const STAGE_STATES: usize = 30;
/// 段の番号そのものが初めの値の状態 (D3DTSS_TEXCOORDINDEX)。
const OWN_INDEX: usize = 11;

/// `x` か 16 進の語。
fn readable(text: &str) -> Result<Option<u32>, String> {
    if text == "x" { Ok(None) } else { hex(text).map(Some) }
}

/// 段 `stage` の、測った状態の初めの値。
fn stage_row(golden: &str, stage: usize) -> Result<Vec<u32>, String> {
    let line = after(golden, "stage ").find_map(|line| line.strip_prefix(&format!("{stage:#010x} "))).ok_or_else(|| format!("stage {stage} の行が無い"))?;
    let row = line.split(' ').map(hex).collect::<Result<Vec<_>, _>>()?;
    if row.len() == STAGE_STATES && row.get(OWN_INDEX) == u32::try_from(stage).ok().as_ref() { Ok(row) } else { Err(format!("段の番号の無い stage の行: {line}")) }
}

/// guest/d3d8state.golden (`golden`) から状態の表を作る。
pub fn generate_state(golden: &str) -> Result<String, String> {
    let (_, plain) = golden.split_once("behavior=0x00000080").ok_or("旗 0x80 の装置の行が無い")?;
    let mut render = Vec::new();
    for line in after(plain, "render ").map(str::trim_end) {
        for value in numbered(line, ' ', render.len())?.split(' ') {
            render.push(readable(value)?.map_or("None".to_owned(), |value| format!("Some([{value:#x}])")));
        }
    }
    let (first, second, last) = (stage_row(golden, 0)?, stage_row(golden, 1)?, stage_row(golden, STAGES - 1)?);
    if second.iter().zip(&last).enumerate().any(|(index, (one, other))| index != OWN_INDEX && one != other) {
        return Err("段 1 と 7 の初めの値が違う".to_owned());
    }
    let stages: Vec<String> = (0..STAGES).map(|stage| {
        let row = if stage == 0 { &first } else { &second };
        let cells: Vec<String> = row.iter().enumerate().map(|(index, value)| if index == OWN_INDEX { format!("[{stage}]") } else { format!("[{value:#x}]") }).collect();
        format!("[{}]", cells.join(", "))
    }).collect();
    let kept = |prefix: &str| -> Result<Vec<String>, String> {
        after(golden, prefix).map(|line| Ok(format!("&{:?}", line.split_whitespace().map(hex).collect::<Result<Vec<_>, _>>()?))).collect()
    };
    let (renders, stage_lists) = (kept("block.kept")?, kept("block.stage.kept")?);
    if (render.len(), renders.len(), stage_lists.len()) != (256, 3, 3) {
        return Err(format!("render {} 個、block.kept {} 行、block.stage.kept {} 行", render.len(), renders.len(), stage_lists.len()));
    }
    let mut out = String::new();
    out.put(format_args!("{}", table("描画の状態の番号ごとの初めの値。読めない番号は `None`。", "static RENDER", "Option<[u32; 1]>", &render)));
    out.put(format_args!("{}", table("段ごとの、テクスチャの段の状態の初めの値。", "static STAGES", &format!("[[u32; 1]; {STAGE_STATES}]"), &stages)));
    out.put(format_args!("{}", table("塊の種類 1 から 3 が戻さない描画の状態。", "static RENDER_KEPT", "&[u32]", &renders)));
    out.put(format_args!("{}", table("塊の種類 1 から 3 が戻さない段の状態。", "static STAGE_KEPT", "&[u32]", &stage_lists)));
    Ok(out)
}
