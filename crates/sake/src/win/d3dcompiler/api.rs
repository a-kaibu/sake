//! d3dcompiler_47 の関数の表と、シェーダーの入れ物を扱う関数。
//!
//! 入れ物の確かめ方は [`super::container`]、部品の選び方は [`super::part`] にあり、ここは引数の確かめの順と結果の ID3DBlob を扱う。

use crate::win::args::{DataLength, Flags, Number};
use kome::Resource;

use crate::end::End;
use crate::guest::{Va, host_len};
use crate::win::Reply;
use crate::win::api::{Api, api};
use crate::win::ctx::Ctx;
use crate::win::dxbc::assemble;
use crate::win::error::WinError;
use crate::win::ole32::com::S_OK;

use sake_shader::container::{Chunk, Container};
use super::container::{content, open};
use super::part::{Part, Tag, part, settable, stripped};
use super::{D3dcompiler, blob};

/// 実装している d3dcompiler_47 の関数。
pub static APIS: [Api; 8] = [
    api!(D3dcompiler, "D3DCreateBlob", typed create_blob),
    api!(D3dcompiler, "D3DGetBlobPart", typed get_blob_part),
    api!(D3dcompiler, "D3DGetDebugInfo", typed get_debug_info),
    api!(D3dcompiler, "D3DGetInputAndOutputSignatureBlob", typed get_input_and_output_signature_blob),
    api!(D3dcompiler, "D3DGetInputSignatureBlob", typed get_input_signature_blob),
    api!(D3dcompiler, "D3DGetOutputSignatureBlob", typed get_output_signature_blob),
    api!(D3dcompiler, "D3DSetBlobPart", typed set_blob_part),
    api!(D3dcompiler, "D3DStripShader", typed strip_shader),
];

/// D3DERR_INVALIDCALL。
pub(super) const INVALID_CALL: u32 = 0x8876_086C;
/// E_FAIL。
pub(super) const E_FAIL: u32 = 0x8000_4005;
/// E_OUTOFMEMORY。
const E_OUTOFMEMORY: u32 = 0x8007_000E;
/// D3DCreateBlob がヒープに頼む前に足す、オブジェクトの頭の大きさ - 1 (足してあふれる大きさは最後のエラーを変えずに断る)。
const BLOB_HEAD: u32 = 0x1F;

/// `result` の答えに、`out` へ `bytes` の ID3DBlob を書いた結果を合わせる。
///
/// # 契約
/// - 拒む: ID3DBlob を作れなければ `End`
/// - 後: 書ければ S_OK、書けなければ access violation の答え @test(sake::guests d3dbox::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 区画を作った後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, Va, &[u8]) -> Result<Reply, End>)]
pub(super) fn give(ctx: &mut Ctx<'_, '_, D3dcompiler>, out: Va, bytes: &[u8]) -> Result<Reply, End> {
    Ok(match blob::put(ctx, out, bytes)? {
        Ok(()) => Reply::Return(S_OK),
        Err(reply) => reply,
    })
}

/// 入れ物 `from` の区画 `chunks` と、あれば最後に `added` を入れた新しい入れ物の ID3DBlob を `out` へ書く。
///
/// # 契約
/// - 拒む: 大きさのあふれる区画、作れない ID3DBlob なら `End`。入れ物の大きさが 32 ビットに収まらなければ `Limit`
/// - 後: 区画を並びのまま入れた、検査和の正しい入れ物と S_OK。読み書きできなければ access violation の答え @test(sake::guests d3dstrip::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 区画を作った後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, &str, &Container, &[Chunk], Option<([u8; _], Vec<u8>)>, Va) -> Result<Reply, End>)]
fn give_container(ctx: &mut Ctx<'_, '_, D3dcompiler>, api: &'static str, from: &Container, chunks: &[Chunk], added: Option<(Tag, Vec<u8>)>, out: Va) -> Result<Reply, End> {
    let mut contents = Vec::new();
    for chunk in chunks {
        match content(from, ctx, api, *chunk)? {
            Ok(content) => contents.push((chunk.tag, content)),
            Err(reply) => return Ok(reply),
        }
    }
    contents.extend(added);
    let parts: Vec<(Tag, &[u8])> = contents.iter().map(|(tag, content)| (*tag, content.as_slice())).collect();
    let made = assemble(&parts).ok_or(End::Limit(Resource::BackingBytes))?;
    give(ctx, out, &made)
}

