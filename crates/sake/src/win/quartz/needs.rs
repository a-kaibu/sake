//! quartz が他の DLL とプロセス全体に頼むこと。quartz の処理の関数が自分の状態 ([`super::Quartz`]) と
//! プロセスの核の外へ手を伸ばすのは、ここの関数を通すときだけ (規則 ctx-needs)。

use kome::Deadline;

use crate::end::End;
use crate::host::HostPath;
use crate::win::ctx::Ctx;
use crate::win::kernel32::file::{Started, Unstarted, Writers, read_whole};
use crate::win::kernel32::folders::{Chars, Named, read_path_in};
use crate::win::kernel32::wait::deadline_after;
use crate::win::user32::waited;
use crate::win::Reply;

use super::Quartz;
use super::music::VFW_E_NOT_FOUND;

/// 関数 `api` のワイド文字の名前の引数 `name` を読み、kernel32 の今のディレクトリから記憶域の道筋にする。
///
/// # 契約
/// - 拒む: kernel32 の `read_path_in` の拒む名前なら `End`
/// - 後: 道筋。空の名前は ERROR_PATH_NOT_FOUND、使えない文字は ERROR_INVALID_NAME で VFW_E_NOT_FOUND、読めない名前は呼び出し元のスレッドの access violation の答え @test(sake::guests graphmidi::the_default_host_matches_windows) @test(sake::guests dsalloc::the_japanese_host_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読む途中の kome の失敗
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Quartz>, &str, u32) -> Result<Result<HostPath, Reply>, End>)]
pub(super) fn song_path(ctx: &mut Ctx<'_, '_, Quartz>, api: &'static str, name: u32) -> Result<Result<HostPath, Reply>, End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    match read_path_in(&mut Ctx::new(win, env, at), api, name, Chars::Wide)? {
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

/// 今から `millis` ミリ秒の待ちの期限 (kernel32 の [`deadline_after`])。
///
/// # 契約
/// - 後: kernel32 の `deadline_after` の答え @test(sake::guests graphmidi::the_default_host_matches_windows)
///
/// 篩型で絞らない: ミリ秒はどの値でも (期限を計算するだけ)
#[flux_rs::spec(fn(&Ctx<Quartz>, u32) -> Deadline)]
pub(super) fn deadline(ctx: &Ctx<'_, '_, Quartz>, millis: u32) -> Deadline {
    deadline_after(&ctx.core().periods, ctx.now(), millis)
}

/// 列を覗いた待ちの後始末 (user32 の [`waited::peeked`])。
///
/// # 契約
/// - 拒む: user32 の `peeked` の拒むもの
/// - 後: user32 の `peeked` と同じ @test(sake::guests graphmidi::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — user32 の `peeked` の失敗
pub(super) fn peeked(ctx: &mut Ctx<'_, '_, Quartz>, api: &'static str) -> Result<(), End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    waited::peeked(&mut Ctx::new(win, env, at), api)
}
