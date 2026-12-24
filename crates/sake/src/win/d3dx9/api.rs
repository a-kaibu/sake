//! d3dx9 の関数の表 (`D3DXAssembleShader`)。
//!
//! 文の組み立ては [`super::asm`] にあり、ここはゲストのメモリと最後のエラーを扱う。

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::abi::{self, Guest as _};
use crate::win::api::{Api, api, unsupported};
use crate::win::args::{DataLength, Flags};
use crate::win::cases::D3dx9Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::ole32::com::S_OK;

use super::asm::{Assembly, assemble};
use super::{D3dx9, needs};

/// 実装している d3dx9 の関数。
pub static APIS: [Api; 1] = [
    api!(D3dx9, "D3DXAssembleShader", typed assemble_shader),
];

/// D3DXSHADER_SKIPVALIDATION。
const SKIP_VALIDATION: u32 = 2;

/// D3DXAssembleShader — シェーダーの文を語の列に組み立てる。
///
/// # 契約
/// - 拒む: 定義の列か取り込みの口、[`D3dx9Case::OtherFlags`] の旗、読めない文、測っていない文と誤り、検査を省く旗の付いた誤りのある文なら `End`。出力先に書けなければ access violation
/// - 後: NULL の文は空の文と同じ。[`assemble`] の語の ID3DXBuffer と S_OK か、NULL と失敗の値。知らせの文は終わりの 0 まで含む ID3DXBuffer。NULL の出力先には書かない。最後のエラーはプロセスで初めての呼び出しだけが 0 にする @test(sake::guests asmps10::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — バッファを作った後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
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
        abi::read_vec(ctx.process(), ctx.env(), source, crate::guest::host_len(len.0)).or_unsupported(API, D3dx9Case::UnreadableSource)?
    };
    let Assembly { outcome, messages: said } = assemble(&text).map_err(|case| unsupported(API, crate::win::cases::D3dx9Case::from(case)))?;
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
