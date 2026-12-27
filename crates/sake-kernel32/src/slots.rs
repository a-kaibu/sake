//! スレッドごとの記憶域の番号 (kernel32 の `TlsAlloc`・`TlsFree`・`TlsGetValue`・`TlsSetValue`)。
//!
//! Windows と同じく、番号 0 から 63 の値はスレッド環境の TlsSlots (TEB+0xE10) に、64 から 1087 の値は
//! スレッドごとに初めて書くときに取る 1024 個の欄 (TEB+0xF94 の TlsExpansionSlots が指す) に置く。
//! 番号は空いた最も小さいものを渡し、`TlsFree` は全てのスレッドのその番号の値を 0 にする
//! (guest/slots.golden)。

use sake::win::args::Index;
use sake::win::api::{Api, FALSE, TRUE, api};
use sake::win::error::WinError;
use sake::win::Reply;
use sake::end::End;
use sake::win::ctx::Ctx;
use sake::win::kernel32::{Kernel32, needs};

/// スレッドごとの記憶域の関数。
pub static APIS: [Api; 2] = [
    api!(Kernel32, "TlsAlloc", portable tls_alloc),
    api!(Kernel32, "TlsFree", portable tls_free),
];

/// `TlsAlloc` の失敗 (TLS_OUT_OF_INDEXES)。
const OUT_OF_INDEXES: u32 = 0xFFFF_FFFF;

/// 使っていない一番小さい番号を使うことにして返す。無ければ NOT_ENOUGH_MEMORY で OUT_OF_INDEXES。
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, ()) -> Result<Reply, End>)]
fn tls_alloc(ctx: &mut Ctx<'_, '_, Kernel32>, (): ()) -> Result<Reply, End> {
    let Some(index) = ctx.dll_mut().slots.take() else {
        return ctx.fail(WinError::NOT_ENOUGH_MEMORY, OUT_OF_INDEXES);
    };
    // 前に同じ番号を使ったスレッドの値は TlsFree が消した。
    Ok(Reply::Return(index))
}

/// 使っていない番号なら INVALID_PARAMETER で FALSE。使っていれば放し、全てのスレッドのその番号の値を 0 にして TRUE (追加の欄の無いスレッドには欄を取らない)。
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Index,)) -> Result<Reply, End>)]
fn tls_free(ctx: &mut Ctx<'_, '_, Kernel32>, (index,): (Index,)) -> Result<Reply, End> {
    if !ctx.dll_mut().slots.free(index.0) {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    let threads = needs::threads(ctx);
    for thread in threads {
        needs::clear_slot(ctx, thread, index.0)?;
    }
    Ok(Reply::Return(TRUE))
}

/// `TlsExpand()`: ゲストの TlsSetValue (sake の kernelbase.dll) が、このスレッドで初めて追加の番号 (64 から 1087) へ
/// 書く前に呼ぶ。欄を取ってスレッド環境の TlsExpansionSlots から指す (値はゲストが書く)。
///
/// # 契約
/// - 拒む: スレッド環境へ書けなければ `End`
/// - 後: 呼んだスレッドの追加の欄を取って TRUE。取れなければ NOT_ENOUGH_MEMORY で FALSE @test(sake::guests slots::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 追加の欄を取った後で止まる
#[flux_rs::sig(fn(&mut Ctx<Kernel32>, ()) -> Result<Reply, End>)]
pub(crate) fn tls_expand(ctx: &mut Ctx<'_, '_, Kernel32>, (): ()) -> Result<Reply, End> {
    match needs::expand_slots(ctx, ctx.thread())? {
        Ok(()) => Ok(Reply::Return(TRUE)),
        Err(_) => ctx.fail(WinError::NOT_ENOUGH_MEMORY, FALSE),
    }
}
