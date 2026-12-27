//! ファイルの情報 (kernel32 の `GetFileAttributesExW`・`GetFileInformationByHandle`・`GetFileTime`・`SetFileTime`)。
//!
//! 時刻とファイルの番号は [`crate::svc::stamps`] が実行の間だけ覚える。属性は GetFileAttributes と同じ
//! ([`crate::win::kernel32::folders`])、長さは開いたハンドルの全てで共有する長さ。成功は最後のエラーを変えず、失敗は何も書かない
//! (guest/attrex.golden・guest/fileinfo.golden)。

use crate::svc::stamps::Wish;
use crate::win::cases::Kernel32Case;
use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;
use crate::win::{Core, Env};

impl Core {
    /// 今のファイルの時刻 (FILETIME)。
    ///
    /// # 契約
    /// - 後: [`crate::svc::stamps::Stamps::clock`] の、今の時刻 @test(sake::guests filetimes::the_default_host_matches_windows)
    /// - 変える: self.files, env
    ///
    /// 篩型で絞らない: 時刻はどの値でも (足すだけ)
    #[flux_rs::spec(fn(&mut Self, &mut Env) -> u64)]
    pub(in crate::win) fn file_time(&mut self, env: &mut Env<'_>) -> u64 {
        self.files.clock(env.kernel.now(), || env.host.wall().utc)
    }
}

/// 今のファイルの時刻 (FILETIME)。
///
/// # 契約
/// - 後: [`Core::file_time`] の答え @test(sake::guests filetimes::the_default_host_matches_windows)
/// - 変える: ctx
///
/// 篩型で絞らない: 時刻はどの値でも (足すだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>) -> u64)]
pub fn file_time(ctx: &mut Ctx<'_, '_, Kernel32>) -> u64 {
    let (_, core, env) = ctx.parts();
    core.file_time(env)
}

/// SetFileTime に渡した時刻 `time` の求め。
///
/// # 契約
/// - 拒む: 全てのビットが立つ値を除く負の値 (Windows で測っていない) は `UnmeasuredFileTime`
/// - 後: 0 は何もしない、全てのビットが立つ値は動かさない、他はその時刻にする @kani(file_time_wishes) @test(sake::guests timekeep::the_default_host_matches_windows)
///
/// 篩型で絞らない: 時刻はどの値でも (分けるだけ)
#[flux_rs::spec(fn(u64) -> Result<Wish, Kernel32Case>)]
pub const fn wish(time: u64) -> Result<Wish, Kernel32Case> {
    match time {
        0 => Ok(Wish::Leave),
        u64::MAX => Ok(Wish::Pin),
        _ if time >> 63 != 0 => Err(Kernel32Case::UnmeasuredFileTime),
        _ => Ok(Wish::Set(time)),
    }
}

#[cfg(kani)]
mod proofs;