/// `size` バイトの入れ物 `data` から、番号 `number` の部品を取り出す。
///
/// # 契約
/// - 拒む: 大きさのあふれる区画、作れない ID3DBlob なら `End`
/// - 後: NULL の出力先・立っている旗・壊れた入れ物・知らない番号は D3DERR_INVALIDCALL、検査和の違いと無い部品は E_FAIL で、出力先は元のまま。部品があれば ID3DBlob と S_OK @test(sake::guests d3dparts::the_default_host_matches_windows) @test(sake::guests d3dbox::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 区画を作った後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, &str, (Va, DataLength, Number, Flags, Va)) -> Result<Reply, End>)]
fn take_part(ctx: &mut Ctx<'_, '_, D3dcompiler>, api: &'static str, (data, size, number, flags, out): (Va, DataLength, Number, Flags, Va)) -> Result<Reply, End> {
    if out.get() == 0 || flags.0 != 0 {
        return Ok(Reply::Return(INVALID_CALL));
    }
    let container = match open(ctx, data, size.0)? {
        Ok(container) => container,
        Err(reply) => return Ok(reply),
    };
    match part(number.0) {
        None => Ok(Reply::Return(INVALID_CALL)),
        Some(Part::Raw(tag)) => {
            let Some(chunk) = container.find(&[tag]) else { return Ok(Reply::Return(E_FAIL)) };
            match content(&container, ctx, api, chunk)? {
                Ok(content) => give(ctx, out, &content),
                Err(reply) => Ok(reply),
            }
        }
        Some(Part::Boxed(wanted)) => {
            let chosen: Option<Vec<Chunk>> = wanted.iter().map(|tags| container.find(tags)).collect();
            let Some(chosen) = chosen else { return Ok(Reply::Return(E_FAIL)) };
            give_container(ctx, api, &container, &chosen, None, out)
        }
    }
}

/// D3DCreateBlob が、ヒープに頼む前に断る答え。
///
/// # 契約
/// - 拒む: なし
/// - 後: NULL の出力先は D3DERR_INVALIDCALL、オブジェクトの頭を足して 32 ビットをあふれる大きさは E_OUTOFMEMORY、他は `None` @test(sake::guests d3dparts::the_default_host_matches_windows) @kani(d3dcompiler_blob_refusals)
///
/// 篩型で絞らない: 大きさも出力先もどの値でも
pub(super) const fn blob_refused(size: u32, out: Va) -> Option<u32> {
    if out.get() == 0 {
        return Some(INVALID_CALL);
    }
    if size.checked_add(BLOB_HEAD).is_none() {
        return Some(E_OUTOFMEMORY);
    }
    None
}

/// D3DCreateBlob — `size` バイトの、中身を書いていない ID3DBlob。
///
/// # 契約
/// - 拒む: 区画を取れなければ `Limit`。出力先に書けなければ access violation
/// - 後: NULL の出力先は D3DERR_INVALIDCALL。取れない大きさは E_OUTOFMEMORY (最後のエラーは ERROR_NOT_ENOUGH_MEMORY、オブジェクトの頭を足してあふれる大きさなら元のまま) で、出力先は元のまま。取れれば参照 1 の ID3DBlob と S_OK で、最後のエラーは変えない @test(sake::guests d3dparts::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 区画を作った後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, (DataLength, Va)) -> Result<Reply, End>)]
fn create_blob(ctx: &mut Ctx<'_, '_, D3dcompiler>, (size, out): (DataLength, Va)) -> Result<Reply, End> {
    if let Some(refused) = blob_refused(size.0, out) {
        return Ok(Reply::Return(refused));
    }
    let Some((addr, _)) = blob::create(ctx, size.0)? else {
        return ctx.fail(WinError::NOT_ENOUGH_MEMORY, E_OUTOFMEMORY);
    };
    Ok(match ctx.write_or_raise(out, &addr.to_le_bytes())? {
        Ok(()) => Reply::Return(S_OK),
        Err(reply) => reply,
    })
}

