//! ファイルの情報 (kernel32 の `GetFileAttributesExW`・`GetFileInformationByHandle`・`GetFileTime`・`SetFileTime`)。
//!
//! 時刻とファイルの番号は [`crate::svc::stamps`] が実行の間だけ覚える。属性は GetFileAttributes と同じ
//! ([`crate::win::kernel32::folders`])、長さは開いたハンドルの全てで共有する長さ。成功は最後のエラーを変えず、失敗は何も書かない
//! (guest/attrex.golden・guest/fileinfo.golden)。

use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;
use crate::win::{Core, Env};

impl Core {
    /// 今のファイルの時刻 (FILETIME)。
    ///
    /// # 契約
    /// - 後: [`crate::svc::stamps::Stamps::clock`] の、今の時刻 @test(sake::guests filetimes::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &mut Env) -> u64)]
    pub(in crate::win) fn file_time(&mut self, env: &mut Env<'_>) -> u64 {
        self.files.clock(env.kernel.now(), || env.host.wall().utc)
    }
}

/// 今のファイルの時刻 (FILETIME)。
///
/// # 契約
/// - 後: [`Core::file_time`] の答え @test(sake::guests filetimes::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>) -> u64)]
pub fn file_time(ctx: &mut Ctx<'_, '_, Kernel32>) -> u64 {
    let (_, core, env) = ctx.parts();
    core.file_time(env)
}
