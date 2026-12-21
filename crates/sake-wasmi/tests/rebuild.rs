//! wasmi の Store の作り直し (読み込んだ module を全て返したときのコードの解放) が使うホストの記憶。
//!
//! 作り直しの間は、前の Store のゲストのメモリと新しい Store のゲストのメモリが並ぶ。それより多く
//! (前の内容を一度別の `Vec` へ写すなど) 持たないことを測る (レビュー c874c9f の
//! Wasmi のコードキャッシュの解放)。
//! 測るのはプロセスの常駐する記憶の最大 (Linux の VmHWM、`/proc/self/clear_refs` で戻す) で、ゲストの
//! メモリは全て書いて常駐させてから作り直す。内容は作り直しの後も同じ。

use sake_wasm::dispatch::Engine;
use sake_guestmem::region::{Region, RegionSource};

/// 試験の失敗 (何が起きたか)。
type Outcome<T> = Result<T, String>;

/// `/proc/self/status` の `field` (KiB) をバイトで。
fn status(field: &str) -> Outcome<u64> {
    let text = std::fs::read_to_string("/proc/self/status").map_err(|error| error.to_string())?;
    let line = text.lines().find(|line| line.starts_with(field)).ok_or_else(|| format!("{field} が無い"))?;
    let kib: u64 = line.trim_start_matches(field).trim().trim_end_matches("kB").trim().parse().map_err(|_| format!("{line} を読めない"))?;
    kib.checked_mul(1024).ok_or_else(|| format!("{line} が大きすぎる"))
}

/// 常駐する記憶の最大 (VmHWM) を今の常駐 (VmRSS) に戻す。
fn reset_peak() -> Outcome<()> {
    std::fs::write("/proc/self/clear_refs", "5").map_err(|error| error.to_string())
}

/// ブロックの形 (`run(i64) -> i32` を書き出す) だけの、0 を返す module (読み込んで返すと、作り直しが起きる)。
const EMPTY: [u8; 40] = [
    0x00, 0x61, 0x73, 0x6D, 0x01, 0x00, 0x00, 0x00, // 印と版
    0x01, 0x06, 0x01, 0x60, 0x01, 0x7E, 0x01, 0x7F, // 型: (i64) -> i32
    0x02, 0x01, 0x00, // import: なし
    0x03, 0x02, 0x01, 0x00, // 関数: 型 0
    0x07, 0x07, 0x01, 0x03, b'r', b'u', b'n', 0x00, 0x00, // 書き出し: run
    0x0A, 0x06, 0x01, 0x04, 0x00, 0x41, 0x00, 0x0B, // 本体: i32.const 0
];
/// ゲストのメモリへ繰り返し書く模様の長さ。
const PATTERN: usize = 4096;

/// ゲストのメモリを `guest` バイトにして作り直したときの、作り直しの前より多く持った最大のバイト数。
fn rebuild_peak(guest: u64) -> Outcome<u64> {
    let mut wasmi = sake_wasmi::Wasmi::new().map_err(|error| format!("{error:?}"))?;
    let mut region = wasmi.region();
    region.reserve(guest).map_err(|error| format!("{error:?}"))?;
    let pattern: Vec<u8> = (0..PATTERN).map(|at| at.wrapping_mul(31).to_le_bytes()[0] ^ at.to_le_bytes()[1]).collect();
    let offsets = || (0..guest).step_by(PATTERN);
    for at in offsets() {
        if !region.write(at, &pattern) {
            return Err(format!("{at:#x} へ書けない"));
        }
    }
    let batch = sake_wasm::batch::Batch::of(&[&EMPTY]).ok_or("ブロックの module の形でない")?;
    let module = wasmi.instantiate(&batch).map_err(|error| format!("{error:?}"))?.pop().ok_or("関数が無い")?;
    if wasmi.held() == 0 {
        return Err("読み込んだ module を持っていない".to_owned());
    }
    reset_peak()?;
    let before = status("VmRSS:")?;
    wasmi.release(module);
    let peak = status("VmHWM:")?.saturating_sub(before);
    if wasmi.held() != 0 {
        return Err("作り直していない".to_owned());
    }
    // 領域は新しい Store を見て、内容は同じ。
    let mut read = vec![0u8; pattern.len()];
    for at in offsets() {
        if !region.read(at, &mut read) || read != pattern {
            return Err(format!("{at:#x} の内容が作り直しで変わった"));
        }
    }
    Ok(peak)
}

/// 前の Store のゲストのメモリ (既に持っている) の他に持つのは、新しい Store のゲストのメモリと、
/// 大きさに依らない分だけ。ゲストのメモリの大きさごとに測り、増えた分が大きさの 1.25 倍を超えない
/// (前の内容を別の `Vec` へ写していたときは 2.0 倍だった)。
#[test]
fn a_rebuild_holds_the_old_and_the_new_guest_memory_and_nothing_more() -> Outcome<()> {
    // 測り方は Linux の /proc だけ — VmHWM を clear_refs で戻す仕組みで、Windows の
    // working set の最大は戻せないので測れない。測れない台では何も確かめずに返る
    // (試験の名前は全ての台で並ぶように、試験ごと外すのではなく中で返す)。
    if !cfg!(target_os = "linux") {
        return Ok(());
    }
    for mib in [4u64, 16, 64] {
        let guest = mib << 20;
        let peak = rebuild_peak(guest)?;
        let percent = peak.saturating_mul(100) / guest;
        println!("ゲストのメモリ {mib} MiB: 作り直しの間に増えた最大 {} KiB (ゲストのメモリの {percent}%)", peak >> 10);
        let limit = guest / 4 * 5;
        if peak > limit {
            return Err(format!("{mib} MiB のゲストのメモリの作り直しで {peak} バイト増えた (上限 {limit})"));
        }
    }
    Ok(())
}
