//! 装置を開き、ファイルを読み、装置の表へ加えて外す。

use kome::IoId;
use sake::end::End;
use sake::run::Speakers;
use sake::win::api::{Dll, unsupported};
use crate::cases::WinmmCase;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::kernel32::file::{Started, Unstarted, whole_bytes};
use sake::win::leaf::Finished;
use sake::win::{Answered, Pending, Reply, Whole, state};
use sake_winmm_core::wave::clip::Clip;
use super::super::Winmm;
use super::super::mci;
use super::super::mcistring::{self, Talk};
use sake_winmm_core::code::Code;
use sake_winmm_core::effect::Effects;
use sake_winmm_core::wave::run;
use sake::win::step::ended;
use sake_winmm_core::words::Order;
use super::super::needs;
use super::*;
use sake_winmm_core::command::WaveCommand;
use sake_winmm_core::wave::run::{Modes, Outcome};

/// WAVE のファイルを読んで、装置を開き始める。
///
/// # 契約
/// - 拒む: 空か開けないファイルは `End`
/// - 後: 無いファイルは MCIERR_FILE_NOT_FOUND ([`refuse`])。他はファイルの読み込みを出してスレッドを止め、[`resumed`] で続ける @test(sake::guests mciwave::the_default_host_matches_windows)
pub fn open(ctx: &mut Ctx<'_, '_, Winmm>, path: &sake::host::HostPath, request: Request) -> Result<Reply, End> {
    match needs::read_movie(ctx, path)? {
        Ok(Started::Reading(io, file)) => {
            ctx.dll_mut().decks.load(io, request);
            Ok(Reply::Block(Pending::Whole { io, file, reader: Whole::Leaf(Dll::Winmm), answer: None }))
        }
        Ok(Started::Missing) => refuse(ctx, &request, Code::FileNotFound),
        Ok(Started::Empty) | Err(Unstarted::NoDirectory | Unstarted::Unopenable | Unstarted::Shared | Unstarted::TooLarge | Unstarted::NoResources) => {
            Err(unsupported(request.api.name, WinmmCase::BrokenWaveFile))
        }
    }
}

/// 開けなかった装置の答え。
///
/// # 契約
/// - 拒む: 答えを書けなければ `End`
/// - 後: 命令の形なら使うはずだった番号を書く。文字の形なら空の答えを書く。最後のエラーは、鳴らすために開いたのでなければ 0。`code` を答える @test(sake::guests mciwave::the_default_host_matches_windows) @test(sake::mciwave mciwave::a_machine_without_speakers_matches_windows)
pub(super) fn refuse(ctx: &mut Ctx<'_, '_, Winmm>, request: &Request, code: Code) -> Result<Reply, End> {
    match request.after {
        After::Number { at } => {
            let id = mci::lowest_free(ctx.dll())?;
            mci::write_number(ctx, request.api.name, at, id)?;
            mci::fail(ctx, code)
        }
        After::Text(talk) | After::Once { talk, .. } => talk.done(ctx, Err(code)),
    }
}

/// WAVE のファイルの読み込みが終端した。中身を読み取って覚え、ファイルを閉じる。
///
/// # 契約
/// - 拒む: 覚えていない読み込み、表に無いファイルは `End`。失敗か取消の終端、読む途中で変わったファイル、WAVE として読めない中身は `Unsupported`
/// - 後: 読み取った中身を覚える。答えは待ちが解けた後の [`resumed`] が決める @test(sake::guests mciwave::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 中身を覚えた後で止まる
#[flux_rs::spec(fn(&mut Ctx<Winmm>, Finished) -> Result<Answered, End>)]
pub fn settled(ctx: &mut Ctx<'_, '_, Winmm>, Finished { io, file, outcome, data }: Finished<'_>) -> Result<Answered, End> {
    let expected = ctx.core().files.length(file).ok_or(state("読んでいる WAVE のファイルが表に無い"))?;
    let load = ctx.dll_mut().decks.load_mut(io).ok_or(state("覚えていない WAVE のファイルの読み込み"))?;
    let broken = unsupported(load.request.api.name, WinmmCase::BrokenWaveFile);
    let clip = match whole_bytes(outcome, expected, data)? {
        Some(bytes) => Clip::parse(bytes),
        None => None,
    };
    load.clip = Some(clip.ok_or(broken)?);
    let (_, core, env) = ctx.parts();
    core.files.finish_reading(file, expected, env.host);
    Ok(Answered { value: 0, error: WinError::SUCCESS })
}

