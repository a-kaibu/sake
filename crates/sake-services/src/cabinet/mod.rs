//! cabinet の FDI (書庫の展開) の関数と、その状態。
//!
//! Windows 実機 (guest/fdiopen.golden) で測った。どの関数も呼び出し元が引数を捨てる (cdecl)。最後のエラーは変えない。
//! - FDICreate は ERF が NULL なら何も呼ばずに NULL。他は pfnalloc(0x804) の番地を HFDI にする。NULL が返れば ERF を
//!   FDIERROR_ALLOC_FAIL にして NULL。他の関数の NULL と cpuType はここでは確かめない。
//! - FDIIsCabinet は、ファイルの今の位置から pfnread で 36 バイトを一度だけ読む。36 バイト読めないか書庫でなければ FALSE で ERF を
//!   変えない。版が 1.3 でなければ ERF を FDIERROR_UNKNOWN_CABINET_VERSION と版にして FALSE。
//! - FDIDestroy は FDICopy が取った置き場と HFDI を pfnfree で返して TRUE。NULL なら何も呼ばずに FALSE。

pub mod cases;
pub mod copy;

use sake_num::{Absent, OrAbsent as _};
use sake_cabinet_core::copy::Buffers;
use sake_cabinet_core::header::{HEADER, Probe, probe};
use sake_ordered::BTreeMap;
use sake_save::Save;

use sake::end::End;
use sake::guest::Va;
use sake::win::{Reply, state};
use sake::win::api::{Api, api, unsupported};
use sake::win::callback::Arg;
use sake::win::ctx::Ctx;
use sake::win::leaf::{Continues, call};

use cases::CabinetCase;

/// FDICreate が pfnalloc に頼む大きさ。
const HANDLE_BYTES: u32 = 0x804;

/// FDIERROR_UNKNOWN_CABINET_VERSION。
const UNKNOWN_VERSION: u32 = 3;
/// FDIERROR_ALLOC_FAIL。
const ALLOC_FAIL: u32 = 5;

/// 一つの HFDI の、ゲストの関数と ERF。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Fdi {
    /// pfnalloc。
    #[save(1)]
    alloc: u32,
    /// pfnfree。
    #[save(2)]
    free: u32,
    /// pfnopen。
    #[save(3)]
    open: u32,
    /// pfnread。
    #[save(4)]
    read: u32,
    /// pfnwrite。
    #[save(5)]
    write: u32,
    /// pfnclose。
    #[save(6)]
    close: u32,
    /// pfnseek。
    #[save(7)]
    seek: u32,
    /// ERF の番地 (NULL でない)。
    #[save(8)]
    erf: u32,
}

/// cabinet の状態。
#[derive(Debug, Default, Save)]
pub struct Cabinet {
    /// 開いた HFDI。
    #[save(1)]
    opened: BTreeMap<u32, Fdi>,
    /// HFDI ごとの、FDICopy が呼び出しをまたいで持つ置き場。
    #[save(2, absent = BTreeMap::new())]
    buffers: BTreeMap<u32, Buffers>,
}

