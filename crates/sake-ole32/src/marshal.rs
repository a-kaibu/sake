//! インターフェイスの受け渡し (`CoMarshalInterface`・`CoUnmarshalInterface`・`CoReleaseMarshalData`・
//! `CoMarshalInterThreadInterfaceInStream`・`CoGetInterfaceAndReleaseStream`)。
//!
//! 参照の数え方と流れの形は `sake-ole32-core` の `marshal`。同じアパートメントの取り出しだけを扱い、ほかのアパートメント (代理が
//! 要る) と、ole32 の流れでない流れと、IMarshal を持つオブジェクトは扱わない使い方。全て Windows 実機 (guest/comarshal.golden) で測った。

use sake_ole32_core::marshal::{Export, Face, HEAD, HEAD_BYTES, Home, Job, Mark, OBJREF, Objref, Proxy, REST_BYTES, Step, proxy};

use sake_num::{Absent, OrAbsent as _};

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, api, unsupported};
use sake::win::args::{ComObject, Flags, ValueType};
use sake::win::callback::{Arg, Then};
use sake::win::cases::Ole32Case;
use sake::win::ctx::Ctx;
use sake::win::ole32::Ole32;
use sake::win::ole32::coinit::Apartment;
use sake::win::ole32::com::{S_OK, com_out, guid};
use sake::win::ole32::object::{Method, call};
use sake::win::series;

use super::activate::read_guid;
use super::{flow, needs, stream::ISTREAM};

/// 受け渡しの関数。
pub static APIS: [Api; 5] = [
    api!(Ole32, "CoMarshalInterface", co_marshal_interface),
    api!(Ole32, "CoUnmarshalInterface", co_unmarshal_interface),
    api!(Ole32, "CoReleaseMarshalData", co_release_marshal_data),
    api!(Ole32, "CoMarshalInterThreadInterfaceInStream", co_marshal_inter_thread),
    api!(Ole32, "CoGetInterfaceAndReleaseStream", co_get_interface_and_release_stream),
];

/// CO_E_NOTINITIALIZED。
const CO_E_NOTINITIALIZED: u32 = 0x8004_01F0;
/// CO_E_OBJNOTCONNECTED。
const CO_E_OBJNOTCONNECTED: u32 = 0x8004_01FD;
/// E_INVALIDARG。
const E_INVALIDARG: u32 = 0x8007_0057;
/// E_NOINTERFACE。
const E_NOINTERFACE: u32 = 0x8000_4002;
/// E_UNEXPECTED。
const E_UNEXPECTED: u32 = 0x8000_FFFF;
/// REGDB_E_IIDNOTREG。
const REGDB_E_IIDNOTREG: u32 = 0x8004_0155;
/// STG_E_READFAULT。
const STG_E_READFAULT: u32 = 0x8003_001E;
/// RPC_E_INVALID_OBJREF。
const RPC_E_INVALID_OBJREF: u32 = 0x8001_011D;
/// MSHLFLAGS の、測った値の終わり。
const MEASURED_FLAGS: u32 = 6;
/// MSHLFLAGS の、引数の誤りになると測った値の始め。
const BAD_FLAGS: u32 = 0x100;
/// MSHCTX_CROSSCTX の次 (E_UNEXPECTED と測った値)。
const AFTER_CONTEXTS: u32 = 5;
/// 引数の誤りと測った文脈。
const BAD_CONTEXT: u32 = 100;
/// OBJREF の番地の列より前の大きさ。
const BEFORE_ADDRESSES: usize = 64;
/// MSHCTX_INPROC。
const IN_PROCESS: u32 = 3;
/// IID_IUnknown。
const IID_UNKNOWN: [u8; 16] = guid(0x00000000_0000_0000_C000_000000000046);
/// IID_IMarshal。
const IID_MARSHAL: [u8; 16] = guid(0x00000003_0000_0000_C000_000000000046);

