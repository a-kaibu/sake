//! 翻訳したブロックからの呼び返し: 演算とメモリ。

use super::*;

/// 受け口の module (sake_wasm::adapter) を出力の領域へ書き、そのバイト数を返す。
///
/// # 契約
/// - 後: 受け口の module を出力の領域へ書き、そのバイト数を返す @test(the_node_host_matches_windows_with_v8_compiled_blocks)
#[unsafe(no_mangle)]
pub extern "C" fn sake_jit_adapter() -> usize {
    let Ok(scratch) = u32::try_from(SCRATCH.with(RefCell::as_ptr).addr()) else { return 0 };
    set_output_bytes(&adapter::module(scratch));
    sake_output_len()
}

/// つなぎの module (sake_wasm::chain) を出力の領域へ書き、そのバイト数を返す。
///
/// # 契約
/// - 後: つなぎの module を出力の領域へ書き、そのバイト数を返す @test(the_node_host_matches_windows_with_v8_compiled_blocks)
#[unsafe(no_mangle)]
pub extern "C" fn sake_jit_chain() -> usize {
    set_output_bytes(&sake_wasm::chain::module());
    sake_output_len()
}

/// 受け口の `jit_float`: 80 ビットの値の x87 の計算 ([`sake_wasm::float`]) の値。残りは `jit_high` が返す。
///
/// # 契約
/// - 後: 演算の番号 `op`、制御語 `control`、二つの値 (仮数、符号と指数) の計算の値。二語目を jit_high のために覚え、演算の呼び出しの数を一つ増やす @test(the_node_host_matches_windows_with_v8_compiled_blocks)
#[unsafe(no_mangle)]
pub extern "C" fn sake_jit_float(op: i32, control: i32, a: i64, a_exponent: i32, b: i64, b_exponent: i32) -> i64 {
    HELPER_CALLS.with(count);
    let float::Answer { value, meta } = float::answer(float::Asked { op, control }, [(a, a_exponent), (b, b_exponent)]);
    HIGH.with(|slot| slot.set(i64::from(meta)));
    value.cast_signed()
}

/// 受け口の `jit_high`: 直前の演算の結果の二語目。
///
/// # 契約
/// - 後: 直前の演算の答えの二語目 (まだ無ければ -1) @test(the_node_host_matches_windows_with_v8_compiled_blocks)
#[unsafe(no_mangle)]
pub extern "C" fn sake_jit_high() -> i64 {
    HIGH.with(Cell::get)
}

/// 受け口の `jit_load` (1・2・4 バイトの読み出し)。
///
/// # 契約
/// - 後: メモリの呼び出しの数を一つ増やし、load_word の答えを返す @test(the_node_host_matches_windows_with_v8_compiled_blocks)
#[unsafe(no_mangle)]
pub extern "C" fn sake_jit_load(addr: u32, len: u32) -> i64 {
    MEMORY_CALLS.with(count);
    load_word(addr, len)
}

/// 受け口の `jit_store` (1・2・4 バイトの書き込み。`running` は書いたブロックの先頭)。
///
/// # 契約
/// - 後: メモリの呼び出しの数を一つ増やし、store_word の答えを返す @test(the_node_host_matches_windows_with_v8_compiled_blocks)
#[unsafe(no_mangle)]
pub extern "C" fn sake_jit_store(addr: u32, len: u32, value: u32, running: u32) -> i32 {
    MEMORY_CALLS.with(count);
    store_word(addr, len, value, running)
}

/// 受け口の `jit_memory` (1・2・4 でない長さ。受け渡しの領域を使う)。
/// `load` が 0 でなければ読み、でなければ先頭が `running` のブロックの書き込みとして書く。
///
/// # 契約
/// - 後: メモリの呼び出しの数を一つ増やし、memory (`load` が 0 でなければ読む) の答えを返す @test(the_node_host_matches_windows_with_v8_compiled_blocks)
#[unsafe(no_mangle)]
pub extern "C" fn sake_jit_memory(load: u32, addr: u32, len: u32, running: u32) -> i32 {
    MEMORY_CALLS.with(count);
    memory(load != 0, addr, len, running)
}

/// 64 ビットのブロックの受け口の `jit_wide_memory`。
///
/// # 契約
/// - 後: メモリの呼び出しの数を一つ増やし、wide_memory (`load` が 0 でなければ読む) の答えを返す @test(every_mac_program_on_node_ends_as_on_macos)
#[unsafe(no_mangle)]
pub extern "C" fn sake_jit_wide_memory(load: u32, addr: u64, len: u32, running: u64) -> i32 {
    MEMORY_CALLS.with(count);
    wide_memory(load != 0, addr, len, running)
}

/// 64 ビットのブロックの受け口の `jit_wide_compute`。知らない演算の番号なら trap する。
///
/// # 契約
/// - 後: 演算の呼び出しの数を一つ増やし、wide_compute の答えを返す @test(a_wide_product_on_node_is_computed_by_the_host)
#[unsafe(no_mangle)]
pub extern "C" fn sake_jit_wide_compute(code: u32, a: u64, b: u64, c: u64) -> u64 {
    HELPER_CALLS.with(count);
    match wide_compute(code, [a, b, c]) {
        Some(answer) => answer,
        None => core::arch::wasm32::unreachable(),
    }
}
