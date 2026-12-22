//! 待っている入出力の取り消し (kernel32 の `CancelIo`)。
//!
//! Windows 実機 (808、guest/netmisc.golden の cancel.*) で測った: ファイルなら待っている要求が無くても TRUE で、最後のエラーを
//! 変えない。パイプの端と NUL も同じ (guest/pipedup.golden の *.cancel)。NULL・INVALID_HANDLE_VALUE・ファイルでないハンドルは FALSE と ERROR_INVALID_HANDLE。
//!
//! sake のファイルの読み書きは済むまで呼んだスレッドを待たせるので、CancelIo を呼んだスレッドが出して待っている要求は無い。

use crate::end::End;
use crate::win::Reply;
use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::cases::Kernel32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::handles::{Handle, Object};
use crate::win::kernel32::Kernel32;

/// 入出力を取り消す関数。
pub static APIS: [Api; 1] = [
    api!(Kernel32, "CancelIo", cancel_io),
];

/// ハンドルの指すもの `object` が、要求を取り消せるファイルか。
///
/// # 契約
/// - 拒む: コンソール・他の DLL のもの (レジストリのキー・デスクトップ・ウィンドウステーション・ソケット) は Windows で測っていない
/// - 後: ファイル・パイプの端・NUL なら真、他のものと無いハンドルは偽 @kani(cancel_targets) @test(sake::guests pipedup::the_default_host_matches_windows) @test(sake::guests netmisc::the_default_host_matches_windows)
#[flux_rs::sig(fn(Option<Object>) -> Result<bool, Kernel32Case>)]
const fn cancellable(object: Option<Object>) -> Result<bool, Kernel32Case> {
    match object {
        Some(Object::File(_) | Object::Pipe(_) | Object::Null) => Ok(true),
        Some(Object::ConsoleOutput(_)) => Err(Kernel32Case::CancelConsole),
        Some(Object::Key(..) | Object::Desktop | Object::Station) => Err(Kernel32Case::RegistryKeyHandle),
        Some(Object::Socket(_)) => Err(Kernel32Case::SocketHandle),
        Some(Object::Event(_) | Object::Thread(_) | Object::Process(_) | Object::Mutex(_) | Object::Semaphore(_) | Object::Timer(_) | Object::ChildProcess(_) | Object::ChildThread(_) | Object::Token(_) | Object::Section(..) | Object::Snapshot(_) | Object::Change(_)) | None => Ok(false),
    }
}

/// `CancelIo(ハンドル)`。
///
/// # 契約
/// - 拒む: [`cancellable`] の拒むものは `Unsupported`
/// - 後: ファイルなら最後のエラーを変えずに TRUE、他は ERROR_INVALID_HANDLE で FALSE @test(sake::guests netmisc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
fn cancel_io(ctx: &mut Ctx<'_, '_, Kernel32>, (handle,): (u32,)) -> Result<Reply, End> {
    if cancellable(ctx.core().handles.get(Handle(handle))).map_err(|case| unsupported("CancelIo", case))? {
        Ok(Reply::Return(TRUE))
    } else {
        ctx.fail(WinError::INVALID_HANDLE, FALSE)
    }
}

#[cfg(kani)]
mod proofs;