/// ゲストの関数が戻った後の続き。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Step {
    /// FDICreate の pfnalloc。
    #[save(1)]
    Allocated(#[save(1)] Fdi),
    /// FDIIsCabinet の pfnread。
    #[save(2)]
    Read {
        /// ERF の番地。
        #[save(1)]
        erf: u32,
        /// FDICABINETINFO の番地。
        #[save(2)]
        info: u32,
    },
    /// FDIDestroy の pfnfree。
    #[save(3)]
    Freed,
    /// FDIDestroy が置き場を返している途中。
    #[save(4)]
    Freeing {
        /// pfnfree。
        #[save(1)]
        free: u32,
        /// まだ返していない置き場。
        #[save(2)]
        rest: Vec<u32>,
    },
    /// FDICopy の途中。
    #[save(5)]
    Copy(#[save(1)] Box<copy::Copying>),
}

sake::win::leaf::leaf!(Cabinet, Cabinet, continues Step);

/// この DLL の関数の表。
static TABLES: &[&[Api]] = &[
    &APIS,
];

impl sake::win::ctx::SetsLastError for Cabinet {}

/// FDI の関数。
pub static APIS: [Api; 4] = [
    api!(Cabinet, "FDICreate", create),
    api!(Cabinet, "FDIIsCabinet", is_cabinet),
    api!(Cabinet, "FDIDestroy", destroy),
    api!(Cabinet, "FDICopy", copy::copy),
];

/// ERF に (erfOper, erfType, fError) を書く。
///
/// # 契約
/// - 拒む: 書けなければ `End`
/// - 後: 三つの語 @test(sake::guests fdiopen::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中まで書いて止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを書くだけ)
fn report(ctx: &mut Ctx<'_, '_, Cabinet>, api: &'static str, erf: u32, [oper, kind, error]: [u32; 3]) -> Result<(), End> {
    let [a, b, c, d] = oper.to_le_bytes();
    let [e, f, g, h] = kind.to_le_bytes();
    let [i, j, k, l] = error.to_le_bytes();
    write(ctx, api, erf, &[a, b, c, d, e, f, g, h, i, j, k, l])
}

/// ゲストの `at` へ `bytes` を書く。
///
/// # 契約
/// - 拒む: 書けなければ `End` (Windows で落ちる呼び方)
/// - 後: 書いたバイト @test(sake::guests fdiopen::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも
fn write(ctx: &mut Ctx<'_, '_, Cabinet>, api: &'static str, at: u32, bytes: &[u8]) -> Result<(), End> {
    match ctx.write_or_raise(Va::new(at), bytes)? {
        Ok(()) => Ok(()),
        Err(_) => Err(unsupported(api, CabinetCase::Unwritable)),
    }
}

/// # 契約
/// - 拒む: 引数の語を読めなければ呼んだ位置の access violation
/// - 後: ERF が NULL なら NULL。他は pfnalloc を呼んで [`Step::Allocated`] へ進む @test(sake::guests fdiopen::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Cabinet>, ()) -> Result<Reply, End>)]
fn create(ctx: &mut Ctx<'_, '_, Cabinet>, (): ()) -> Result<Reply, End> {
    let [alloc, free, open, read, write, close, seek, _cpu, erf] = match ctx.stacked()? {
        Ok(words) => words,
        Err(reply) => return Ok(reply),
    };
    if erf == 0 {
        return Ok(Reply::Return(0));
    }
    let fdi = Fdi { alloc, free, open, read, write, close, seek, erf };
    Ok(call(ctx, alloc, vec![Arg::Value(HANDLE_BYTES)], &Step::Allocated(fdi)))
}

/// # 契約
/// - 拒む: 開いていない HFDI なら `End` (Windows で測っていない)
/// - 後: pfnread で 36 バイトを読み [`Step::Read`] へ進む @test(sake::guests fdiopen::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Cabinet>, ()) -> Result<Reply, End>)]
fn is_cabinet(ctx: &mut Ctx<'_, '_, Cabinet>, (): ()) -> Result<Reply, End> {
    const API: &str = "FDIIsCabinet";
    let [handle, file, info] = match ctx.stacked()? {
        Ok(words) => words,
        Err(reply) => return Ok(reply),
    };
    let fdi = *ctx.dll().opened.get(&handle).ok_or(unsupported(API, CabinetCase::UnknownHandle))?;
    let count = sake_num::len32(HEADER).ok_or(state("見出しの大きさ"))?;
    let args = vec![Arg::Value(file), Arg::Block(vec![0; HEADER]), Arg::Value(count)];
    Ok(call(ctx, fdi.read, args, &Step::Read { erf: fdi.erf, info }))
}

/// # 契約
/// - 拒む: 開いていない HFDI なら `End` (Windows で測っていない)
/// - 後: HFDI を忘れ、pfnfree を呼んで [`Step::Freeing`] へ進む @test(sake::guests fdiopen::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Cabinet>, ()) -> Result<Reply, End>)]
fn destroy(ctx: &mut Ctx<'_, '_, Cabinet>, (): ()) -> Result<Reply, End> {
    const API: &str = "FDIDestroy";
    let [handle] = match ctx.stacked()? {
        Ok(words) => words,
        Err(reply) => return Ok(reply),
    };
    if handle == 0 {
        return Ok(Reply::Return(0));
    }
    let fdi = ctx.dll_mut().opened.remove(&handle).ok_or(unsupported(API, CabinetCase::UnknownHandle))?;
    let mut rest = ctx.dll_mut().buffers.remove(&handle).map(|buffers| buffers.owned()).absent_default(Absent::NotFound);
    rest.push(handle);
    Ok(free_next(ctx, fdi.free, rest))
}

/// 置き場を一つ返す。`rest` は空でない。
fn free_next(ctx: &mut Ctx<'_, '_, Cabinet>, free: u32, mut rest: Vec<u32>) -> Reply {
    let at = rest.remove(0);
    call(ctx, free, vec![Arg::Value(at)], &Step::Freeing { free, rest })
}

impl Continues for Cabinet {
    /// # 契約
    /// - 拒む: ERF か FDICABINETINFO に書けなければ `End`
    /// - 後: 呼んだ関数の戻り値から、元の関数の答え @test(sake::guests fdiopen::the_default_host_matches_windows)
    /// - 変える: ctx
    /// - 失敗: 変えうる ctx — 途中まで書いて止まる
    ///
    /// 篩型で絞らない: 答えはゲストの値で、u32 の全ての値をとる
    #[flux_rs::spec(fn(&mut Ctx<Cabinet>, Step, u32, &[Vec<u8>]) -> Result<Reply, End>)]
    fn returned(ctx: &mut Ctx<'_, '_, Self>, next: Step, result: u32, contents: &[Vec<u8>]) -> Result<Reply, End> {
        match next {
            Step::Allocated(fdi) if result == 0 => {
                report(ctx, "FDICreate", fdi.erf, [ALLOC_FAIL, 0, 1])?;
                Ok(Reply::Return(0))
            }
            Step::Allocated(fdi) => {
                report(ctx, "FDICreate", fdi.erf, [0; 3])?;
                ctx.dll_mut().opened.insert(result, fdi);
                Ok(Reply::Return(result))
            }
            Step::Read { erf, info } => {
                const API: &str = "FDIIsCabinet";
                let read = contents.first().filter(|_| sake_num::host_len(result) == HEADER);
                let probed = match read {
                    Some(bytes) => probe(bytes),
                    None => Probe::Foreign,
                };
                match probed {
                    Probe::Foreign => Ok(Reply::Return(0)),
                    Probe::Version(version) => {
                        report(ctx, API, erf, [UNKNOWN_VERSION, u32::from(version), 1])?;
                        Ok(Reply::Return(0))
                    }
                    Probe::Found(header) => {
                        write(ctx, API, info, &header.info())?;
                        Ok(Reply::Return(1))
                    }
                }
            }
            Step::Freeing { free, rest } if !rest.is_empty() => Ok(free_next(ctx, free, rest)),
            Step::Freed | Step::Freeing { .. } => Ok(Reply::Return(1)),
            Step::Copy(copying) => copy::resume(ctx, copying, result),
        }
    }
}
