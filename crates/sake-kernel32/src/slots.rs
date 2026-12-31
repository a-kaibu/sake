//! スレッドごとの記憶域の番号 (kernel32 の `TlsAlloc`・`TlsFree`・`TlsGetValue`・`TlsSetValue`)。
//!
//! Windows と同じく、番号 0 から 63 の値はスレッド環境の TlsSlots (TEB+0xE10) に、64 から 1087 の値は
//! スレッドごとに初めて書くときに取る 1024 個の欄 (TEB+0xF94 の TlsExpansionSlots が指す) に置く。
//! 番号は空いた最も小さいものを渡し、`TlsFree` は全てのスレッドのその番号の値を 0 にする
//! (guest/slots.golden)。

use sake::win::api::{Api, FALSE, TRUE, api};
use sake::win::error::WinError;
use sake::win::Reply;
use sake::end::End;
use sake::win::ctx::Ctx;
use sake::win::kernel32::slot_owner::slot_owner;
use sake::win::kernel32::{Kernel32, needs};
use sake_kernel32_core::thread::tls::calls::{tls_alloc, tls_free};

/// スレッドごとの記憶域の関数。
pub static APIS: [Api; 2] = [
    api!(Kernel32, "TlsAlloc", pure(slot_owner) tls_alloc),
    api!(Kernel32, "TlsFree", pure(slot_owner) tls_free),
];

/// `TlsExpand()`: ゲストの TlsSetValue (sake の kernelbase.dll) が、このスレッドで初めて追加の番号 (64 から 1087) へ
/// 書く前に呼ぶ。欄を取ってスレッド環境の TlsExpansionSlots から指す (値はゲストが書く)。
///
/// # 契約
/// - 拒む: スレッド環境へ書けなければ `End`
/// - 後: 呼んだスレッドの追加の欄を取って TRUE。取れなければ NOT_ENOUGH_MEMORY で FALSE @test(sake::guests slots::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 追加の欄を取った後で止まる
#[flux_rs::sig(fn(&mut Ctx<Kernel32>, ()) -> Result<Reply, End>)]
pub(crate) fn tls_expand(ctx: &mut Ctx<'_, '_, Kernel32>, (): ()) -> Result<Reply, End> {
    match needs::expand_slots(ctx, ctx.thread())? {
        Ok(()) => Ok(Reply::Return(TRUE)),
        Err(_) => ctx.fail(WinError::NOT_ENOUGH_MEMORY, FALSE),
    }
}
