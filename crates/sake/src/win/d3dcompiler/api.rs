//! d3dcompiler_47 の関数の表と `D3DCreateBlob`。

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::api::{Api, api};
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::ole32::com::S_OK;

use super::{D3dcompiler, blob};

/// 実装している d3dcompiler_47 の関数。
pub static APIS: [Api; 1] = [
    api!(D3dcompiler, "D3DCreateBlob", create_blob),
];

/// D3DERR_INVALIDCALL。
const INVALID_CALL: u32 = 0x8876_086C;
/// E_OUTOFMEMORY。
const E_OUTOFMEMORY: u32 = 0x8007_000E;
/// D3DCreateBlob がヒープに頼む前に足す、オブジェクトの頭の大きさ - 1 (足してあふれる大きさは最後のエラーを変えずに断る)。
const BLOB_HEAD: u32 = 0x1F;

/// D3DCreateBlob — `size` バイトの、中身を書いていない ID3DBlob。
///
/// # 契約
/// - 拒む: 区画を取れなければ `Limit`。出力先に書けなければ access violation
/// - 後: NULL の出力先は D3DERR_INVALIDCALL。取れない大きさは E_OUTOFMEMORY (最後のエラーは ERROR_NOT_ENOUGH_MEMORY、オブジェクトの頭を足してあふれる大きさなら元のまま) で、出力先は元のまま。取れれば参照 1 の ID3DBlob と S_OK で、最後のエラーは変えない @test(sake::guests d3dparts::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 区画を作った後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, (u32, Va)) -> Result<Reply, End>)]
fn create_blob(ctx: &mut Ctx<'_, '_, D3dcompiler>, (size, out): (u32, Va)) -> Result<Reply, End> {
    if out.get() == 0 {
        return Ok(Reply::Return(INVALID_CALL));
    }
    if size.checked_add(BLOB_HEAD).is_none() {
        return Ok(Reply::Return(E_OUTOFMEMORY));
    }
    let Some((addr, _)) = blob::create(ctx, size)? else {
        return ctx.fail(WinError::NOT_ENOUGH_MEMORY, E_OUTOFMEMORY);
    };
    Ok(match ctx.write_or_raise(out, &addr.to_le_bytes())? {
        Ok(()) => Reply::Return(S_OK),
        Err(reply) => reply,
    })
}
