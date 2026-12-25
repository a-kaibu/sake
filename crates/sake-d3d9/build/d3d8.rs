//! Windows 実機 (CI の描画装置 Microsoft Basic Render Driver) で測った Direct3D 8 のアダプターの答え
//! (guest/d3d8caps.golden) から、sake の表 (`OUT_DIR/d3d8_table.rs`) を作る。表の形は crates/sake/src/win/d3d8/adapter.rs と同じ。
//!
//! 行の書き方は guest/d3d9caps.golden (build/d3d9.rs) と同じで、違うのは次のもの:
//! - `identifier` の文字列は二つ、D3DCAPS8 は 53 語。どちらも後ろに書かれなかった印が続く。
//! - ` mode=0x0 W,H,R,0x16,印` は X8R8G8B8 の表示の形だけで、その後の `modes=N` がその数。
//! - `samples.T F W D..`: CheckDeviceMultiSampleType。標本の数 0 から 17 ごとに一桁。
//!
//! guest/d3d8init.golden の ` caps.differ=I V` と `creation=` の行は build/d3d9.rs の `devices` が読む。

use crate::d3d9::{caps, checks, devices, identifiers, put_subjects, types};
use sake_tablegen::{UNTOUCHED, after, commas, hex, put_tables};

/// guest/d3d8caps.c の `display` の形式。
const DISPLAY: [u32; 7] = [22, 21, 23, 24, 25, 26, 20];
/// guest/d3d8caps.c の `depths` の形式。
const DEPTHS: [u32; 7] = [80, 73, 77, 75, 79, 71, 70];
/// guest/d3d8caps.c の `uses` の (使い道、資源の種類)。
const USES: [(u32, u32); 17] = [
    (0, 3), (0, 1), (0, 5), (0, 4), (0, 2), (0, 6), (0, 7), (1, 1), (1, 3), (1, 5), (2, 1), (2, 3), (0x200, 3), (0x200, 1), (0x4000, 3), (1, 4), (0x400, 3),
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
pub fn generate(golden: &str, init: &str) -> Result<String, String> {
    let mut out = String::new();
    put_subjects(&mut out, golden, (&DISPLAY, &DEPTHS, &USES))?;
    let (shown, depth, uses) = (DISPLAY.len(), DEPTHS.len(), USES.len());
    let tables: [(&str, &str, String, Vec<String>); 8] = [
        ("旗ごとの D3DADAPTER_IDENTIFIER8。", "pub(super) static IDENTIFIERS", "Identifier<2>".to_owned(), identifiers(golden, 2)?),
        ("X8R8G8B8 の表示の形の幅・高さ・更新の速さ。", "static MODES", "[u32; 3]".to_owned(), modes(golden)?),
        ("装置の種類ごとの GetDeviceCaps。", "static ADAPTER_CAPS", "Caps".to_owned(), caps(golden, CAPS)?),
        ("CheckDeviceType の、装置の種類とアダプターの形式ごとの、DISPLAY_FORMATS の順の全画面と窓の答え。", "static TYPES", format!("((u32, u32), [[Answer; 2]; {shown}])"), types(golden, shown)?),
        ("CheckDeviceFormat の、装置の種類とアダプターの形式と形式ごとの、USES の順の答え。", "static FORMATS", format!("((u32, u32, u32), [Answer; {uses}])"), checks(golden, "format.0x", uses)?),
        ("CheckDepthStencilMatch の、装置の種類とアダプターの形式と描く先の形式ごとの、DEPTH_FORMATS の順の答え。", "static DEPTHS", format!("((u32, u32, u32), [Answer; {depth}])"), checks(golden, "depth.0x", depth)?),
        ("CheckDeviceMultiSampleType の、装置の種類と形式と窓か (1) ごとの、標本の数の順の答え。", "static SAMPLES", format!("((u32, u32, u32), [Answer; {COUNTS}])"), checks(golden, "samples.0x", COUNTS)?),
        ("振る舞いの旗ごとの、HAL の D3DCAPS8 と違う語の番号と値。", "static DEVICE_CAPS", "(u32, &[(usize, u32)])".to_owned(), devices(init)?),
    ];
    put_tables(&mut out, tables)?;
    Ok(out)
}
