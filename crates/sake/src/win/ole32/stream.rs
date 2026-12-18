//! HGLOBAL の上の流れ (ole32 の `CreateStreamOnHGlobal` と IStream)。
//!
//! Windows 実機 (guest/olepicture.golden) で測った。
//! - CreateStreamOnHGlobal(動かせるブロック, TRUE, &流れ): S_OK で最後のエラーを 0 にする。流れの参照は 1。HGLOBAL の
//!   鍵の数は変えない (GlobalFlags は流れを作った後も絵を読んだ後も 0)。
//! - 流れの Release は参照が 0 になると HGLOBAL を解放し (後の GlobalSize は 0 と ERROR_INVALID_HANDLE)、最後の
//!   エラーを 0 にする。
//! - 流れの中身は oleaut32 の OleLoadPicture が読む ([`hglobal`])。

use crate::win::api::{Api, At, api, unsupported};
use crate::win::error::WinError;
use crate::win::kernel32::global;
use crate::win::ole32::com::{Counted, Interface, S_OK, Slot, com_out};
use crate::win::{Env, Reply, Windows};
use crate::end::End;

/// 流れの関数。
pub static APIS: [Api; 1] = [
    api!("ole32", "CreateStreamOnHGlobal", create_stream_on_hglobal),
];

/// IStream (objidl.h の宣言の順)。
pub static ISTREAM: Interface = Interface {
    module: "ole32",
    name: "IStream",
    slots: &[
        Slot::Missing("IStream::QueryInterface"),
        Slot::Missing("IStream::AddRef"),
        Slot::Api(api!("ole32", "IStream::Release", stream_release)),
        Slot::Missing("IStream::Read"),
        Slot::Missing("IStream::Write"),
        Slot::Missing("IStream::Seek"),
        Slot::Missing("IStream::SetSize"),
        Slot::Missing("IStream::CopyTo"),
        Slot::Missing("IStream::Commit"),
        Slot::Missing("IStream::Revert"),
        Slot::Missing("IStream::LockRegion"),
        Slot::Missing("IStream::UnlockRegion"),
        Slot::Missing("IStream::Stat"),
        Slot::Missing("IStream::Clone"),
    ],
};

/// 作った流れ (COM の区画の番地から、動かせるブロックの手へ)。Release で HGLOBAL を解放する。
pub type Streams = Counted<u32>;

/// 流れ `stream` の動かせるブロックの手。
///
/// # 契約
/// - 前: なし
/// - 拒む: なし
/// - 後: CreateStreamOnHGlobal の流れならその HGLOBAL、他は None @test(sake::olepicture olepicture::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
pub(in crate::win) fn hglobal(win: &Windows, stream: u32) -> Option<u32> {
    win.ole32.streams.counted_value(stream)
}

/// # 契約
/// - 前: なし
/// - 拒む: NULL の HGLOBAL (新しく確保する)、fDeleteOnRelease が FALSE、動かせるブロックでない手 (Windows で測っていない)、
///   NULL か書けない出力先なら `End`。区画が尽きれば `Limit`
/// - 後: 参照 1 の流れを作って出力先へ書き、最後のエラーを 0 にして S_OK @test(sake::olepicture olepicture::the_default_host_matches_windows)
/// - 変える: env, win
/// - 失敗: 変えうる env, win — 流れを作った後で書けずに止まる (流れは残る)
fn create_stream_on_hglobal(win: &mut Windows, env: &mut Env<'_>, at: At, [memory, delete, out]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "CreateStreamOnHGlobal";
    if memory == 0 {
        return Err(unsupported(API, "NULL の HGLOBAL (新しく確保する)"));
    }
    if delete == 0 {
        return Err(unsupported(API, "fDeleteOnRelease が FALSE"));
    }
    global::moveable_contents(win, API, memory)?;
    let stream = win.com_new(env, &ISTREAM)?.map_err(End::Limit)?;
    win.ole32.streams.counted_insert(stream, memory);
    com_out(win, env, API, out, &stream.to_le_bytes())?;
    win.set_last_error(env, at.thread, WinError::SUCCESS)?;
    Ok(Reply::Return(S_OK))
}

/// # 契約
/// - 前: なし
/// - 拒む: 流れでなければ `End`
/// - 後: 参照を一つ減らして残りの数を返す。0 になれば HGLOBAL を解放して最後のエラーを 0 にする @test(sake::olepicture olepicture::the_default_host_matches_windows)
/// - 変える: env, win
/// - 失敗: 変えうる env, win — 外した後で解放か最後のエラーを書く途中で止まる
fn stream_release(win: &mut Windows, env: &mut Env<'_>, at: At, [this]: [u32; 1]) -> Result<Reply, End> {
    const API: &str = "IStream::Release";
    if win.ole32.streams.counted_value(this).is_none() {
        return Err(unsupported(API, "流れでないポインタ"));
    }
    let (refs, removed) = win.ole32.streams.counted_release(this)?;
    if let Some(memory) = removed {
        win.com_free(env, this)?;
        global::free_moveable(win, API, memory)?;
        win.set_last_error(env, at.thread, WinError::SUCCESS)?;
    }
    Ok(Reply::Return(refs))
}

