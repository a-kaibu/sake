//! d3dx9 の関数の表 (`D3DXAssembleShader`)。
//!
//! 文の組み立ては [`super::asm`] にあり、ここはゲストのメモリと最後のエラーを扱う。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::{self, Guest as _};
use sake::win::api::{Api, api, unsupported};
use sake::win::args::{DataLength, Flags};
use crate::d3dx9::cases::D3dx9Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::ole32::com::S_OK;

use super::asm::{Assembly, assemble};
use super::{D3dx9, needs};

/// 実装している d3dx9 の関数。
pub static APIS: [Api; 2] = [
    api!(D3dx9, "D3DXCreateBuffer", create_buffer),
    api!(D3dx9, "D3DXAssembleShader", assemble_shader),
];

/// D3DERR_INVALIDCALL。
const INVALIDCALL: u32 = 0x8876_086C;
/// E_OUTOFMEMORY。
const OUT_OF_MEMORY: u32 = 0x8007_000E;

/// D3DXCreateBuffer — `size` バイトの ID3DXBuffer を作る。
///
/// # 契約
/// - 拒む: 区画を取れなければ `Limit`。出力先に書けなければ access violation
/// - 後: NULL の出力先は D3DERR_INVALIDCALL。ヒープに入らない大きさは出力先を変えず E_OUTOFMEMORY で、最後のエラーは ERROR_NOT_ENOUGH_MEMORY。他は新しいバッファを書いて S_OK で、最後のエラーは 0 @test(sake::guests d3dxsurf::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — バッファを作った後で止まる
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (DataLength, Va)) -> Result<Reply, End>)]
fn create_buffer(ctx: &mut Ctx<'_, '_, D3dx9>, (size, out): (DataLength, Va)) -> Result<Reply, End> {
    if out.get() == 0 {
        return Ok(Reply::Return(INVALIDCALL));
    }
    let Some(buffer) = needs::new_buffer(ctx, size.0)? else {
        ctx.set_last_error(WinError::NOT_ENOUGH_MEMORY)?;
        return Ok(Reply::Return(OUT_OF_MEMORY));
    };
    Ok(match ctx.write_or_raise(out, &buffer.to_le_bytes())? {
        Ok(()) => Reply::Return(S_OK),
        Err(reply) => reply,
    })
}

/// D3DXSHADER_SKIPVALIDATION。
const SKIP_VALIDATION: u32 = 2;

/// D3DXAssembleShader — シェーダーの文を語の列に組み立てる。
///
/// # 契約
/// - 拒む: 定義の列か取り込みの口、[`D3dx9Case::OtherFlags`] の旗、読めない文、測っていない文と誤り、検査を省く旗の付いた誤りのある文なら `End`。出力先に書けなければ access violation
/// - 後: NULL の文は空の文と同じ。[`assemble`] の語の ID3DXBuffer と S_OK か、NULL と失敗の値。知らせの文は終わりの 0 まで含む ID3DXBuffer。NULL の出力先には書かない。最後のエラーはプロセスで初めての呼び出しだけが 0 にする @test(sake::guests asmps10::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — バッファを作った後で止まる
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, DataLength, Va, Va, Flags, Va, Va)) -> Result<Reply, End>)]
fn assemble_shader(ctx: &mut Ctx<'_, '_, D3dx9>, (source, len, defines, include, flags, shader, messages): (Va, DataLength, Va, Va, Flags, Va, Va)) -> Result<Reply, End> {
    const API: &str = "D3DXAssembleShader";
    if defines.get() != 0 || include.get() != 0 {
        return Err(unsupported(API, D3dx9Case::DefinesOrInclude));
    }
    if flags.0 & !SKIP_VALIDATION != 0 {
        return Err(unsupported(API, D3dx9Case::OtherFlags));
    }
    let text = if source.get() == 0 {
        Vec::new()
    } else {
        abi::read_vec(ctx.process(), ctx.env(), source, sake::guest::host_len(len.0)).or_unsupported(API, D3dx9Case::UnreadableSource)?
    };
    let Assembly { outcome, messages: said } = assemble(&text).map_err(|case| unsupported(API, crate::d3dx9::cases::D3dx9Case::from(case)))?;
    let (result, words) = match outcome {
        Ok(words) => (S_OK, Some(words)),
        Err(_) if flags.0 != 0 => return Err(unsupported(API, D3dx9Case::SkippedErrors)),
        Err(result) => (result, None),
    };
    if !core::mem::replace(&mut ctx.dll_mut().assembled, true) {
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    let made = match words {
        Some(words) => {
            let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
            needs::put_buffer(ctx, shader, &bytes)?
        }
        None if shader.get() == 0 => Ok(()),
        None => ctx.write_or_raise(shader, &[0; 4])?,
    };
    if let Err(reply) = made {
        return Ok(reply);
    }
    let mut said = said.into_bytes();
    said.push(0);
    Ok(match needs::put_buffer(ctx, messages, &said)? {
        Ok(()) => Reply::Return(result),
        Err(reply) => reply,
    })
}
