//! 読んだ命令を装置へ渡して答える。

use sake_num::{Absent, OrAbsent};
use sake::end::End;
use sake_winmm_core::mci::MciCase;
use sake::win::api::unsupported;
use crate::cases::WinmmCase;
use sake::win::ctx::Ctx;
use sake::win::args::Hwnd;
use sake::win::Reply;
use super::super::Winmm;
use super::super::mci::{WAVEAUDIO, fail, play};
use sake_winmm_core::table::{taken, wave_kind};
use sake::win::step::ended;
use sake_winmm_core::code::Code;
use super::super::mciwave::{self, After, Request};
use sake_winmm_core::words::{Opening, Order};
use super::super::needs;
use super::*;

/// `close all`。
///
/// # 契約
/// - 拒む: 装置を閉じられなければ `End`
/// - 後: `ids` の装置を閉じて 0。最後のエラーは、閉じた装置があれば 0、無ければ変えない @test(sake::guests mciwave::the_default_host_matches_windows) @test(sake::mciwave mciwave::a_machine_without_speakers_matches_windows)
pub(super) fn close_all(ctx: &mut Ctx<'_, '_, Winmm>, talk: Talk, ids: Vec<u32>) -> Result<Reply, End> {
    if ids.is_empty() {
        talk.clear(ctx)?;
        return Ok(Reply::Return(0));
    }
    for id in ids {
        mciwave::drop_deck(ctx, id)?;
    }
    talk.done(ctx, Ok(()))
}

/// WAVE のファイルの名前への命令: 開いて命令をして閉じる (最後のエラーは変えない)。
///
/// # 契約
/// - 拒む: 扱わないファイルの名前は `End`
/// - 後: [`mciwave::open`] の答え @test(sake::guests mciwave::the_default_host_matches_windows)
pub(super) fn auto_open(ctx: &mut Ctx<'_, '_, Winmm>, talk: Talk, name: String, order: Order, wait: bool) -> Result<Reply, End> {
    let (path, full) = needs::wave_file(ctx, talk.api.name, &name)?;
    mciwave::open(ctx, &path, Request { api: talk.api, name, full, after: After::Once { talk: Talk { silent: true, ..talk }, order, wait } })
}

/// 開いていない別名への命令の答え。
///
/// # 契約
/// - 拒む: 書けない答えの入れ物は `Unsupported`
/// - 後: 入れ物を空にして MCIERR_INVALID_DEVICE_NAME。プロセスで初めてのものだけが最後のエラーを 0 にする @test(sake::guests mcistring::the_default_host_matches_windows) @test(sake::guests mciwave::the_default_host_matches_windows)
pub(super) fn miss(ctx: &mut Ctx<'_, '_, Winmm>, talk: Talk) -> Result<Reply, End> {
    talk.clear(ctx)?;
    if std::mem::replace(&mut ctx.dll_mut().mci.missed, true) {
        return Ok(Reply::Return(Code::InvalidDeviceName.word()));
    }
    fail(ctx, Code::InvalidDeviceName)
}

/// 文字列の open。
///
/// # 契約
/// - 拒む: WAVE でない種類か拡張子、開けないファイルは `Unsupported`
/// - 後: 使っている別名は MCIERR_DUPLICATE_ALIAS (最後のエラーを変えない)、知らない種類は MCIERR_INVALID_DEVICE_NAME。waveaudio だけならファイルの無い装置を開き、他はファイルを読んで開く ([`mciwave::open`])。答えは番号の文字 @test(sake::guests mciwave::the_default_host_matches_windows)
pub(super) fn open_text(ctx: &mut Ctx<'_, '_, Winmm>, talk: Talk, file: String, Opening { kind, alias }: Opening) -> Result<Reply, End> {
    if let Some(code) = taken(&ctx.dll().decks, alias.as_deref().absent(Absent::Omitted, &file), alias.is_some()) {
        return talk.reject(ctx, code);
    }
    if kind.is_none() && file.eq_ignore_ascii_case(WAVEAUDIO) {
        let id = mciwave::open_empty(ctx, alias.absent(Absent::Omitted, file))?;
        return talk.answer(ctx, &Said::Number(id));
    }
    if let Err(code) = wave_kind(kind.as_deref(), &file).map_err(|halt| ended(talk.api.name, halt))? {
        return talk.done(ctx, Err(code));
    }
    let (path, full) = needs::wave_file(ctx, talk.api.name, &file)?;
    mciwave::open(ctx, &path, Request { api: talk.api, name: alias.absent(Absent::Omitted, file), full, after: After::Text(talk) })
}

/// 開いている WAVE の装置 `id` への文字列の命令。`notify` は知らせを求めたウィンドウ。
///
/// # 契約
/// - 前: 知らせは再生と停止の命令だけ ([`route`](sake_winmm_core::route::route) が他を拒む) @caller
/// - 拒む: 各々の命令の拒むものは `End`
/// - 後: 命令をして、答えの文字を書き、最後のエラーは [`Talk::settle`] のとおり @test(sake::guests mciwave::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, Talk, u32, &Order, bool, Option<Hwnd>) -> Result<Reply, End>)]
pub fn device(ctx: &mut Ctx<'_, '_, Winmm>, talk: Talk, id: u32, order: &Order, wait: bool, notify: Option<Hwnd>) -> Result<Reply, End> {
    let result = match order {
        Order::Play(reach) => {
            let started = play(ctx, talk.api.name, id, *reach, notify, wait)?;
            if started.is_ok() && wait {
                talk.clear(ctx)?;
                return mciwave::wait_for_end(ctx, id);
            }
            started
        }
        Order::Stop => Ok(mciwave::stop(ctx, id, notify)?),
        Order::Pause => mciwave::pause(ctx, id)?,
        Order::Resume => mciwave::resume(ctx, id)?,
        Order::Seek(goal) => mciwave::seek(ctx, id, *goal)?,
        Order::SetUnit(unit) => Ok(mciwave::set_unit(ctx, id, *unit)?),
        Order::Close => Ok(mciwave::drop_deck(ctx, id)?),
        Order::Status(item, track) => {
            return match mciwave::status(ctx, talk.api.name, id, *item, *track)? {
                Ok(value) => {
                    let said = status_answer(ctx.dll().decks.unit(id), Reading { item: *item, value });
                    talk.answer(ctx, &said)
                }
                Err(code) => talk.done(ctx, Err(code)),
            };
        }
        Order::Capability(item) => {
            let value = sake_winmm_core::wave::status::capability(*item).ok_or(unsupported(talk.api.name, MciCase::UnmeasuredMciWord))?;
            return talk.answer(ctx, &Said::Word(if *item == CAPABILITY_TYPE { WAVEAUDIO } else { truth(value) }));
        }
        Order::Product => return talk.answer(ctx, &Said::Product),
        Order::File => {
            let full = ctx.dll().decks.file(id).ok_or(unsupported(talk.api.name, WinmmCase::EmptyWaveDevice))?;
            return talk.answer(ctx, &Said::File(full));
        }
        Order::Open(_) => return Err(sake::win::state("open が開いた装置へ届いた")),
    };
    talk.done(ctx, result)
}
