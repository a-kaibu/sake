//! Windows 実機 (CI の描画装置 Microsoft Basic Render Driver) で測った Direct3D 8 のアダプターの答え
//! (guest/d3d8caps.golden) から、sake の表 (`OUT_DIR/d3d8_table.rs`) を作る。表の形は crates/sake/src/win/d3d8/adapter.rs と同じ。
//!
//! 行の書き方は guest/d3d9caps.golden (build/d3d9.rs) と同じで、違うのは次のもの:
//! - `identifier` の文字列は二つ、D3DCAPS8 は 53 語。どちらも後ろに書かれなかった印が続く。
//! - ` mode=0x0 W,H,R,0x16,印` は X8R8G8B8 の表示の形だけで、その後の `modes=N` がその数。
//! - `samples.T F W D..`: CheckDeviceMultiSampleType。標本の数 0 から 17 ごとに一桁。
//!
//! guest/d3d8init.golden の ` caps.differ=I V` と `creation=` の行は build/d3d9.rs の `devices` が読む。
//!
//! guest/d3d8state.golden の行 (状態の初めの値の表 `OUT_DIR/d3d8_state.rs`):
//! - `behavior=0x00000080` の後の `render I V..`: 番号 I から八つの描画の状態の初めの値。`x` は読めない番号。
//! - `stage S V..`: 段 S (0・1・7) の三十の状態の初めの値。段の番号そのものの 11 番 (D3DTSS_TEXCOORDINDEX) の他は、1 と 7 は同じ。
//! - 二つ目からの `block.apply` の後の `block.kept I..` と `block.stage.kept I..`: 塊の種類 1 から 3 が戻さない番号。

use crate::d3d9::{UNTOUCHED, after, caps, checks, commas, devices, display, identifiers, types};
use crate::emit::{Lines, debug_table, table};
use crate::indexed::hex;

/// guest/d3d8caps.c の `display` の形式。
const DISPLAY: [u32; 7] = [22, 21, 23, 24, 25, 26, 20];
/// guest/d3d8caps.c の `depths` の形式。
const DEPTHS: [u32; 7] = [80, 73, 77, 75, 79, 71, 70];
/// guest/d3d8caps.c の `uses` の (使い道、資源の種類)。
const USES: [(u32, u32); 15] = [
    (0, 3), (0, 1), (0, 5), (0, 4), (0, 2), (0, 6), (0, 7), (1, 1), (1, 3), (1, 5), (2, 1), (2, 3), (0x200, 3), (0x200, 1), (0x4000, 3),
];
/// D3DCAPS8 の語の数。
const CAPS: usize = 53;
/// 測った標本の数 (0 から 17)。
const COUNTS: usize = 18;

/// X8R8G8B8 の表示の形の、幅・高さ・更新の速さの字句。
fn modes(golden: &str) -> Result<Vec<String>, String> {
    let mut found = Vec::new();
    for line in after(golden, " mode=0x00000000 ") {
        match commas(line)?.as_slice() {
            [w, h, rate, 22, UNTOUCHED] => found.push(format!("[{w}, {h}, {rate}]")),
            _ => return Err(format!("X8R8G8B8 の D3DDISPLAYMODE でない mode の行: {line}")),
        }
    }
    let count = after(golden, "modes=").next().ok_or("modes の行が無い")?;
    if usize::try_from(hex(count)?).ok() == Some(found.len()) { Ok(found) } else { Err(format!("mode の行が modes の数 {count} と違う")) }
}