/// 呼んだスレッドのアパートメント。初期化していなければ、そのときの答え。
///
/// # 契約
/// - 拒む: 初期化していないで、ほかに複数のスレッドのアパートメントがあれば `Unsupported`
/// - 後: 一本はスレッドごと、複数は一つ。どれも無ければ CO_E_NOTINITIALIZED @test(sake::guests comarshal::the_default_host_matches_windows)
fn home(ctx: &Ctx<'_, '_, Ole32>, api: &'static str) -> Result<Result<Home, u32>, End> {
    let thread = ctx.thread();
    if let Some(entered) = ctx.dll().co_init.entered.get(&thread) {
        return Ok(Ok(match entered.apartment {
            Apartment::Single => Home::Single(thread),
            Apartment::Multi => Home::Multi,
        }));
    }
    if multi_apartment(ctx) { Err(unsupported(api, Ole32Case::MarshalImplicitMta)) } else { Ok(Err(CO_E_NOTINITIALIZED)) }
}

/// 複数のスレッドのアパートメントに入っているスレッドがあるか。
fn multi_apartment(ctx: &Ctx<'_, '_, Ole32>) -> bool {
    for entered in ctx.dll().co_init.entered.values() {
        if entered.apartment == Apartment::Multi {
            return true;
        }
    }
    false
}

/// 流れが ole32 の流れであること。
fn own_stream(ctx: &Ctx<'_, '_, Ole32>, api: &'static str, stream: u32) -> Result<(), End> {
    if flow::is_stream(ctx.dll(), stream) { Ok(()) } else { Err(unsupported(api, Ole32Case::MarshalForeignStream)) }
}

/// `pointer` を尋ねる呼び出し。`iid` と書き戻し先を自分の場所で渡す。
fn ask(ctx: &mut Ctx<'_, '_, Ole32>, pointer: u32, iid: [u8; 16], step: Step) -> Result<Reply, End> {
    call(ctx, pointer, Method::Query, vec![Arg::Block(iid.to_vec()), Arg::Block(vec![0; 4])], Then::Marshal(Box::new(step)))
}

/// `pointers` を順に Release してから `value` を返す。
fn release_all(ctx: &mut Ctx<'_, '_, Ole32>, pointers: Vec<u32>, value: u32) -> Result<Reply, End> {
    series::methods(ctx, pointers.into_iter().map(series::Method::release).collect(), value)
}

/// 途中で止めた仕事の答え。CoMarshalInterThreadInterfaceInStream の流れは放す。
fn abandon(ctx: &mut Ctx<'_, '_, Ole32>, job: Job, taken: Vec<u32>, value: u32) -> Result<Reply, End> {
    if job.out.is_some() {
        flow::release(ctx, "CoMarshalInterThreadInterfaceInStream", job.stream)?;
    }
    release_all(ctx, taken, value)
}

