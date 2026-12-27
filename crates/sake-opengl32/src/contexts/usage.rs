//! どのスレッドがどの文脈を今のものにしているか。

use kome::ThreadId;
use sake_gl::held::ContextHandle;
use sake_gl::surface::Usage;
use crate::Opengl32;

impl Opengl32 {
    /// 文脈 `context` を今のものにしているスレッド。
    ///
    /// # 契約
    /// - 拒む: どのスレッドの今の文脈でもなければ `None`
    /// - 後: 今のものにしているただ一つのスレッド @test(sake::guests wglctx::the_default_host_matches_windows)
    pub(super) fn user_of(&self, context: ContextHandle) -> Option<ThreadId> {
        self.current.iter().find(|(_, current)| current.context == context).map(|(thread, _)| *thread)
    }

    /// スレッド `thread` から見た、文脈 `context` の使われ方。
    ///
    /// # 契約
    /// - 後: 今のものにしているスレッドが無いか、`thread` か、他か @test(sake::guests wglctx::the_default_host_matches_windows)
    pub(super) fn usage(&self, thread: ThreadId, context: ContextHandle) -> Usage {
        match self.user_of(context) {
            None => Usage::Free,
            Some(user) if user == thread => Usage::Here,
            Some(_) => Usage::Elsewhere,
        }
    }

    /// 文脈 `context` があれば、スレッド `thread` から見た使われ方。
    ///
    /// # 契約
    /// - 拒む: 文脈でないハンドルは `None`
    /// - 後: [`Opengl32::usage`] の答え @test(sake::guests wglctx::the_default_host_matches_windows)
    pub(super) fn known_usage(&self, thread: ThreadId, context: ContextHandle) -> Option<Usage> {
        self.contexts.contains_key(&context).then(|| self.usage(thread, context))
    }

    /// スレッドが終わった: 今の文脈を外す。
    ///
    /// # 契約
    /// - 後: `thread` の今の文脈は無い。文脈は残る @test(sake::guests wglctx::the_default_host_matches_windows)
    pub(crate) fn thread_exited(&mut self, thread: ThreadId) {
        self.current.remove(&thread);
    }

    /// スレッド `thread` に今の文脈があるか。
    ///
    /// # 契約
    /// - 後: あれば真 @test(sake::guests glstate::the_default_host_matches_windows)
    pub(crate) fn is_current(&self, thread: ThreadId) -> bool {
        self.current.contains_key(&thread)
    }
}
