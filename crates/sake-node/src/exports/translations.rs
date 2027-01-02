//! 64 ビットの翻訳を、実行をまたいで使い回す受け渡し。置き場所はホストが決める (Node はファイル)。
//!
//! ホストは実行の前に、翻訳器のビルドの印 (sake_node.wasm の SHA-256) と、前の実行の保存 (無ければ空) を置き、実行の後に
//! 今の保存を受け取る。別のビルドや別の形の翻訳器の保存は読まずに、空から始める。

use sake_isa::Addr64;
use sake_jit::WideJit;
use sake_wasm::wide::dispatch::{Arch, Build, Refused};

use crate::engine::JsEngine;
use super::{GIVEN, KEPT};

/// 次の実行の印 (先頭の 32 バイト) と前の実行の保存を置く領域を `len` バイトにし、その先頭を返す。
///
/// # 契約
/// - 後: 領域を 0 の `len` バイトにし、その先頭を返す (次の sake_run_linux が使って空にする) @test(translations_kept_by_a_run_serve_the_next_run)
#[unsafe(no_mangle)]
pub extern "C" fn sake_translations(len: usize) -> *mut u8 {
    GIVEN.with(|given| super::unix::fresh(given, len))
}

/// 直前の実行の後の保存の先頭。
///
/// # 契約
/// - 後: 保存の先頭 (次の実行まで読める) @test(translations_kept_by_a_run_serve_the_next_run)
#[unsafe(no_mangle)]
pub extern "C" fn sake_kept() -> *const u8 {
    KEPT.with(|kept| kept.borrow().as_ptr())
}

/// 直前の実行の後の保存のバイト数。
///
/// # 契約
/// - 後: 保存のバイト数 @test(translations_kept_by_a_run_serve_the_next_run)
#[unsafe(no_mangle)]
pub extern "C" fn sake_kept_len() -> usize {
    KEPT.with(|kept| kept.borrow().len())
}

/// `translator` で `run` を走らせる。印が置かれていれば、前に保存した翻訳を持たせて走らせ、後で保存を作る。
pub(super) fn keeping<I: Arch, T>(translator: &mut WideJit<I, JsEngine<Addr64>>, run: impl FnOnce(&mut WideJit<I, JsEngine<Addr64>>) -> T) -> T {
    KEPT.with(|kept| kept.borrow_mut().clear());
    let given = GIVEN.with(super::unix::taken);
    let Some((build, saved)) = given.split_first_chunk::<32>() else { return run(translator) };
    let build = Build(*build);
    match translator.0.recall(build, saved) {
        // 読まない保存 (初めての実行の空、作り直したビルドのもの) は、翻訳し直して書き換える。
        Ok(()) | Err(Refused::Malformed | Refused::OtherTranslator) => {}
    }
    let ran = run(translator);
    KEPT.with(|kept| *kept.borrow_mut() = translator.0.keep(build));
    ran
}
