//! GDI+ の起動と終わり (`GdiplusStartup`・`GdiplusShutdown`)。
//!
//! 全て Windows 実機 (guest/gdipstart.golden) で測った: 起動は数を一つ増やし、終了は印が 0 でも一つ減らす。数が 0 のときの起動だけが
//! 最後のエラーを 0 にする (0 に戻った後の起動も同じ)。他の起動と終了は最後のエラーを変えない。起動できる版は 1・2・3。出力の構造は、
//! 裏のスレッドを GDI+ に作らせる起動では書かない。失敗は状態の番号を返すだけで、印も最後のエラーも変えない。
//!
//! 印の値そのものは Windows で決まらない。測ったのは 0 でないことと、起動ごとに違うことなので、[`sake_gdiplus_rules::numbering::FIRST_TOKEN`] から順に振る。

#[cfg(kani)]
mod proofs;

use sake::end::End;
use sake::win::Reply;
use sake::win::api::{Api, api, unsupported};
use sake::win::portable::{ByteSize, GdiplusInputAt, GdiplusOutputAt, WordOut};
use crate::cases::GdiplusCase;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use crate::Gdiplus;
use crate::block;
use sake_gdiplus_rules::numbering::next_token;
use crate::status::{Answer, Status};
use sake::win::word::Word;

/// 起動と終わりの関数。
pub static APIS: [Api; 2] = [
    api!(Gdiplus, "GdiplusStartup", portable gdiplus_startup),
    api!(Gdiplus, "GdiplusShutdown", portable gdiplus_shutdown),
];

/// GdiplusStartupInput。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Input {
    /// GdiplusVersion。
    version: u32,
    /// DebugEventCallback の番地 (0 は無い)。
    callback: u32,
    /// SuppressBackgroundThread。
    suppress_thread: bool,
}

/// 起動の構造から決まる、起動してよいか (`Ok`) か返す失敗の状態。
///
/// # 契約
/// - 拒む: 呼び戻しは `DebugCallback`、裏のスレッドを作らせない起動は、版 1 で出力の構造が無いときの他は `OwnThread`、起動できない版で呼び戻しか裏のスレッドの抑えがあれば `UnmeasuredVersion`
/// - 後: 版 1・2・3 は起動してよく、他の版は UnsupportedGdiplusVersion。版 1 で裏のスレッドを作らせず出力の構造も無ければ InvalidParameter @kani(gdiplus_admission)
const fn admit(input: Input, output: bool) -> Result<Status, GdiplusCase> {
    match (input.version, input.callback, input.suppress_thread, output) {
        (1..=3, 0, false, _) => Ok(Status::Ok),
        (1, 0, true, false) => Ok(Status::InvalidParameter),
        (1..=3, 0, true, _) => Err(GdiplusCase::OwnThread),
        (1..=3, _, _, _) => Err(GdiplusCase::DebugCallback),
        (_, 0, false, _) => Ok(Status::UnsupportedVersion),
        (_, _, _, _) => Err(GdiplusCase::UnmeasuredVersion),
    }
}

/// 起動の構造を幅の形で読む。DebugEventCallback は有るか無いかだけを見る。
fn read_input(ctx: &mut Ctx<'_, '_, Gdiplus>, input: GdiplusInputAt) -> Result<Result<Input, Reply>, End> {
    Ok(match input.width() {
        Word::Narrow => ctx.read_or_raise::<[u32; 4]>(input.at())?.map(|[version, callback, suppress_thread, _]| Input { version, callback, suppress_thread: suppress_thread != 0 }),
        Word::Wide => ctx.read_or_raise::<[u32; 6]>(input.at())?.map(|[version, _, low, high, suppress_thread, _]| Input { version, callback: u32::from(low != 0 || high != 0), suppress_thread: suppress_thread != 0 }),
    })
}

/// `GdiplusStartup(印の出力先, 起動の構造, 出力の構造)`。
///
/// # 契約
/// - 拒む: [`admit`] の拒むもの、NULL の印の出力先、スレッドの始まりを知らせる関数があるプロセス、印の番号が尽きたとき、kome の失敗なら `End`
/// - 後: 起動の構造が NULL なら InvalidParameter、他は [`admit`] の状態。起動すれば印を書いて数を一つ増やし Ok を返す。数が 0 のときの起動だけが最後のエラーを 0 にする。読み書きできなければ access violation @test(sake::guests gdipstart::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (WordOut, GdiplusInputAt, GdiplusOutputAt)) -> Result<Reply, End>)]
fn gdiplus_startup(ctx: &mut Ctx<'_, '_, Gdiplus>, (token, input, output): (WordOut, GdiplusInputAt, GdiplusOutputAt)) -> Result<Reply, End> {
    const API: &str = "GdiplusStartup";
    if input.at().get() == 0 {
        return Ok(Status::InvalidParameter.reply());
    }
    let Input { version, callback, suppress_thread } = match read_input(ctx, input)? {
        Ok(input) => input,
        Err(reply) => return Ok(reply),
    };
    if token.at().get() == 0 {
        return Err(unsupported(API, GdiplusCase::NullToken));
    }
    let status = admit(Input { version, callback, suppress_thread }, output.at().get() != 0).map_err(|case| unsupported(API, case))?;
    if status != Status::Ok {
        return Ok(status.reply());
    }
    if super::needs::threads_are_watched(ctx)? {
        return Err(unsupported(API, GdiplusCase::WatchedThreads));
    }
    let made = ctx.dll().made;
    let running = ctx.dll().running;
    let (Some(given), Some(next), Some(more)) = (next_token(made), made.checked_add(1), running.checked_add(1)) else { return Err(unsupported(API, GdiplusCase::TokensRunOut)) };
    if let Err(reply) = ctx.write_or_raise(token.at(), &token.encoded(given))? {
        return Ok(reply);
    }
    let state = ctx.dll_mut();
    state.made = next;
    state.running = more;
    state.tokens.insert(given);
    if running == 0 {
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    Ok(Status::Ok.reply())
}

/// `GdiplusShutdown(印)`。
///
/// # 契約
/// - 拒む: 起動していないか、起動で渡していない (もう終えた) 0 でない印なら `End`、[`block::free_all`] の拒むもの
/// - 後: 起動の数を一つ減らし (印が 0 でも)、0 になれば渡した物とブロックを全て消し、滑らかさの既定を忘れる。最後のエラーは変えない @test(sake::guests gdipstart::the_default_host_matches_windows) @test(sake::guests gdipauto::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (ByteSize,)) -> Result<Reply, End>)]
fn gdiplus_shutdown(ctx: &mut Ctx<'_, '_, Gdiplus>, (token,): (ByteSize,)) -> Result<Reply, End> {
    const API: &str = "GdiplusShutdown";
    let Some(fewer) = ctx.dll().running.checked_sub(1) else { return Err(unsupported(API, GdiplusCase::NotRunning)) };
    if token.0 != 0 && !ctx.dll().tokens.contains(&token.0) {
        return Err(unsupported(API, GdiplusCase::UnknownToken));
    }
    if fewer == 0 {
        block::free_all(ctx)?;
    }
    let state = ctx.dll_mut();
    state.tokens.remove(&token.0);
    state.running = fewer;
    if fewer == 0 {
        state.objects.clear();
        state.sheets.held.clear();
        state.system_hint = None;
    }
    Ok(Status::Ok.reply())
}
