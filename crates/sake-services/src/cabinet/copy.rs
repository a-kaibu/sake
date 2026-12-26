//! FDICopy: 手順 (`sake_cabinet_core::copy`) の次の一手を、ゲストの関数の呼び出しとメモリの読み書きにする。
//!
//! Windows 実機 (guest/fdicopy.golden) で測った。NULL の HFDI は何も呼ばずに FALSE (ERF も変えない)。

use sake_cabinet_core::copy::{Act, Call, DECRYPT, Job, Load, NOTE, OPEN_FLAGS, OPEN_MODE, Order, PATH_ROOM, Refusal, Reply as Answer, SCRATCH};
use sake_save::Save;

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::unsupported;
use sake::win::callback::Arg;
use sake::win::ctx::Ctx;
use sake::win::leaf::call;

use super::cases::CabinetCase;
use super::{Cabinet, Step, report, write};

/// FDICopy の呼び出しの途中。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Copying {
    /// HFDI。
    #[save(1)]
    hfdi: u32,
    /// 手順。
    #[save(2)]
    job: Job,
    /// pfnfdin。
    #[save(3)]
    notify: u32,
    /// pfnfdid (無ければ 0)。
    #[save(4)]
    decrypt: u32,
    /// 呼んだ関数が戻ったら読む所。
    #[save(5)]
    loads: Vec<Load>,
}

const API: &str = "FDICopy";

/// ゲストの `at` の文字列。
///
/// # 契約
/// - 拒む: 長さが [`PATH_ROOM`] 以上なら `End`。読めなければ呼んだ位置の access violation の答え
/// - 後: NUL の前のバイト @test(sake::guests fdicopy::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも
fn text(ctx: &mut Ctx<'_, '_, Cabinet>, at: u32) -> Result<Result<Vec<u8>, Reply>, End> {
    let call = ctx.at();
    match abi::read_c_string(ctx.process(), ctx.env(), Va::new(at), PATH_ROOM).or_raise(call)? {
        Ok(Some(text)) => Ok(Ok(text)),
        Ok(None) => Err(unsupported(API, CabinetCase::LongName)),
        Err(raised) => Ok(Err(raised)),
    }
}

/// # 契約
/// - 拒む: 開いていない HFDI、長すぎる名前なら `End` (Windows で測っていない)
/// - 後: 手順の初めの一手 @test(sake::guests fdicopy::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中まで書いて止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Cabinet>, ()) -> Result<Reply, End>)]
pub(super) fn copy(ctx: &mut Ctx<'_, '_, Cabinet>, (): ()) -> Result<Reply, End> {
    let [hfdi, cabinet, path, _flags, notify, decrypt, user] = match ctx.stacked()? {
        Ok(words) => words,
        Err(reply) => return Ok(reply),
    };
    if hfdi == 0 {
        return Ok(Reply::Return(0));
    }
    if !ctx.dll().opened.contains_key(&hfdi) {
        return Err(unsupported(API, CabinetCase::UnknownHandle));
    }
    let mut open = match text(ctx, path)? {
        Ok(text) => text,
        Err(reply) => return Ok(reply),
    };
    match text(ctx, cabinet)? {
        Ok(name) => open.extend(name),
        Err(reply) => return Ok(reply),
    }
    if open.len() >= PATH_ROOM {
        return Err(unsupported(API, CabinetCase::LongName));
    }
    let job = Job::new(Order { block: hfdi, open, path, user, decrypt: decrypt != 0 });
    advance(ctx, Box::new(Copying { hfdi, job, notify, decrypt, loads: Vec::new() }), 0, &[])
}

/// 呼んだ関数が戻った。頼んだ所を読んで次の一手へ。
///
/// # 契約
/// - 拒む: 途中で HFDI を閉じていれば `End`。読めなければ呼んだ位置の access violation の答え
/// - 後: 手順の次の一手 @test(sake::guests fdicopy::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中まで書いて止まる
///
/// 篩型で絞らない: 戻り値はゲストの値で、u32 の全ての値をとる
pub(super) fn resume(ctx: &mut Ctx<'_, '_, Cabinet>, copying: Box<Copying>, result: u32) -> Result<Reply, End> {
    let mut loaded = Vec::with_capacity(copying.loads.len());
    for load in &copying.loads {
        match ctx.read_vec_or_raise(Va::new(load.at), sake_num::host_len(load.len))? {
            Ok(bytes) => loaded.push(bytes),
            Err(reply) => return Ok(reply),
        }
    }
    advance(ctx, copying, result, &loaded)
}

/// 手順を一つ進める。
///
/// # 契約
/// - 拒む: 扱わない書庫と、書けない番地なら `End`
/// - 後: 次の関数を呼ぶか、ERF を書いて終わる @test(sake::guests fdicopy::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中まで書いて止まる
///
/// 篩型で絞らない: 戻り値と読んだバイトはどの値でも
fn advance(ctx: &mut Ctx<'_, '_, Cabinet>, mut copying: Box<Copying>, value: u32, loaded: &[Vec<u8>]) -> Result<Reply, End> {
    let state = ctx.dll_mut();
    let Some(&fdi) = state.opened.get(&copying.hfdi) else {
        return Err(unsupported(API, CabinetCase::UnknownHandle));
    };
    let buffers = state.buffers.entry(copying.hfdi).or_default();
    match copying.job.resume(buffers, Answer { value, loaded }) {
        Act::Call { stores, call: wanted, loads } => {
            for store in stores {
                write(ctx, API, store.at, &store.bytes)?;
            }
            let block = copying.hfdi;
            let (target, args) = match wanted {
                Call::Open => (fdi.open, vec![block.wrapping_add(SCRATCH), OPEN_FLAGS, OPEN_MODE]),
                Call::Read { file, at, len } => (fdi.read, vec![file, at, len]),
                Call::Write { file, at, len } => (fdi.write, vec![file, at, len]),
                Call::Close { file } => (fdi.close, vec![file]),
                Call::Seek { file, offset, origin } => (fdi.seek, vec![file, offset, origin]),
                Call::Alloc { size } => (fdi.alloc, vec![size]),
                Call::Free { at } => (fdi.free, vec![at]),
                Call::Notify { kind } => (copying.notify, vec![kind, block.wrapping_add(NOTE)]),
                Call::Decrypt => (copying.decrypt, vec![block.wrapping_add(DECRYPT)]),
            };
            copying.loads = loads;
            Ok(call(ctx, target, args.into_iter().map(Arg::Value).collect(), &Step::Copy(copying)))
        }
        Act::Done { fault: None } => Ok(Reply::Return(1)),
        Act::Done { fault: Some((fault, version)) } => {
            report(ctx, API, fdi.erf, [fault.code(), version, 1])?;
            Ok(Reply::Return(0))
        }
        Act::Refused(Refusal::Quantum) => Err(unsupported(API, CabinetCase::Quantum)),
        Act::Refused(Refusal::Spanned) => Err(unsupported(API, CabinetCase::Spanned)),
    }
}
