//! D3DDisassemble: 引数を確かめ、入れ物を文 ([`super::disassemble`]) にして ID3DBlob に入れる。

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::api::{Api, api, unsupported};
use crate::win::args::{DataLength, Flags};
use crate::win::cases::D3dcompilerCase;
use crate::win::ctx::Ctx;

use super::D3dcompiler;
use super::api::{E_FAIL, INVALID_CALL, give};
use super::container::open;
use super::disassemble::{Look, Stop, text};
use super::needs::c_text;

/// 実装している関数。
pub static APIS: [Api; 1] = [
    api!(D3dcompiler, "D3DDisassemble", typed d3d_disassemble),
];

/// E_INVALIDARG。
const E_INVALIDARG: u32 = 0x8007_0057;
/// 9 の代の本体の、頭の語の上の半分 (画素・頂点と、それぞれの関数の断片)。
const OLD: [u32; 4] = [0xFFFF, 0xFFFE, 0x4C50, 0x4C56];

/// D3DDisassemble — シェーダーの入れ物の本体を、読める文にする。
///
/// # 契約
/// - 拒む: 9 の代の本体、文の作り方を測っていない区画のある入れ物、Windows が外のメモリを読む入れ物、作れない ID3DBlob なら `End`
/// - 後: 出力先を NULL にしてから、知らない旗と NULL の入れ物は D3DERR_INVALIDCALL、0 の大きさは E_INVALIDARG、壊れた入れ物・検査和の違い・本体の無い入れ物・無い段の本体は E_FAIL。他は、NUL で終わる文の ID3DBlob と S_OK @test(sake::guests d3dasmargs::the_default_host_matches_windows) @test(sake::guests d3dasmflags::the_default_host_matches_windows) @test(sake::guests d3dasmhead::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 区画を作った後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, (Va, DataLength, Flags, Va, Va)) -> Result<Reply, End>)]
fn d3d_disassemble(ctx: &mut Ctx<'_, '_, D3dcompiler>, (data, size, flags, comments, out): (Va, DataLength, Flags, Va, Va)) -> Result<Reply, End> {
    if let Err(reply) = ctx.write_or_raise(out, &[0; 4])? {
        return Ok(reply);
    }
    let Some(look) = Look::of(flags.0).filter(|_| data.get() != 0) else { return Ok(Reply::Return(INVALID_CALL)) };
    if size.0 == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    if size.0 > 4 {
        match ctx.read_or_raise::<u32>(data)? {
            Ok(head) if OLD.contains(&(head >> 16)) => return Err(unsupported("D3DDisassemble", D3dcompilerCase::OldProgram)),
            Ok(_) => {}
            Err(reply) => return Ok(reply),
        }
    }
    let container = match open(ctx, data, size.0)? {
        Ok(container) => container,
        Err(Reply::Return(_)) => return Ok(Reply::Return(E_FAIL)),
        Err(reply) => return Ok(reply),
    };
    let comments = match c_text(ctx, comments.get())? {
        Ok(comments) => comments,
        Err(reply) => return Ok(reply),
    };
    match text(&container, look, &comments) {
        Ok(text) => give(ctx, out, &text),
        Err(Stop::Fail) => Ok(Reply::Return(E_FAIL)),
        Err(Stop::Strange) => Err(unsupported("D3DDisassemble", D3dcompilerCase::StrangeProgram)),
    }
}
