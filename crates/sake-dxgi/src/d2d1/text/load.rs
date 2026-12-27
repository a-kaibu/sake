//! 字の並びを描く前に、ゲストの引数と書体のファイルの持ち主を呼んで読む。

use sake_d2d1_core::places::Table;
use sake_d2d1_core::text::file_name;
use crate::d2d1::D2d1;
use crate::d2d1::cases::D2d1Case;
use sake::end::End;
use sake::guest::{Va, host_len};
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::args::ComObject;
use sake::win::callback::Arg;
use sake::win::ctx::Ctx;
use sake::win::ole32::com::guid;
use sake::win::state;
use super::draw::draw;
use super::{API, GET_FILES, GET_FILE_PATH, GET_INDEX, GET_LOADER, GET_REFERENCE_KEY, PATH_BYTES, PATH_ROOM, QUERY_INTERFACE, RELEASE, Run, Step, tuned};

/// 測っていない描き方。
pub(super) fn unmeasured() -> End {
    unsupported(API, D2d1Case::UnmeasuredText)
}

/// 物 `object` の `slot` 番目の方法を引数 `args` で呼び、戻ったら `step` を続ける。
///
/// # 契約
/// - 拒む: 物の表を読めなければ access violation の答え
/// - 後: 引数の先頭に物を足した方法の呼び出し @test(sake::guests d2dtext::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 表を読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D2d1>, u32, u32, Vec<Arg>, Step) -> Result<Reply, End>)]
pub(super) fn asked(ctx: &mut Ctx<'_, '_, D2d1>, object: u32, slot: u32, args: Vec<Arg>, step: Step) -> Result<Reply, End> {
    match ctx.method_at(ComObject(object), slot)? {
        Ok(function) => {
            let args = core::iter::once(Arg::Value(object)).chain(args).collect();
            Ok(sake::win::leaf::call(ctx, function, args, &crate::d2d1::Next::Text(step)))
        }
        Err(raised) => Ok(raised),
    }
}

/// 番地 `base` から並んだ `count` 個の 16 ビットの数。
///
/// # 契約
/// - 拒む: 触れられない番地があれば access violation の答え
/// - 後: 並びの順の数 @test(sake::guests d2dtext::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D2d1>, u32, u32) -> Result<Result<Vec<u16>, Reply>, End>)]
pub(super) fn shorts(ctx: &mut Ctx<'_, '_, D2d1>, base: u32, count: u32) -> Result<Result<Vec<u16>, Reply>, End> {
    let mut read = Vec::new();
    for at in 0..count {
        match ctx.read_or_raise::<u16>(Va::new(Table { base, stride: 2 }.at(at)))? {
            Ok(value) => read.push(value),
            Err(raised) => return Ok(Err(raised)),
        }
    }
    Ok(Ok(read))
}

/// 番地 `base` から並んだ `count` 語。
///
/// # 契約
/// - 拒む: 触れられない番地があれば access violation の答え
/// - 後: 並びの順の語 @test(sake::guests d2dtext::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D2d1>, u32, u32) -> Result<Result<Vec<u32>, Reply>, End>)]
pub(super) fn words(ctx: &mut Ctx<'_, '_, D2d1>, base: u32, count: u32) -> Result<Result<Vec<u32>, Reply>, End> {
    let mut read = Vec::new();
    for at in 0..count {
        match ctx.read_or_raise::<u32>(Va::new(Table { base, stride: 4 }.at(at)))? {
            Ok(value) => read.push(value),
            Err(raised) => return Ok(Err(raised)),
        }
    }
    Ok(Ok(read))
}

/// 書体かファイルの方法が渡した場所の `at` 番目の語。
fn word(contents: &[Vec<u8>], at: usize) -> Result<u32, End> {
    contents.get(at).and_then(|bytes| bytes.first_chunk()).map(|word| u32::from_le_bytes(*word)).ok_or(state("DirectWrite の方法に渡した場所"))
}

