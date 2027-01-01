//! MCI_OPEN の構造体を読んで装置を開く。

use sake_winmm_core::flags::without_wait;
use sake_num::{Absent, OrAbsent};
use sake::end::End;
use sake_winmm_core::mci::MciCase;
use sake::win::api::unsupported;
use crate::cases::WinmmCase;
use sake::win::ctx::Ctx;
use sake_kernel32::folders::Chars;
use sake::win::Reply;
use super::super::Winmm;
use super::super::mciparams;
use sake_winapi::portable::MciParamsAt;
use sake_winmm_core::mciparams::OPEN;
use super::super::mci::{WAVEAUDIO, fail};
use sake_winmm_core::table::{taken, wave_kind};
use sake::win::step::ended;
use super::super::mciwave::{self, After, Request};
use super::super::{mcimovie, needs};
use super::*;

/// MCI_OPEN。
///
/// # 契約
/// - 拒む: 測っていない旗か装置の種類、読めない構造体や名前は `End`
/// - 後: 種類の名前か番号か拡張子が WAVE ならファイルを読んで開き ([`mciwave::open`])、動画なら [`mcimovie::open`]。知らない種類は MCIERR_INVALID_DEVICE_NAME、使っている別名は MCIERR_DUPLICATE_ALIAS @test(sake::guests mcistop::the_default_host_matches_windows) @test(sake::guests mciwave::the_default_host_matches_windows)
pub(super) fn open_command(ctx: &mut Ctx<'_, '_, Winmm>, api: &'static str, chars: Chars, (id, flags, param): (u32, u32, MciParamsAt)) -> Result<Reply, End> {
    let plain = without_wait(flags);
    if id != 0 || plain & OPEN_ELEMENT == 0 || plain & !(OPEN_ELEMENT | OPEN_ALIAS | OPEN_TYPE | OPEN_TYPE_ID) != 0 {
        return Err(unsupported(api, MciCase::UnmeasuredMciFlags));
    }
    let [_, _, kind, element, alias] = mciparams::read::<5>(ctx, api, param, &OPEN)?;
    let at = mciparams::address(param, &OPEN, 1);
    let kind = match (plain & OPEN_TYPE != 0, plain & OPEN_TYPE_ID != 0) {
        (true, true) if kind == sake_winmm_core::wave::status::DEVTYPE_WAVEFORM_AUDIO => Some(WAVEAUDIO.to_owned()),
        (true, false) => match needs::command_text(ctx, api, kind, chars)? {
            Ok(text) => Some(text),
            Err(reply) => return Ok(reply),
        },
        (false, false) => None,
        (true | false, true) => return Err(unsupported(api, MciCase::UnmeasuredMciFlags)),
    };
    if kind.as_deref().is_some_and(|kind| kind.eq_ignore_ascii_case(mcimovie::MPEGVIDEO)) {
        return if chars == Chars::Ansi && flags == OPEN_ELEMENT | OPEN_TYPE { mcimovie::open(ctx, element, at) } else { Err(unsupported(api, WinmmCase::WideMovieCommand)) };
    }
    let file = match needs::command_text(ctx, api, element, chars)? {
        Ok(text) => text,
        Err(reply) => return Ok(reply),
    };
    if let Err(code) = wave_kind(kind.as_deref(), &file).map_err(|halt| ended(api, halt))? {
        ctx.dll_mut().mci.used = true;
        return fail(ctx, code);
    }
    let alias = if plain & OPEN_ALIAS == 0 {
        None
    } else {
        match needs::command_text(ctx, api, alias, chars)? {
            Ok(text) => Some(text),
            Err(reply) => return Ok(reply),
        }
    };
    if let Some(code) = taken(&ctx.dll().decks, alias.as_deref().absent(Absent::Omitted, &file), alias.is_some()) {
        return Ok(Reply::Return(code.word()));
    }
    let (path, full) = needs::wave_file(ctx, api, &file)?;
    mciwave::open(ctx, &path, Request { api: sake::win::leaf::called(crate::TABLES, api)?, name: alias.absent(Absent::Omitted, file), full, after: After::Number { at } })
}