/// D3DGetBlobPart — 入れ物の部品を取り出す。
///
/// # 契約
/// - 拒む: [`take_part`] の `End`
/// - 後: [`take_part`] の答え @test(sake::guests d3dparts::the_default_host_matches_windows) @test(sake::guests d3dbox::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 区画を作った後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, (Va, DataLength, Number, Flags, Va)) -> Result<Reply, End>)]
fn get_blob_part(ctx: &mut Ctx<'_, '_, D3dcompiler>, args: (Va, DataLength, Number, Flags, Va)) -> Result<Reply, End> {
    take_part(ctx, "D3DGetBlobPart", args)
}

/// D3DGetDebugInfo — デバッグの情報 (SDBG)。
///
/// # 契約
/// - 拒む: [`take_part`] の `End`
/// - 後: D3D_BLOB_DEBUG_INFO の [`take_part`] の答え @test(sake::guests d3dparts::the_default_host_matches_windows) @test(sake::guests d3dbox::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 区画を作った後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, (Va, DataLength, Va)) -> Result<Reply, End>)]
fn get_debug_info(ctx: &mut Ctx<'_, '_, D3dcompiler>, (data, size, out): (Va, DataLength, Va)) -> Result<Reply, End> {
    take_part(ctx, "D3DGetDebugInfo", (data, size, Number(5), Flags(0), out))
}

/// D3DGetInputAndOutputSignatureBlob — 入力と出力の並びの入れ物。
///
/// # 契約
/// - 拒む: [`take_part`] の `End`
/// - 後: D3D_BLOB_INPUT_AND_OUTPUT_SIGNATURE_BLOB の [`take_part`] の答え @test(sake::guests d3dparts::the_default_host_matches_windows) @test(sake::guests d3dbox::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 区画を作った後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, (Va, DataLength, Va)) -> Result<Reply, End>)]
fn get_input_and_output_signature_blob(ctx: &mut Ctx<'_, '_, D3dcompiler>, (data, size, out): (Va, DataLength, Va)) -> Result<Reply, End> {
    take_part(ctx, "D3DGetInputAndOutputSignatureBlob", (data, size, Number(2), Flags(0), out))
}

/// D3DGetInputSignatureBlob — 入力の並びの入れ物。
///
/// # 契約
/// - 拒む: [`take_part`] の `End`
/// - 後: D3D_BLOB_INPUT_SIGNATURE_BLOB の [`take_part`] の答え @test(sake::guests d3dparts::the_default_host_matches_windows) @test(sake::guests d3dbox::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 区画を作った後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, (Va, DataLength, Va)) -> Result<Reply, End>)]
fn get_input_signature_blob(ctx: &mut Ctx<'_, '_, D3dcompiler>, (data, size, out): (Va, DataLength, Va)) -> Result<Reply, End> {
    take_part(ctx, "D3DGetInputSignatureBlob", (data, size, Number(0), Flags(0), out))
}

