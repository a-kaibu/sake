//! 翻訳を、実行をまたいで使い回す受け渡し。置き場所はホストが決める (Node はファイル)。
//!
//! ホストは実行の前に、翻訳器のビルドの印 (sake_node.wasm の SHA-256) と、前の実行の保存 (無ければ空) を置き、実行の後に
//! 今の保存を受け取る。別のビルドや別の形の翻訳器の保存は読まずに、空から始める。

use sake_isa::Addr64;
use sake_jit::{Dual, Jit, WideJit};
use sake_wasm::dispatch::{Build, Refused};
use sake_wasm::wide::dispatch::Arch;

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

/// 保存できる翻訳器。
pub(super) trait Translations {
    /// `part` がこの翻訳器の保存なら持つ。読まない保存 (初めての実行の空、作り直したビルドのもの、別の翻訳器のもの) は、
    /// 翻訳し直して書き換える。
    fn recall_part(&mut self, build: Build, part: &[u8]);
    /// 持っている翻訳の保存を `parts` に足す。
    fn keep_parts(&mut self, build: Build, parts: &mut Vec<Vec<u8>>);
}

/// 統括を包んだ実行器 (`.0`) の実装。
macro_rules! wrapped {
    ($($translator:tt)*) => {
        $($translator)* {
            fn recall_part(&mut self, build: Build, part: &[u8]) {
                match self.0.recall(build, part) {
                    Ok(()) | Err(Refused::Malformed | Refused::OtherTranslator) => {}
                }
            }

            fn keep_parts(&mut self, build: Build, parts: &mut Vec<Vec<u8>>) {
                parts.push(self.0.keep(build));
            }
        }
    };
}

wrapped!(impl Translations for Jit<JsEngine<u32>>);
wrapped!(impl<I: Arch> Translations for WideJit<I, JsEngine<Addr64>>);

/// Windows の実行の、32 ビットと x64 の翻訳器。
impl Translations for Dual<JsEngine<u32>, JsEngine<Addr64>> {
    fn recall_part(&mut self, build: Build, part: &[u8]) {
        self.narrow.recall_part(build, part);
        self.x64.recall_part(build, part);
    }

    fn keep_parts(&mut self, build: Build, parts: &mut Vec<Vec<u8>>) {
        self.narrow.keep_parts(build, parts);
        self.x64.keep_parts(build, parts);
    }
}

/// `translator` で `run` を走らせる。印が置かれていれば、前に保存した翻訳を持たせて走らせ、後で保存を作る。
pub(super) fn keeping<J: Translations, T>(translator: &mut J, run: impl FnOnce(&mut J) -> T) -> T {
    KEPT.with(|kept| kept.borrow_mut().clear());
    let given = GIVEN.with(super::unix::taken);
    let Some((build, saved)) = given.split_first_chunk::<32>() else { return run(translator) };
    let build = Build(*build);
    // 形の違う保存は無いものとする (初めての実行は空)。
    if let Ok(parts) = sake_save::read::<Vec<Vec<u8>>>(saved) {
        for part in parts {
            translator.recall_part(build, &part);
        }
    }
    let ran = run(translator);
    let mut parts = Vec::new();
    translator.keep_parts(build, &mut parts);
    KEPT.with(|kept| *kept.borrow_mut() = sake_save::write(&parts));
    ran
}
