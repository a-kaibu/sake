//! JavaScript (node/sake.mjs) が与える関数と、それを安全に呼ぶ包み。
//!
//! 指し先を渡す関数は、渡した範囲だけを JavaScript が読み書きする約束である。包みは範囲を
//! Rust の slice から作るので、範囲の外を指すことは無い。

use sake::host::FileIdentity;
use sake_num::Clamped;
mod files;
pub use files::{open, change, relocate, hard_link, identify, list, close};
pub(crate) use files::{read, write, resize, lent_read};

#[link(wasm_import_module = "sake")]
unsafe extern "C" {
    fn host_open(path: *const u8, len: usize, how: u32, out: *mut u8) -> i32;
    fn host_change(path: *const u8, len: usize, change: u32) -> i32;
    fn host_hard_link(existing: *const u8, existing_len: usize, name: *const u8, name_len: usize) -> i32;
    fn host_identify(path: *const u8, len: usize, out: *mut u8) -> i32;
    fn host_relocate(from: *const u8, from_len: usize, to: *const u8, to_len: usize, how: u32) -> i64;
    fn host_list(path: *const u8, len: usize, out: *mut u8, cap: usize) -> i64;
    fn host_close(token: u64);
    fn host_read(token: u64, offset: u64, len: u32, out: *mut u8) -> i64;
    fn host_write(token: u64, offset: u64, data: *const u8, len: u32) -> i64;
    fn host_resize(token: u64, len: u64) -> i32;
    fn host_lent_read(key: u64, offset: u64, out: *mut u8, len: u32) -> i32;
    fn host_now() -> u64;
    fn host_sleep_until(nanos: u64);
    fn host_random(out: *mut u8, len: usize) -> i32;
    fn host_wall_utc() -> u64;
    fn host_wall_bias() -> i32;
    fn host_console(stream: u32, data: *const u8, len: usize) -> i32;
    fn jit_instantiate(wasm: *const u8, len: usize, out: *mut i32, count: usize) -> i32;
    fn jit_call(module: i32, state: *mut u8, budget: u64) -> i32;
    fn jit_release(module: i32);
    fn jit_probe(wasm: *const u8, len: usize) -> i32;
    fn jit_link(module: i32, slot: u32, low: u32, high: u32) -> i32;
    fn jit_unlink();
    fn jit_unlink_slot(slot: u32);
    fn jit_narrow();
    fn jit_use(side: i32);
    fn jit_drop(side: i32);
    fn jit_wide(adapter: *const u8, adapter_len: usize, chain: *const u8, chain_len: usize) -> i32;
}

/// 始まってからの実時間 (ナノ秒)。
///
/// # 契約
/// - 後: 始まってからの実時間 (ナノ秒) @test(the_node_host_matches_windows_with_v8_compiled_blocks)
pub fn now() -> u64 {
    // SAFETY: 指し先を渡さない。
    unsafe { host_now() }
}

/// 壁時計 (1601 年 1 月 1 日 0 時 (UTC) からの 100 ナノ秒) と、UTC から地方時を引いた分。
///
/// # 契約
/// - 後: JavaScript の Date が読んだ壁時計と、地方時のずれ (getTimezoneOffset) @test(the_node_host_matches_windows_with_v8_compiled_blocks)
pub fn wall() -> (u64, i32) {
    // SAFETY: 指し先を渡さない。
    unsafe { (host_wall_utc(), host_wall_bias()) }
}

/// `out` を乱数で埋める。0 で成功。
///
/// # 契約
/// - 後: `out` の全てを JavaScript の暗号の乱数で埋めて 0。作れなければ他の値 @test(random_bytes_on_node_differ)
#[flux_rs::spec(fn(&mut [u8]) -> i32)]
pub fn random(out: &mut [u8]) -> i32 {
    // SAFETY: JavaScript は `out` の `out.len()` バイトの中だけに書く。
    unsafe { host_random(out.as_mut_ptr(), out.len()) }
}

/// 実時間で `nanos` まで待つ。
///
/// # 契約
/// - 後: 実時間で `nanos` まで待つ @test(the_node_host_matches_windows_with_v8_compiled_blocks)
pub fn sleep_until(nanos: u64) {
    // SAFETY: 指し先を渡さない。
    unsafe { host_sleep_until(nanos) }
}

/// 標準出力 (0) か標準エラー出力 (1) へ書く。0 で成功。
///
/// # 契約
/// - 後: 標準出力 (0) か標準エラー出力 (1) へ `data` を書き、0 で成功 @test(the_node_host_matches_windows_with_v8_compiled_blocks)
pub fn console(stream: u32, data: &[u8]) -> i32 {
    // SAFETY: JavaScript は `data` の `data.len()` バイトを読むだけである。
    unsafe { host_console(stream, data.as_ptr(), data.len()) }
}

/// まとめたブロックの module を読み込み、関数ごとの番号 (0 以上) を `out` に書く。読み込めなければ負。
///
/// # 契約
/// - 後: まとめた module `wasm` を一度だけ読み込み、その関数の順の番号 (0 以上) を `out` の全てに書いて 0、読み込めなければ負 @test(the_node_host_matches_windows_with_v8_compiled_blocks)
#[flux_rs::spec(fn(&[u8], &mut [i32]) -> i32)]
pub fn instantiate(wasm: &[u8], out: &mut [i32]) -> i32 {
    // SAFETY: JavaScript は `wasm` の `wasm.len()` バイトを読み、`out` の `out.len()` 個の番号を書くだけである。
    unsafe { jit_instantiate(wasm.as_ptr(), wasm.len(), out.as_mut_ptr(), out.len()) }
}