/// D3DGetOutputSignatureBlob — 出力の並びの入れ物。
///
/// # 契約
/// - 拒む: [`take_part`] の `End`
/// - 後: D3D_BLOB_OUTPUT_SIGNATURE_BLOB の [`take_part`] の答え @test(sake::guests d3dparts::the_default_host_matches_windows) @test(sake::guests d3dbox::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 区画を作った後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, (Va, DataLength, Va)) -> Result<Reply, End>)]
fn get_output_signature_blob(ctx: &mut Ctx<'_, '_, D3dcompiler>, (data, size, out): (Va, DataLength, Va)) -> Result<Reply, End> {
    take_part(ctx, "D3DGetOutputSignatureBlob", (data, size, Number(1), Flags(0), out))
}

/// D3DSetBlobPart — 自分の情報 (PRIV) かデバッグの名前 (ILDN) を置いた入れ物を作る。
///
/// # 契約
/// - 拒む: 大きさのあふれる区画、作れない ID3DBlob なら `End`
/// - 後: NULL の出力先・立っている旗・置けない番号・NULL か 0 バイトの中身・壊れた入れ物は D3DERR_INVALIDCALL (引数を検査和より先に確かめる)、検査和の違いは E_FAIL で、出力先は元のまま。他は、置く印の区画を全て除いて最後に置いた入れ物と S_OK。残す区画は、同じ印が並べばどれも最初のものの中身になる @test(sake::guests d3dstrip::the_default_host_matches_windows) @test(sake::guests d3dbox::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 区画を作った後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, (Va, DataLength, Number, Flags, Va, DataLength, Va)) -> Result<Reply, End>)]
fn set_blob_part(ctx: &mut Ctx<'_, '_, D3dcompiler>, (data, size, number, flags, content, length, out): (Va, DataLength, Number, Flags, Va, DataLength, Va)) -> Result<Reply, End> {
    let Some(tag) = settable(number.0) else { return Ok(Reply::Return(INVALID_CALL)) };
    if out.get() == 0 || flags.0 != 0 || content.get() == 0 || length.0 == 0 {
        return Ok(Reply::Return(INVALID_CALL));
    }
    let container = match open(ctx, data, size.0)? {
        Ok(container) => container,
        Err(reply) => return Ok(reply),
    };
    let added = match ctx.read_vec_or_raise(content, host_len(length.0))? {
        Ok(added) => added,
        Err(reply) => return Ok(reply),
    };
    // Windows は残す区画を印で引き直すので、同じ印の二つ目からの区画も最初の区画の中身になる。
    let mut kept: Vec<Chunk> = Vec::new();
    for chunk in &container.chunks {
        if chunk.tag != tag && let Some(first) = container.find(&[chunk.tag]) {
            kept.push(first);
        }
    }
    give_container(ctx, "D3DSetBlobPart", &container, &kept, Some((tag, added)), out)
}

/// D3DStripShader — 旗の区画を剥がした入れ物を作る。
///
/// # 契約
/// - 拒む: 大きさのあふれる区画、作れない ID3DBlob なら `End`
/// - 後: NULL の出力先は (引数の中で最初に確かめて) E_FAIL、壊れた入れ物は D3DERR_INVALIDCALL、検査和の違いは E_FAIL で、出力先は元のまま。他は、残る区画を並びのまま入れた入れ物と S_OK @test(sake::guests d3dstrip::the_default_host_matches_windows) @test(sake::guests d3dbox::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 区画を作った後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, (Va, DataLength, Flags, Va)) -> Result<Reply, End>)]
fn strip_shader(ctx: &mut Ctx<'_, '_, D3dcompiler>, (data, size, flags, out): (Va, DataLength, Flags, Va)) -> Result<Reply, End> {
    if out.get() == 0 {
        return Ok(Reply::Return(E_FAIL));
    }
    let container = match open(ctx, data, size.0)? {
        Ok(container) => container,
        Err(reply) => return Ok(reply),
    };
    let mut kept: Vec<Chunk> = Vec::new();
    for chunk in &container.chunks {
        if !stripped(flags.0, chunk.tag) {
            kept.push(*chunk);
        }
    }
    give_container(ctx, "D3DStripShader", &container, &kept, None, out)
}
