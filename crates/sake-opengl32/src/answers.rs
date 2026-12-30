//! [`sake_gl::surface`] の答えを Windows の値にする所。

use sake::end::End;
use sake::win::Reply;
use sake_gl::driver::calls::win_error;
use sake::win::ctx::{Ctx, SetsLastError};

pub(crate) use sake_gl::surface::{Aim, Answer, Seen, Target};

/// 答えを呼び出したスレッドに返す。
pub(crate) trait Respond {
    /// 答えを呼び出したスレッドの最後のエラーと関数の値にする。
    ///
    /// # 契約
    /// - 拒む: 最後のエラーを書けなければ `End`
    /// - 後: エラーがあれば最後のエラーにし、値を返す @test(sake::guests pixopen::the_default_host_matches_windows)
    fn reply<D: SetsLastError>(self, ctx: &mut Ctx<'_, '_, D>) -> Result<Reply, End>;
}

impl Respond for Answer {
    fn reply<D: SetsLastError>(self, ctx: &mut Ctx<'_, '_, D>) -> Result<Reply, End> {
        match self.error {
            Some(refused) => ctx.fail(win_error(refused), self.value),
            None => Ok(Reply::Return(self.value)),
        }
    }
}