/// HRESULT が失敗か。失敗した書体は測っていない。
const fn done(result: u32) -> Result<(), ()> {
    if result & 0x8000_0000 == 0 { Ok(()) } else { Err(()) }
}

/// 書体とファイルの方法が戻った後の続き。
///
/// # 契約
/// - 拒む: 方法が失敗するか、模した形の書体か、手元のファイルでない書体なら `End`
/// - 後: 次の呼び出しか、描く命令 @test(sake::guests d2dtext::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, Step, u32, &[Vec<u8>]) -> Result<Reply, End>)]
pub(in crate::d2d1) fn returned(ctx: &mut Ctx<'_, '_, D2d1>, step: Step, result: u32, contents: &[Vec<u8>]) -> Result<Reply, End> {
    match step {
        Step::Tuned(mut run) => {
            run.read.push(result);
            tuned(ctx, run)
        }
        Step::Simulated(run) => {
            if result != 0 {
                return Err(unmeasured());
            }
            let face = run.face;
            asked(ctx, face, GET_FILES, vec![Arg::Block(1_u32.to_le_bytes().to_vec()), Arg::Block(vec![0; 4])], Step::Filed(run))
        }
        Step::Filed(run) => {
            done(result).map_err(|()| unmeasured())?;
            let file = word(contents, 1)?;
            asked(ctx, file, GET_REFERENCE_KEY, vec![Arg::Block(vec![0; 4]), Arg::Block(vec![0; 4])], Step::Keyed { run, file })
        }
        Step::Keyed { run, file } => {
            done(result).map_err(|()| unmeasured())?;
            let key = [word(contents, 0)?, word(contents, 1)?];
            asked(ctx, file, GET_LOADER, vec![Arg::Block(vec![0; 4])], Step::Loaded { run, file, key })
        }
        Step::Loaded { run, file, key } => {
            done(result).map_err(|()| unmeasured())?;
            let loader = word(contents, 0)?;
            let local = guid(0xB2D9F3EC_C9FE_4A11_A2EC_D86208F7C0A2);
            asked(ctx, loader, QUERY_INTERFACE, vec![Arg::Block(local.to_vec()), Arg::Block(vec![0; 4])], Step::Queried { run, file, key, loader })
        }
        Step::Queried { run, file, key: [key, size], loader } => {
            done(result).map_err(|()| unmeasured())?;
            let local = word(contents, 1)?;
            let room = Arg::Block(vec![0; host_len(PATH_BYTES)]);
            asked(ctx, local, GET_FILE_PATH, vec![Arg::Value(key), Arg::Value(size), room, Arg::Value(PATH_ROOM)], Step::Pathed { run, held: vec![file, loader, local] })
        }
        Step::Pathed { run, held } => {
            done(result).map_err(|()| unmeasured())?;
            let name = contents.first().map(|bytes| file_name(bytes)).ok_or(unmeasured())?;
            released(ctx, run, held, name)
        }
        Step::Releasing { run, held, name } => released(ctx, run, held, name),
        Step::Indexed { run, name } => draw(ctx, &run, &name, host_len(result)),
    }
}

/// 尋ねるのに使った物を後ろから返し、返し終えたら面の番号を聞く。
///
/// # 契約
/// - 拒む: [`asked`] の拒むもの
/// - 後: 次の呼び出し @test(sake::guests d2dtext::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 表を読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D2d1>, Run, Vec<u32>, Vec<u16>) -> Result<Reply, End>)]
fn released(ctx: &mut Ctx<'_, '_, D2d1>, run: Run, mut held: Vec<u32>, name: Vec<u16>) -> Result<Reply, End> {
    if let Some(object) = held.pop() {
        asked(ctx, object, RELEASE, Vec::new(), Step::Releasing { run, held, name })
    } else {
        let face = run.face;
        asked(ctx, face, GET_INDEX, Vec::new(), Step::Indexed { run, name })
    }
}