/// `CoMarshalInterface(流れ, IID, オブジェクト, 文脈, 予約, 旗)`。
///
/// # 契約
/// - 拒む: 予約の引数、測っていない文脈と旗、ole32 の流れでない流れは `Unsupported`
/// - 後: 初期化していないと CO_E_NOTINITIALIZED、NULL と誤った旗は E_INVALIDARG。他はオブジェクトの関数を呼んで控える @test(sake::guests comarshal::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — オブジェクトの関数の呼び出し
fn co_marshal_interface(
    ctx: &mut Ctx<'_, '_, Ole32>,
    (stream, iid, object, context, reserved, flags): (Va, Va, Va, ValueType, Va, Flags),
) -> Result<Reply, End> {
    const API: &str = "CoMarshalInterface";
    let home = match home(ctx, API)? {
        Ok(home) => home,
        Err(answer) => return Ok(Reply::Return(answer)),
    };
    if stream.get() == 0 || object.get() == 0 || flags.0 >= BAD_FLAGS || context.0 == BAD_CONTEXT {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    if reserved.get() != 0 || !matches!(context.0, 0 | 1 | IN_PROCESS | AFTER_CONTEXTS) || flags.0 >= MEASURED_FLAGS {
        return Err(unsupported(API, Ole32Case::MarshalArguments));
    }
    own_stream(ctx, API, stream.get())?;
    let iid = read_guid(ctx, API, iid.get())?;
    if context.0 == AFTER_CONTEXTS {
        // 存在しない文脈は、番地の列の前まで書いてから失敗する。参照は持たない。
        let bytes = Objref { iid, flags: flags.0, stub: 0 }.bytes();
        flow::write(ctx, API, stream.get(), bytes.get(..BEFORE_ADDRESSES).absent(Absent::PastEnd, &bytes))?;
        return Ok(Reply::Return(E_UNEXPECTED));
    }
    let job = Job { object: object.get(), iid, flags: flags.0, stream: stream.get(), out: None, home };
    ask(ctx, job.object, IID_MARSHAL, Step::AskedMarshal(job))
}

/// `CoMarshalInterThreadInterfaceInStream(IID, オブジェクト, 流れの出力先)`。
///
/// # 契約
/// - 拒む: 書けない出力先は `End`
/// - 後: 初期化していないと CO_E_NOTINITIALIZED、NULL は E_INVALIDARG。他は流れを作り、普通の旗で控える @test(sake::guests comarshal::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 流れを作った後でオブジェクトの関数を呼ぶ
fn co_marshal_inter_thread(ctx: &mut Ctx<'_, '_, Ole32>, (iid, object, out): (Va, Va, Va)) -> Result<Reply, End> {
    const API: &str = "CoMarshalInterThreadInterfaceInStream";
    let home = match home(ctx, API)? {
        Ok(home) => home,
        Err(answer) => return Ok(Reply::Return(answer)),
    };
    if out.get() == 0 || object.get() == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    com_out(ctx.process(), ctx.env(), API, out.get(), &[0; 4])?;
    let iid = read_guid(ctx, API, iid.get())?;
    let memory = needs::empty_block(ctx, API)?;
    let stream = ctx.com_object(&ISTREAM)?;
    flow::open(ctx, API, stream, memory, true)?;
    let job = Job { object: object.get(), iid, flags: 0, stream, out: Some(out.get()), home };
    ask(ctx, job.object, IID_MARSHAL, Step::AskedMarshal(job))
}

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
fn co_unmarshal_interface(ctx: &mut Ctx<'_, '_, Ole32>, (stream, iid, out): (Va, Va, Va)) -> Result<Reply, End> {
    unmarshal(ctx, "CoUnmarshalInterface", (stream, iid, out), false)
}

/// `CoGetInterfaceAndReleaseStream(流れ, IID, 出力先)`。
///
/// # 契約
/// - 後: [`unmarshal`] をして流れを放す @test(sake::guests comarshal::the_default_host_matches_windows)
fn co_get_interface_and_release_stream(ctx: &mut Ctx<'_, '_, Ole32>, (stream, iid, out): (Va, Va, Va)) -> Result<Reply, End> {
    unmarshal(ctx, "CoGetInterfaceAndReleaseStream", (stream, iid, out), true)
}

/// `CoReleaseMarshalData(流れ)`。
///
/// # 契約
/// - 拒む: ole32 の流れでない流れ、ほかのアパートメントの控えは `Unsupported`
/// - 後: 控えの数を一つ減らして S_OK。控えが無くても S_OK @test(sake::guests comarshal::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 流れの位置が進む
fn co_release_marshal_data(ctx: &mut Ctx<'_, '_, Ole32>, (stream,): (Va,)) -> Result<Reply, End> {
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

/// 控えて、流れに OBJREF を書き、余った参照を返す。
fn commit(ctx: &mut Ctx<'_, '_, Ole32>, job: Job, identity: u32, face: Option<Face>) -> Result<Reply, End> {
    let api = if job.out.is_some() { "CoMarshalInterThreadInterfaceInStream" } else { "CoMarshalInterface" };
    let done = ctx.dll_mut().marshals.export(Export { home: job.home, identity, face });
    let bytes = Objref { iid: job.iid, flags: job.flags, stub: done.stub }.bytes();
    flow::write(ctx, api, job.stream, &bytes)?;
    if let Some(out) = job.out {
        flow::seek(ctx, api, ComObject(job.stream), flow::Seek { by: 0, origin: 0 })?;
        com_out(ctx.process(), ctx.env(), api, out, &job.stream.to_le_bytes())?;
    }
    release_all(ctx, done.spare, S_OK)
}

/// オブジェクトの関数が `result` を返し、書き戻しの中身が `contents` の後の続き。
///
/// # 契約
/// - 拒む: IMarshal を持つか IUnknown を断るオブジェクト、測っていない IID の代理は `Unsupported`
/// - 後: 冒頭の順に呼び進め、最後に関数の答え @test(sake::guests comarshal::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 控えた後で止まる
pub(crate) fn returned(ctx: &mut Ctx<'_, '_, Ole32>, step: Step, result: u32, contents: &[Vec<u8>]) -> Result<Reply, End> {
    const API: &str = "CoMarshalInterface";
    let accepted = result.cast_signed() >= 0;
    let written = contents.get(1).and_then(|bytes| <[u8; 4]>::try_from(bytes.as_slice()).ok()).map(u32::from_le_bytes);
    match step {
        Step::AskedMarshal(job) => {
            if accepted {
                return Err(unsupported(API, Ole32Case::MarshalCustom));
            }
            ask(ctx, job.object, IID_UNKNOWN, Step::AskedIdentity(job))
        }
        Step::AskedIdentity(job) => {
            let Some(identity) = written.filter(|_| accepted) else { return Err(unsupported(API, Ole32Case::MarshalCustom)) };
            if job.iid == IID_UNKNOWN {
                commit(ctx, job, identity, None)
            } else {
                ask(ctx, job.object, job.iid, Step::AskedFace { job, identity })
            }
        }
        Step::AskedFace { job, identity } => {
            let Some(pointer) = written.filter(|_| accepted) else { return abandon(ctx, job, vec![identity], E_NOINTERFACE) };
            match proxy(job.iid) {
                Proxy::Unmeasured => Err(unsupported(API, Ole32Case::MarshalProxy)),
                Proxy::Missing => abandon(ctx, job, vec![pointer, identity], REGDB_E_IIDNOTREG),
                Proxy::Registered if ctx.dll().marshals.has_face(job.home, identity, job.iid) => {
                    commit(ctx, job, identity, Some(Face { iid: job.iid, pointer }))
                }
                Proxy::Registered => call(ctx, pointer, Method::Keep, Vec::new(), Then::Marshal(Box::new(Step::Added { job, identity, pointer }))),
            }
        }
        Step::Added { job, identity, pointer } => commit(ctx, job, identity, Some(Face { iid: job.iid, pointer })),
        Step::Unmarshaled(mark) => {
            let gone = ctx.dll_mut().marshals.consume(mark);
            release_all(ctx, gone, result)
        }
        Step::Ending { rest, last } => ending(ctx, rest, last),
    }
}

/// 残りの参照を後ろから返し、尽きたらクラスのオブジェクトの取り消しへ進む。
fn ending(ctx: &mut Ctx<'_, '_, Ole32>, mut rest: Vec<u32>, last: bool) -> Result<Reply, End> {
    match rest.pop() {
        Some(pointer) => call(ctx, pointer, Method::Release, Vec::new(), Then::Marshal(Box::new(Step::Ending { rest, last }))),
        None => super::classobj::apartment_ends(ctx, last),
    }
}

/// 呼んだスレッドの CoUninitialize で終わるアパートメントの控えの参照を返してから、クラスのオブジェクトを取り消す答え。
///
/// # 契約
/// - 後: 一本のアパートメントはそのスレッドの控え、複数は残る複数のスレッドが無いときだけ返す @test(sake::guests comarshal::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 控えを消した後でオブジェクトの関数を呼ぶ
pub(crate) fn apartment_ends(ctx: &mut Ctx<'_, '_, Ole32>, apartment: Option<Apartment>, last: bool) -> Result<Reply, End> {
    let thread = ctx.thread();
    let home = match apartment {
        Some(Apartment::Single) => Some(Home::Single(thread)),
        Some(Apartment::Multi) if !multi_apartment(ctx) => Some(Home::Multi),
        Some(Apartment::Multi) | None => None,
    };
    let mut rest = match home {
        Some(home) => ctx.dll_mut().marshals.end(home),
        None => Vec::new(),
    };
    rest.reverse();
    ending(ctx, rest, last)
}
