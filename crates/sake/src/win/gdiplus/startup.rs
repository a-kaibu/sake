//! GDI+ の起動と終わり (`GdiplusStartup`・`GdiplusShutdown`)。
//!
//! 全て Windows 実機 (guest/gdipstart.golden) で測った: 起動は数を一つ増やし、終了は印が 0 でも一つ減らす。数が 0 のときの起動だけが
//! 最後のエラーを 0 にする (0 に戻った後の起動も同じ)。他の起動と終了は最後のエラーを変えない。起動できる版は 1・2・3。出力の構造は、
//! 裏のスレッドを GDI+ に作らせる起動では書かない。失敗は状態の番号を返すだけで、印も最後のエラーも変えない。
//!
//! 印の値そのものは Windows で決まらない。測ったのは 0 でないことと、起動ごとに違うことなので、[`FIRST_TOKEN`] から順に振る。

#[cfg(kani)]
mod proofs;

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::api::{Api, api, unsupported};
use crate::win::cases::GdiplusCase;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::gdiplus::Gdiplus;

/// 起動と終わりの関数。
pub static APIS: [Api; 2] = [
    api!(Gdiplus, "GdiplusStartup", gdiplus_startup),
    api!(Gdiplus, "GdiplusShutdown", gdiplus_shutdown),
];

/// 初めの起動に渡す印。
const FIRST_TOKEN: u32 = 0x0001_0001;

/// GDI+ の関数の戻り値 (`Status`)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Status {
    /// Ok。
    Ok,
    /// InvalidParameter。
    InvalidParameter,
    /// UnsupportedGdiplusVersion。
    UnsupportedVersion,
}

impl Status {
    /// ゲストに返す番号。
    ///
    /// # 契約
    /// - 後: Ok は 0、InvalidParameter は 2、UnsupportedGdiplusVersion は 17 @test(sake::guests gdipstart::the_default_host_matches_windows)
    #[flux_rs::spec(fn(Status) -> u32{v: v <= 17})]
    const fn code(self) -> u32 {
        match self {
            Status::Ok => 0,
            Status::InvalidParameter => 2,
            Status::UnsupportedVersion => 17,
        }
    }
}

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
///
/// 篩型で絞らない: ゲストの構造の欄はどの値でも (比べるだけ)
#[flux_rs::spec(fn(Input, bool) -> Result<Status, GdiplusCase>)]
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

/// `made` 個の印を渡した後で、次に渡す印。
///
/// # 契約
/// - 拒む: 番号が 32 ビットを超えれば `None`
/// - 後: [`FIRST_TOKEN`] に `made` を足した番号で、0 にならず、`made` ごとに違う @kani(gdiplus_tokens_differ)
///
/// 篩型で絞らない: 数はどの値でも (足すだけ)
#[flux_rs::spec(fn(u32) -> Option<u32>)]
const fn next_token(made: u32) -> Option<u32> {
    FIRST_TOKEN.checked_add(made)
}

/// `GdiplusStartup(印の出力先, 起動の構造, 出力の構造)`。
///
/// # 契約
/// - 拒む: [`admit`] の拒むもの、NULL の印の出力先、スレッドの始まりを知らせる関数があるプロセス、印の番号が尽きたとき、kome の失敗なら `End`
/// - 後: 起動の構造が NULL なら InvalidParameter、他は [`admit`] の状態。起動すれば印を書いて数を一つ増やし Ok を返す。数が 0 のときの起動だけが最後のエラーを 0 にする。読み書きできなければ access violation @test(sake::guests gdipstart::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 印を書いた後で最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (Va, Va, Va)) -> Result<Reply, End>)]
fn gdiplus_startup(ctx: &mut Ctx<'_, '_, Gdiplus>, (token, input, output): (Va, Va, Va)) -> Result<Reply, End> {
    const API: &str = "GdiplusStartup";
    if input.get() == 0 {
        return Ok(Reply::Return(Status::InvalidParameter.code()));
    }
    let [version, callback, suppress_thread, _] = match ctx.read_or_raise::<[u32; 4]>(input)? {
        Ok(input) => input,
        Err(reply) => return Ok(reply),
    };
    if token.get() == 0 {
        return Err(unsupported(API, GdiplusCase::NullToken));
    }
    let status = admit(Input { version, callback, suppress_thread: suppress_thread != 0 }, output.get() != 0).map_err(|case| unsupported(API, case))?;
    if status != Status::Ok {
        return Ok(Reply::Return(status.code()));
    }
    if super::needs::threads_are_watched(ctx)? {
        return Err(unsupported(API, GdiplusCase::WatchedThreads));
    }
    let made = ctx.dll().made;
    let running = ctx.dll().running;
    let (Some(given), Some(next), Some(more)) = (next_token(made), made.checked_add(1), running.checked_add(1)) else { return Err(unsupported(API, GdiplusCase::TokensRunOut)) };
    if let Err(reply) = ctx.write_or_raise(token, &given.to_le_bytes())? {
        return Ok(reply);
    }
    let state = ctx.dll_mut();
    state.made = next;
    state.running = more;
    state.tokens.insert(given);
    if running == 0 {
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    Ok(Reply::Return(Status::Ok.code()))
}

/// `GdiplusShutdown(印)`。
///
/// # 契約
/// - 拒む: 起動していないか、起動で渡していない (もう終えた) 0 でない印なら `End`
/// - 後: 起動の数を一つ減らす (印が 0 でも)。最後のエラーは変えない @test(sake::guests gdipstart::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (u32,)) -> Result<Reply, End>)]
fn gdiplus_shutdown(ctx: &mut Ctx<'_, '_, Gdiplus>, (token,): (u32,)) -> Result<Reply, End> {
    const API: &str = "GdiplusShutdown";
    let Some(fewer) = ctx.dll().running.checked_sub(1) else { return Err(unsupported(API, GdiplusCase::NotRunning)) };
    if token != 0 && !ctx.dll().tokens.contains(&token) {
        return Err(unsupported(API, GdiplusCase::UnknownToken));
    }
    let state = ctx.dll_mut();
    state.tokens.remove(&token);
    state.running = fewer;
    Ok(Reply::Return(0))
}
