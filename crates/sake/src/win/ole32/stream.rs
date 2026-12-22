//! HGLOBAL の上の流れ (ole32 の `CreateStreamOnHGlobal` と IStream)。
//!
//! Windows 実機 (guest/olepicture.golden) で測った。
//! - CreateStreamOnHGlobal(ブロック, TRUE, &流れ): S_OK で最後のエラーを 0 にする。流れの参照は 1。HGLOBAL の
//!   鍵の数は変えない (GlobalFlags は流れを作った後も絵を読んだ後も 0)。
//! - 流れの Release は参照が 0 になると HGLOBAL を解放し (後の GlobalSize は 0 と ERROR_INVALID_HANDLE)、最後の
//!   エラーを 0 にする。
//! - 流れの中身は oleaut32 の OleLoadPicture が読む ([`hglobal`])。

#[cfg(kani)]
mod proofs;

use crate::win::cases::Ole32Case;
use crate::win::api::{Api, api, unsupported};
use crate::win::error::WinError;
use crate::win::ole32::com::{Counted, Interface, S_OK, Slot, com_out};
use crate::win::Reply;
use crate::win::ctx::Ctx;
use crate::win::ole32::Ole32;
use crate::end::End;

/// 流れの関数。
pub static APIS: [Api; 1] = [
    api!(Ole32, "CreateStreamOnHGlobal", create_stream_on_hglobal),
];

/// IStream (objidl.h の宣言の順)。
pub static ISTREAM: Interface = Interface {
    module: crate::win::api::Dll::Ole32,
    name: "IStream",
    slots: &[
        Slot::Missing("IStream::QueryInterface"),
        Slot::Missing("IStream::AddRef"),
        Slot::Api(api!(Ole32, "IStream::Release", stream_release)),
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

/// 作った流れ (COM の区画の番地から、ブロックの手へ)。Release で HGLOBAL を解放する。
pub type Streams = Counted<u32>;

/// 流れ `stream` のブロックの手。
///
/// # 契約
/// - 拒む: なし
/// - 後: CreateStreamOnHGlobal の流れならその HGLOBAL、他は None @test(sake::guests olepicture::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&Ole32, u32) -> Option<u32>)]
pub(in crate::win) fn hglobal(ole32: &Ole32, stream: u32) -> Option<u32> {
    ole32.streams.counted_value(stream)
}

/// CreateStreamOnHGlobal の引数のうち、測っていない形。
///
/// # 契約
/// - 拒む: NULL の HGLOBAL は `NullHglobal`、fDeleteOnRelease が FALSE なら `KeepOnRelease`
/// - 後: 他は `None` @kani(ole32_stream_request)
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (比べるだけ)
#[flux_rs::spec(fn(u32, u32) -> Option<Ole32Case>)]
const fn refused(memory: u32, delete: u32) -> Option<Ole32Case> {
    match (memory, delete) {
        (0, _) => Some(Ole32Case::NullHglobal),
        (_, 0) => Some(Ole32Case::KeepOnRelease),
        (_, _) => None,
    }
}

/// # 契約
/// - 拒む: NULL の HGLOBAL (新しく確保する)、fDeleteOnRelease が FALSE、GlobalAlloc のブロックでない手 (Windows で測っていない)、
///   NULL か書けない出力先なら `End`。区画が尽きれば `Limit`
/// - 後: 参照 1 の流れを作って出力先へ書き、最後のエラーを 0 にして S_OK @test(sake::guests olepicture::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 流れを作った後で書けずに止まる (流れは残る)
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, (u32, u32, u32)) -> Result<Reply, End>)]
fn create_stream_on_hglobal(ctx: &mut Ctx<'_, '_, Ole32>, (memory, delete, out): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "CreateStreamOnHGlobal";
    if let Some(case) = refused(memory, delete) {
        return Err(unsupported(API, case));
    }
    super::needs::block_contents(ctx, API, memory)?;
    let stream = ctx.com_object(&ISTREAM)?;
    ctx.dll_mut().streams.counted_insert(stream, memory);
    com_out(ctx.process(), ctx.env(), API, out, &stream.to_le_bytes())?;
    ctx.set_last_error(WinError::SUCCESS)?;
    Ok(Reply::Return(S_OK))
}

/// # 契約
/// - 拒む: 流れでなければ `End`
/// - 後: 参照を一つ減らして残りの数を返す。0 になれば HGLOBAL を解放して最後のエラーを 0 にする @test(sake::guests olepicture::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 外した後で解放か最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, (u32,)) -> Result<Reply, End>)]
fn stream_release(ctx: &mut Ctx<'_, '_, Ole32>, (this,): (u32,)) -> Result<Reply, End> {
    const API: &str = "IStream::Release";
    if ctx.dll().streams.counted_value(this).is_none() {
        return Err(unsupported(API, Ole32Case::NotStream));
    }
    let (refs, removed) = ctx.dll_mut().streams.counted_release(this)?;
    if let Some(memory) = removed {
        ctx.free_com_object(this)?;
        super::needs::free_block(ctx, API, memory)?;
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    Ok(Reply::Return(refs))
}

