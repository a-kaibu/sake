//! quartz が他の DLL とプロセス全体に頼むこと。quartz の処理の関数が自分の状態 ([`super::Quartz`]) と
//! プロセスの核の外へ手を伸ばすのは、ここの関数を通すときだけ。

use sake_user32::User;
use kome::{Deadline, ObjectId, ThreadId};
use sake::guest::Va;
use sake::win::args::Hwnd;
use sake_user32::msg::post_to_window;
use sake_user32::seq::Words;

use sake::end::End;
use sake::host::HostPath;
use sake::win::ctx::Ctx;
use sake::win::kernel32::file::{Started, Unstarted, Writers, read_whole};
use sake::win::kernel32::folders::{Chars, Named, read_path_in};
use sake_user32::waited;
use sake::win::Reply;

use super::Quartz;
use super::music::VFW_E_NOT_FOUND;

/// 関数 `api` のワイド文字の名前の引数 `name` を読み、kernel32 の今のディレクトリから記憶域の道筋にする。
///
/// # 契約
/// - 拒む: kernel32 の `read_path_in` の拒む名前なら `End`
/// - 後: 道筋。空の名前は ERROR_PATH_NOT_FOUND、使えない文字は ERROR_INVALID_NAME で VFW_E_NOT_FOUND、読めない名前は呼び出し元のスレッドの access violation の答え @test(sake::guests graphmidi::the_default_host_matches_windows) @test(the_japanese_host_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読む途中の kome の失敗
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Quartz>, &str, u32) -> Result<Result<HostPath, Reply>, End>)]
pub(super) fn song_path(ctx: &mut Ctx<'_, '_, Quartz>, api: &'static str, name: u32) -> Result<Result<HostPath, Reply>, End> {
    match read_path_in(&mut ctx.base(), api, name, Chars::Wide)? {
        Named::Path(path) => Ok(Ok(path)),
        Named::Raise(reply) => Ok(Err(reply)),
        Named::Fail(error) => ctx.fail(error, VFW_E_NOT_FOUND).map(Err),
    }
}

/// 道筋 `path` のファイル全体の読み込みを始める (kernel32 の [`read_whole`])。
///
/// # 契約
/// - 拒む: kernel32 の `read_whole` の拒むものなら `End`
/// - 後: kernel32 の `read_whole` の答え @test(sake::guests graphmidi::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 開いた後で止まる
///
/// 篩型で絞らない: 道筋はどの値でも (記憶域へ渡すだけ)
#[flux_rs::spec(fn(&mut Ctx<Quartz>, &HostPath) -> Result<Result<Started, Unstarted>, End>)]
pub(super) fn read_song(ctx: &mut Ctx<'_, '_, Quartz>, path: &HostPath) -> Result<Result<Started, Unstarted>, End> {
    read_whole(ctx, path, Writers::Allowed)
}

/// 今から `millis` ミリ秒の待ちの期限 (kernel32 の待ちと同じ)。
///
/// # 契約
/// - 後: kernel32 の `deadline_after` の答え @test(sake::guests graphmidi::the_default_host_matches_windows)
///
/// 篩型で絞らない: ミリ秒はどの値でも (期限を計算するだけ)
pub(super) fn deadline(ctx: &Ctx<'_, '_, Quartz>, millis: u32) -> Deadline {
    ctx.core().deadline(ctx.now(), millis)
}

/// 列を覗いた待ちの後始末 (user32 の [`waited::peeked`])。
///
/// # 契約
/// - 拒む: user32 の `peeked` の拒むもの
/// - 後: user32 の `peeked` と同じ @test(sake::guests graphmidi::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — user32 の `peeked` の失敗
pub(super) fn peeked(ctx: &mut Ctx<'_, '_, Quartz>, api: &'static str) -> Result<(), End> {
    waited::peeked(&mut ctx.on::<User>(), api)
}

/// 宛先のウィンドウ `hwnd` の持ち主の列へ、`message` (wparam は 0、lparam は `data`) を積む (user32 の [`post_to_window`])。
///
/// # 契約
/// - 拒む: user32 の `post_to_window` の拒むもの
/// - 後: 無いウィンドウなら何もせず、他は積んだ @test(sake::guests graphevent::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 列を作る途中で止まる
pub(super) fn post(ctx: &mut Ctx<'_, '_, Quartz>, hwnd: u32, message: u32, data: u32) -> Result<(), End> {
    let mut user = ctx.on::<User>();
    let (user, _, env) = user.parts();
    post_to_window(user, env, Hwnd(hwnd), Words { message, wparam: 0, lparam: data })
}

/// 通知の入口 (winmm の通知のスレッドと同じ入口) から始まるスレッドと、それを起こす印を作る。
///
/// # 契約
/// - 拒む: 資源かスレッドを作れなければ `Limit`
/// - 後: 作って走れるスレッドと、立っていない起こす印 @test(sake::guests graphevent::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — スレッドを作る途中で止まる
pub(super) fn spawn_notifier(ctx: &mut Ctx<'_, '_, Quartz>) -> Result<(ThreadId, ObjectId), End> {
    let (win, env) = ctx.whole();
    win.start_service(env, Va::new(sake::win::Windows::wave_service_gate()), 0)
}
