//! JavaScript (node/sake.mjs) が与える関数と、それを安全に呼ぶ包み。
//!
//! 指し先を渡す関数は、渡した範囲だけを JavaScript が読み書きする約束である。包みは範囲を
//! Rust の slice から作るので、範囲の外を指すことは無い。

#[link(wasm_import_module = "sake")]
unsafe extern "C" {
    fn host_open(path: *const u8, len: usize, how: u32, out: *mut u8) -> i32;
    fn host_close(token: u64);
    fn host_read(token: u64, offset: u64, len: u32, out: *mut u8) -> i64;
    fn host_write(token: u64, offset: u64, data: *const u8, len: u32) -> i64;
    fn host_now() -> u64;
    fn host_sleep_until(nanos: u64);
    fn host_console(stream: u32, data: *const u8, len: usize) -> i32;
    fn jit_instantiate(wasm: *const u8, len: usize) -> i32;
    fn jit_call(module: i32, state: *mut u8, budget: u64) -> i32;
    fn jit_release(module: i32);
    fn jit_link(module: i32, slot: u32, start: u32) -> i32;
    fn jit_unlink();
}

/// ファイルを開く。`path` は名前を 0 で区切った道筋。成功なら (番号、在ったか、開いた後の長さ)、
/// 失敗なら失敗の番号 (`StorageError::code`)。
pub fn open(path: &[u8], how: u32) -> Result<(u64, bool, u64), i32> {
    let mut out = [0u8; 17];
    // SAFETY: JavaScript は `path` の `path.len()` バイトを読み、`out` の 17 バイトを書くだけである。
    let status = unsafe { host_open(path.as_ptr(), path.len(), how, out.as_mut_ptr()) };
    if status != 0 {
        return Err(status);
    }
    let [t0, t1, t2, t3, t4, t5, t6, t7, existed, l0, l1, l2, l3, l4, l5, l6, l7] = out;
    Ok((u64::from_le_bytes([t0, t1, t2, t3, t4, t5, t6, t7]), existed != 0, u64::from_le_bytes([l0, l1, l2, l3, l4, l5, l6, l7])))
}

/// ファイルを閉じる。
pub fn close(token: u64) {
    // SAFETY: 指し先を渡さない。
    unsafe { host_close(token) }
}

/// `offset` から `out` へ読む。読んだバイト数、または負の失敗の番号。
pub fn read(token: u64, offset: u64, out: &mut [u8]) -> i64 {
    let len = u32::try_from(out.len()).unwrap_or(u32::MAX);
    // SAFETY: JavaScript は `out` の高々 `len` バイトを書くだけである (`len` は `out.len()` 以下)。
    unsafe { host_read(token, offset, len, out.as_mut_ptr()) }
}

/// `offset` へ `data` を書く。書いたバイト数、または負の失敗の番号。
pub fn write(token: u64, offset: u64, data: &[u8]) -> i64 {
    let len = u32::try_from(data.len()).unwrap_or(u32::MAX);
    // SAFETY: JavaScript は `data` の高々 `len` バイトを読むだけである。
    unsafe { host_write(token, offset, data.as_ptr(), len) }
}

/// 始まってからの実時間 (ナノ秒)。
pub fn now() -> u64 {
    // SAFETY: 指し先を渡さない。
    unsafe { host_now() }
}

/// 実時間で `nanos` まで待つ。
pub fn sleep_until(nanos: u64) {
    // SAFETY: 指し先を渡さない。
    unsafe { host_sleep_until(nanos) }
}

/// 標準出力 (0) か標準エラー出力 (1) へ書く。0 で成功。
pub fn console(stream: u32, data: &[u8]) -> i32 {
    // SAFETY: JavaScript は `data` の `data.len()` バイトを読むだけである。
    unsafe { host_console(stream, data.as_ptr(), data.len()) }
}

/// ブロックの module を読み込む。番号 (0 以上)、または読み込めなければ負。
pub fn instantiate(wasm: &[u8]) -> i32 {
    // SAFETY: JavaScript は `wasm` の `wasm.len()` バイトを読むだけである。
    unsafe { jit_instantiate(wasm.as_ptr(), wasm.len()) }
}

/// ブロックの module を返す。JavaScript は `WebAssembly.Instance` への参照を消し、番号を次の
/// module に使い直す。
pub fn release(module: i32) {
    // SAFETY: 指し先を渡さない。
    unsafe { jit_release(module) }
}

/// 状態の記憶。JavaScript が 4 バイトずつ写せるよう、4 バイトの境に置く。
#[repr(C, align(4))]
pub struct State(pub [u8; sake_wasm::abi::STATE_LEN]);

/// ブロック `module` の `run(budget)` を呼ぶ。`state` は状態の記憶 (呼ぶ前に読まれ、返った後に
/// 書かれる)。返る理由の番号、または JavaScript の失敗なら負。
pub fn call(module: i32, state: &mut State, budget: u64) -> i32 {
    // SAFETY: JavaScript は `state` の STATE_LEN バイトを読み書きするだけである。呼び出しの間の
    // 呼び返しは `state` に触れない。
    unsafe { jit_call(module, state.0.as_mut_ptr(), budget) }
}

/// ブロック `module` の `run` を、つなぎの表の欄 `slot` に置き、欄の印を `start` にする。0 で成功、
/// 番号の module が無い・欄が表の外なら負。
pub fn link(module: i32, slot: u32, start: u32) -> i32 {
    // SAFETY: 指し先を渡さない。
    unsafe { jit_link(module, slot, start) }
}

/// つなぎの表の置いた欄を全て空にする。
pub fn unlink() {
    // SAFETY: 指し先を渡さない。
    unsafe { jit_unlink() }
}