/// ファイルの読み込みの待ちが解けた。装置を開いて、続けることをする。
///
/// # 契約
/// - 拒む: 覚えていない読み込みか、読み取っていない中身は `End`
/// - 後: 音の装置が無ければ MCIERR_WAVE_OUTPUTSUNSUITABLE ([`refuse`])。他は最も小さい空いている番号で装置を開き、番号を答えるか、鳴らし始めて終わりを待つ @test(sake::guests mciwave::the_default_host_matches_windows) @test(sake::mciwave mciwave::a_machine_without_speakers_matches_windows)
pub fn resumed(ctx: &mut Ctx<'_, '_, Winmm>, io: IoId) -> Result<Reply, End> {
    let decks::Load { request, clip } = ctx.dll_mut().decks.take_load(io).ok_or(state("覚えていない WAVE のファイルの読み込み"))?;
    let clip = clip.ok_or(state("読み取っていない WAVE のファイル"))?;
    if ctx.core().speakers == Speakers::None {
        return refuse(ctx, &request, Code::NoWaveOutput);
    }
    let id = install(ctx, request.name, Some(Media { full: request.full, clip }))?;
    match request.after {
        After::Number { at } => {
            mci::write_number(ctx, request.api.name, at, id)?;
            mci::succeed(ctx)
        }
        After::Text(talk) => talk.answer(ctx, &mcistring::Said::Number(id)),
        After::Once { talk, order, wait: true } if matches!(order, Order::Play(_)) => match started(ctx, talk, id, &order)? {
            Ok(()) => wait(ctx, id, Waited::Close(id)),
            Err(code) => Ok(Reply::Return(code.word())),
        },
        After::Once { talk, order, .. } if matches!(order, Order::Play(_)) => {
            deck(ctx, id)?.once = true;
            let word = match started(ctx, talk, id, &order)? {
                Ok(()) => 0,
                Err(code) => code.word(),
            };
            Ok(Reply::Return(word))
        }
        After::Once { talk, order, .. } => {
            let reply = mcistring::device(ctx, talk, id, &order, false, None)?;
            drop_deck(ctx, id)?;
            Ok(reply)
        }
    }
}

/// 一度だけ鳴らすために開いた装置 `id` を、play の命令 `order` で鳴らし始める。
///
/// # 契約
/// - 拒む: play でない命令は内部の不変条件の違反、[`play`] の拒むもの
/// - 後: 入れ物を空にし、鳴らし始める。範囲の誤りなら装置を閉じてその誤り @test(sake::guests mciwave::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 鳴らし始めた後で止まる
#[flux_rs::spec(fn(&mut Ctx<Winmm>, Talk, u32, &Order) -> Result<Result<(), Code>, End>)]
pub(super) fn started(ctx: &mut Ctx<'_, '_, Winmm>, talk: Talk, id: u32, order: &Order) -> Result<Result<(), Code>, End> {
    let Order::Play(reach) = order else { return Err(state("play でない命令で鳴らした")) };
    talk.clear(ctx)?;
    let result = match command(ctx, talk.api(), id, WaveCommand::Play(*reach), Modes::default())? {
        Outcome::Done(result) => result,
        Outcome::Value(_) => return Err(state("play が値を答えた")),
    };
    if result.is_err() {
        drop_deck(ctx, id)?;
    }
    Ok(result)
}

/// 装置を表に足す。
///
/// # 契約
/// - 後: 呼び出し元のスレッドの装置を足した番号 (最も小さい空いている番号) @test(sake::guests mciwave::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, String, Option<Media>) -> Result<u32, End>)]
pub(super) fn install(ctx: &mut Ctx<'_, '_, Winmm>, name: String, media: Option<Media>) -> Result<u32, End> {
    let owner = ctx.thread();
    let id = mci::lowest_free(ctx.dll())?;
    ctx.dll_mut().decks.insert(id, Deck::new(owner, name, media));
    Ok(id)
}

/// ファイルの無い装置を開く (`open waveaudio`)。
///
/// # 契約
/// - 後: 装置を足した番号 @test(sake::guests mciwave::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, String) -> Result<u32, End>)]
pub fn open_empty(ctx: &mut Ctx<'_, '_, Winmm>, name: String) -> Result<u32, End> {
    install(ctx, name, None)
}

/// 番号 `id` の装置を閉じて表から外す。
///
/// # 契約
/// - 拒む: 知らせを積めないか、資源を手放せなければ `End`
/// - 後: 待っていた知らせを中断として届け、終わりを待つスレッドを起こし、装置が無い @test(sake::guests mciwave::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, u32) -> Result<(), End>)]
pub fn drop_deck(ctx: &mut Ctx<'_, '_, Winmm>, id: u32) -> Result<(), End> {
    let now = ctx.now();
    let mut effects = Effects::default();
    run::close(&mut ctx.dll_mut().decks, id, now, &mut effects).map_err(|halt| ended("mciSendCommandA", halt))?;
    apply(ctx, effects)
}