/// guest/d3d8caps.golden (`golden`) と guest/d3d8init.golden (`init`) から表を作る。
///
/// # 契約
/// - 拒む: 書き方の違う行、欠けた行、番号の分からない答えなら `Err`
/// - 後: `DISPLAY_MODE`・`IDENTIFIERS`・`DISPLAY_FORMATS`・`DEPTH_FORMATS`・`USES`・`MODES`・`ADAPTER_CAPS`・`TYPES`・`FORMATS`・`DEPTHS`・`SAMPLES`・`DEVICE_CAPS` の Rust のソース
pub fn generate(golden: &str, init: &str) -> Result<String, String> {
    let mut out = String::new();
    out.put(format_args!("{}", debug_table("今の表示モード (D3DDISPLAYMODE の幅・高さ・更新の速さ・形式)。", "pub(super) const DISPLAY_MODE", "u32", &display(golden)?)));
    out.put(format_args!("{}", debug_table("検査した表示の形式。", "const DISPLAY_FORMATS", "u32", &DISPLAY)));
    out.put(format_args!("{}", debug_table("検査した深度の形式。", "const DEPTH_FORMATS", "u32", &DEPTHS)));
    out.put(format_args!("{}", debug_table("検査した使い道と資源の種類。", "const USES", "(u32, u32)", &USES)));
    let (shown, depth, uses) = (DISPLAY.len(), DEPTHS.len(), USES.len());
    let tables: [(&str, &str, String, Vec<String>); 8] = [
        ("旗ごとの D3DADAPTER_IDENTIFIER8。", "static IDENTIFIERS", "Identifier<2>".to_owned(), identifiers(golden, 2)?),
        ("X8R8G8B8 の表示の形の幅・高さ・更新の速さ。", "static MODES", "[u32; 3]".to_owned(), modes(golden)?),
        ("装置の種類ごとの GetDeviceCaps。", "static ADAPTER_CAPS", "Caps".to_owned(), caps(golden, CAPS)?),
        ("CheckDeviceType の、装置の種類とアダプターの形式ごとの、DISPLAY_FORMATS の順の全画面と窓の答え。", "static TYPES", format!("((u32, u32), [[Answer; 2]; {shown}])"), types(golden, shown)?),
        ("CheckDeviceFormat の、装置の種類とアダプターの形式と形式ごとの、USES の順の答え。", "static FORMATS", format!("((u32, u32, u32), [Answer; {uses}])"), checks(golden, "format.0x", uses)?),
        ("CheckDepthStencilMatch の、装置の種類とアダプターの形式と描く先の形式ごとの、DEPTH_FORMATS の順の答え。", "static DEPTHS", format!("((u32, u32, u32), [Answer; {depth}])"), checks(golden, "depth.0x", depth)?),
        ("CheckDeviceMultiSampleType の、装置の種類と形式と窓か (1) ごとの、標本の数の順の答え。", "static SAMPLES", format!("((u32, u32, u32), [Answer; {COUNTS}])"), checks(golden, "samples.0x", COUNTS)?),
        ("振る舞いの旗ごとの、HAL の D3DCAPS8 と違う語の番号と値。", "static DEVICE_CAPS", "(u32, &[(usize, u32)])".to_owned(), devices(init)?),
    ];
    for (doc, head, ty, items) in tables {
        if items.is_empty() {
            return Err(format!("{doc} の行が無い"));
        }
        out.put(format_args!("{}", table(doc, head, &ty, &items)));
    }
    Ok(out)
}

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
///
/// # 契約
/// - 拒む: 書き方の違う行、欠けた行、段 1 と 7 の違う値なら `Err`
/// - 後: `RENDER`・`STAGES`・`RENDER_KEPT`・`STAGE_KEPT` の Rust のソース
pub fn generate_state(golden: &str) -> Result<String, String> {
    let (_, plain) = golden.split_once("behavior=0x00000080").ok_or("旗 0x80 の装置の行が無い")?;
    let mut render = Vec::new();
    for line in after(plain, "render ").map(str::trim_end) {
        let (first, values) = line.split_once(' ').ok_or_else(|| format!("語の足りない render の行: {line}"))?;
        if usize::try_from(hex(first)?).ok() != Some(render.len()) {
            return Err(format!("番号の続かない render の行: {line}"));
        }
        for value in values.split(' ') {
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
