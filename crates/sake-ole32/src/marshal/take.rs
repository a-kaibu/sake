//! 流れの控えを読んで取り出すか放す側 (`CoUnmarshalInterface`・`CoGetInterfaceAndReleaseStream`・`CoReleaseMarshalData`)。

use sake_ole32_core::marshal::{HEAD, HEAD_BYTES, Mark, OBJREF, Objref, REST_BYTES, Step};

use super::*;

/// 流れから控えの指し方を読む。読めなければ、そのときの答え。
///
/// # 契約
/// - 後: 先頭の [`HEAD`] バイトが足りなければ STG_E_READFAULT、標準の OBJREF でなければ RPC_E_INVALID_OBJREF @test(sake::guests comarshal::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 流れの位置が進む
fn read_mark(ctx: &mut Ctx<'_, '_, Ole32>, api: &'static str, stream: u32) -> Result<Result<Mark, u32>, End> {
    let mut bytes = flow::read(ctx, api, ComObject(stream), HEAD_BYTES)?;
    if bytes.len() < HEAD {
        return Ok(Err(STG_E_READFAULT));
    }
    if !Objref::is_standard(&bytes) {
        return Ok(Err(RPC_E_INVALID_OBJREF));
    }
    bytes.extend(flow::read(ctx, api, ComObject(stream), REST_BYTES)?);
    Ok(Objref::parse(&bytes).filter(|_| bytes.len() == OBJREF).ok_or(STG_E_READFAULT))
}

/// 取り出しを始める。`release` なら流れを放す。
///
/// # 契約
/// - 拒む: ole32 の流れでない流れ、ほかのアパートメントの控えは `Unsupported`
/// - 後: 控えがあれば IID の口を尋ね、無ければ CO_E_OBJNOTCONNECTED @test(sake::guests comarshal::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 流れを読んで放した後で止まる
fn unmarshal(ctx: &mut Ctx<'_, '_, Ole32>, api: &'static str, (stream, iid, out): (Va, Va, Va), release: bool) -> Result<Reply, End> {
    let home = match home(ctx, api)? {
        Ok(home) => home,
        Err(answer) => return Ok(Reply::Return(answer)),
    };
    if stream.get() == 0 || out.get() == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    com_out(ctx.process(), ctx.env(), api, out.get(), &[0; 4])?;
    own_stream(ctx, api, stream.get())?;
    let mark = read_mark(ctx, api, stream.get())?;
    if release {
        flow::release(ctx, api, stream.get())?;
    }
    let mark = match mark {
        Ok(mark) => mark,
        Err(answer) => return Ok(Reply::Return(answer)),
    };
    let Some(stub) = ctx.dll().marshals.stub(mark.stub) else { return Ok(Reply::Return(CO_E_OBJNOTCONNECTED)) };
    if stub.home != home {
        return Err(unsupported(api, Ole32Case::MarshalCrossApartment));
    }
    let identity = stub.identity;
    call(ctx, identity, Method::Query, vec![Arg::Value(iid.get()), Arg::Value(out.get())], Then::Marshal(Box::new(Step::Unmarshaled(mark))))
}

/// `CoUnmarshalInterface(流れ, IID, 出力先)`。
///
/// # 契約
/// - 後: [`unmarshal`] @test(sake::guests comarshal::the_default_host_matches_windows)
pub(super) fn co_unmarshal_interface(ctx: &mut Ctx<'_, '_, Ole32>, (stream, iid, out): (Va, Va, Va)) -> Result<Reply, End> {
    unmarshal(ctx, "CoUnmarshalInterface", (stream, iid, out), false)
}

/// `CoGetInterfaceAndReleaseStream(流れ, IID, 出力先)`。
///
/// # 契約
/// - 後: [`unmarshal`] をして流れを放す @test(sake::guests comarshal::the_default_host_matches_windows)
pub(super) fn co_get_interface_and_release_stream(ctx: &mut Ctx<'_, '_, Ole32>, (stream, iid, out): (Va, Va, Va)) -> Result<Reply, End> {
    unmarshal(ctx, "CoGetInterfaceAndReleaseStream", (stream, iid, out), true)
}

/// `CoReleaseMarshalData(流れ)`。
///
/// # 契約
/// - 拒む: ole32 の流れでない流れ、ほかのアパートメントの控えは `Unsupported`
/// - 後: 控えの数を一つ減らして S_OK。控えが無くても S_OK @test(sake::guests comarshal::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 流れの位置が進む
pub(super) fn co_release_marshal_data(ctx: &mut Ctx<'_, '_, Ole32>, (stream,): (Va,)) -> Result<Reply, End> {
    const API: &str = "CoReleaseMarshalData";
    let home = match home(ctx, API)? {
        Ok(home) => home,
        Err(answer) => return Ok(Reply::Return(answer)),
    };
    if stream.get() == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    own_stream(ctx, API, stream.get())?;
    let mark = match read_mark(ctx, API, stream.get())? {
        Ok(mark) => mark,
        Err(answer) => return Ok(Reply::Return(answer)),
    };
    if ctx.dll().marshals.stub(mark.stub).is_some_and(|stub| stub.home != home) {
        return Err(unsupported(API, Ole32Case::MarshalCrossApartment));
    }
    let gone = ctx.dll_mut().marshals.release(mark.stub);
    release_all(ctx, gone, S_OK)
}