/// import の無い module `wasm` を読み込み、export `fused` の答えを返す。読み込めなければ負。
///
/// # 契約
/// - 後: V8 が読み込めた module の `fused()` の答え、読み込めないか呼べなければ -1 @test(node_multiply_adds_are_probed)
#[flux_rs::spec(fn(&[u8]) -> i32)]
pub fn probe(wasm: &[u8]) -> i32 {
    // SAFETY: JavaScript は `wasm` の `wasm.len()` バイトを読むだけである。
    unsafe { jit_probe(wasm.as_ptr(), wasm.len()) }
}

/// ブロックの module を返す。JavaScript は `WebAssembly.Instance` への参照を消し、番号を次の
/// module に使い直す。
///
/// # 契約
/// - 後: 番号 `module` の module を JavaScript へ返す (番号は次の module に使い直される) @test(repeated_translated_runs_return_every_module_to_javascript)
pub fn release(module: i32) {
    // SAFETY: 指し先を渡さない。
    unsafe { jit_release(module) }
}

/// ブロック `module` の `run(budget)` を呼ぶ。`state` は状態の記憶 (呼ぶ前に読まれ、返った後に
/// 書かれる)。返る理由の番号、または JavaScript の失敗なら負。
///
/// # 契約
/// - 前: `module` は instantiate が返して、まだ返していない番号。`state` の長さは、JavaScript の今の組 (narrow か wide) のつなぎの module が写す長さ @caller
/// - 後: ブロック `module` の run(`budget`) を呼んだ、返る理由の番号 (JavaScript の失敗なら負)。`state` は呼ぶ前に読まれ、返った後に書かれる @test(the_node_host_matches_windows_with_v8_compiled_blocks)
#[flux_rs::spec(fn(i32, &mut [u8], u64) -> i32)]
pub fn call(module: i32, state: &mut [u8], budget: u64) -> i32 {
    // SAFETY: つなぎの module は `state` の長さ (前の契約) だけを読み書きする。呼び出しの間の
    // 呼び返しは `state` に触れない。
    unsafe { jit_call(module, state.as_mut_ptr(), budget) }
}

/// ブロック `module` の `run` を、つなぎの表の欄 `slot` に置き、欄の印を `start` (下の 32 ビット, 上の 32 ビット) にする。0 で成功、
/// 番号の module が無い・欄が表の外なら負。
///
/// # 契約
/// - 後: ブロック `module` の run をつなぎの表の欄 `slot` に置き、印を `start` にして 0。module が無いか欄が表の外なら負 @test(the_node_host_matches_windows_with_v8_compiled_blocks)
pub(crate) fn link(module: i32, slot: u32, start: (u32, u32)) -> i32 {
    // SAFETY: 指し先を渡さない。
    unsafe { jit_link(module, slot, start.0, start.1) }
}

/// つなぎの表の置いた欄を全て空にする。
///
/// # 契約
/// - 後: つなぎの表の置いた欄を全て空にする @test(the_node_host_matches_windows_with_v8_compiled_blocks)
pub fn unlink() {
    // SAFETY: 指し先を渡さない。
    unsafe { jit_unlink() }
}

/// 次からの instantiate・call・link・unlink に、組 `side` を使わせる。
///
/// # 契約
/// - 前: `side` は narrow の 0 か wide が返して drop_side していない番号 @caller
/// - 後: 次からの instantiate・call・link・unlink は組 `side` を使う @test(narrow_and_wide_runs_share_one_host)
pub fn use_side(side: i32) {
    // SAFETY: 指し先を渡さない。
    unsafe { jit_use(side) }
}

/// 64 ビットの組 `side` を捨てる。
///
/// # 契約
/// - 後: JavaScript は組 `side` を持たない @test(narrow_and_wide_runs_share_one_host)
pub fn drop_side(side: i32) {
    // SAFETY: 指し先を渡さない。
    unsafe { jit_drop(side) }
}

/// つなぎの表の欄 `slot` を空にする。
///
/// # 契約
/// - 後: 欄 `slot` を空にする @test(the_node_host_matches_windows_with_v8_compiled_blocks)
pub fn unlink_slot(slot: u32) {
    // SAFETY: 指し先を渡さない。
    unsafe { jit_unlink_slot(slot) }
}

/// 32 ビットのブロックの組 (状態の記憶・つなぎの表・受け口) を使わせる。
///
/// # 契約
/// - 後: 次からの instantiate・call・link・unlink は 32 ビットの組を使う @test(narrow_and_wide_runs_share_one_host)
pub fn narrow() {
    // SAFETY: 指し先を渡さない。
    unsafe { jit_narrow() }
}

/// 64 ビットのブロックの新しい組を作って使わせる。`adapter` は受け口の module、`chain` はつなぎの module。
///
/// # 契約
/// - 後: 次からの instantiate・call・link・unlink は `adapter` と `chain` の組を使い、その番号 (1 以上)。V8 が読み込めなければ負で、組は前のまま @test(narrow_and_wide_runs_share_one_host)
pub fn wide(adapter: &[u8], chain: &[u8]) -> i32 {
    // SAFETY: JavaScript は `adapter` の `adapter.len()` バイトと `chain` の `chain.len()` バイトを読むだけである。
    unsafe { jit_wide(adapter.as_ptr(), adapter.len(), chain.as_ptr(), chain.len()) }
}
