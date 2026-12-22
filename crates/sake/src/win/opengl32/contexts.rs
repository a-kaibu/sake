//! 描画の文脈 (wglCreateContext など) と、スレッドごとの今の文脈。全て Windows 実機 (guest/wglctx.golden) で測った。

use kome::{Resource, ThreadId};
use sake_gl::context::Context;
use sake_gl::enable::Mask;
use sake_gl::format::Number;

use crate::end::End;
use crate::win::api::{Api, api, unsupported};
use crate::win::cases::Opengl32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::gdi32::Hgdi;
use crate::win::Reply;

use super::formats::{Aim, Answer, Target};
use super::{INVALID_PIXEL_FORMAT, Opengl32, needs};

/// 文脈の関数。
pub static APIS: [Api; 7] = [
    api!(Opengl32, "wglCopyContext", wgl_copy_context),
    api!(Opengl32, "wglCreateContext", wgl_create_context),
    api!(Opengl32, "wglDeleteContext", wgl_delete_context),
    api!(Opengl32, "wglGetCurrentContext", wgl_get_current_context),
    api!(Opengl32, "wglGetCurrentDC", wgl_get_current_dc),
    api!(Opengl32, "wglMakeCurrent", wgl_make_current),
    api!(Opengl32, "wglShareLists", wgl_share_lists),
];

/// 別のスレッドが使っている (ERROR_BUSY)。
const BUSY: WinError = WinError::code::<170>();
/// 消した DC を今のものにした (ERROR_TRANSFORM_NOT_SUPPORTED)。
const ENDED_DC: WinError = WinError::code::<2004>();
/// 最初の文脈のハンドル。
pub(super) const FIRST_CONTEXT: u32 = 0x0001_0000;

/// 描画の文脈のハンドル (HGLRC)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(in crate::win) struct Hglrc(pub(in crate::win) u32);

/// 覚えている文脈。
#[derive(Clone, Debug)]
pub(super) struct Held {
    /// 作ったときの画素の形式。
    format: Number,
    /// メモリ DC で作ったか。
    memory: bool,
    /// リストとテクスチャを共にする組 (組を始めた文脈のハンドル)。
    group: Hglrc,
    /// 状態。初めて今のものにしたときに、その描く先の大きさで作る。
    state: Option<Box<Context>>,
}

/// スレッドの今の文脈と DC。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Current {
    /// 文脈。
    context: Hglrc,
    /// wglMakeCurrent に渡した DC。
    dc: Hgdi,
}

impl Opengl32 {
    /// スレッド `thread` の今の文脈の状態。
    ///
    /// # 契約
    /// - 拒む: 今の文脈が無ければ `None`
    /// - 後: 最後に今のものにした文脈の状態 @test(sake::guests glset::the_default_host_matches_windows)
    /// - 変える: self
    pub(super) fn current_state(&mut self, thread: ThreadId) -> Option<&mut Context> {
        let current = self.current.get(&thread)?;
        self.contexts.get_mut(&current.context)?.state.as_deref_mut()
    }

    /// 文脈 `context` を今のものにしているスレッド。
    ///
    /// # 契約
    /// - 拒む: どのスレッドの今の文脈でもなければ `None`
    /// - 後: 今のものにしているただ一つのスレッド @test(sake::guests wglctx::the_default_host_matches_windows)
    fn user_of(&self, context: Hglrc) -> Option<ThreadId> {
        self.current.iter().find(|(_, current)| current.context == context).map(|(thread, _)| *thread)
    }

    /// スレッドが終わった: 今の文脈を外す。
    ///
    /// # 契約
    /// - 後: `thread` の今の文脈は無い。文脈は残る @test(sake::guests wglctx::the_default_host_matches_windows)
    /// - 変える: self
    pub(in crate::win) fn thread_exited(&mut self, thread: ThreadId) {
        self.current.remove(&thread);
    }

    /// スレッド `thread` に今の文脈があるか。
    ///
    /// # 契約
    /// - 後: あれば真 @test(sake::guests glstate::the_default_host_matches_windows)
    pub(super) fn is_current(&self, thread: ThreadId) -> bool {
        self.current.contains_key(&thread)
    }

    /// 描く先 `aim` の文脈を作る。
    ///
    /// # 契約
    /// - 拒む: ハンドルが尽きれば `Limit(Objects)`
    /// - 後: 新しい文脈のハンドル。DC でなければ ERROR_INVALID_HANDLE、形式を選んでいなければ ERROR_INVALID_PIXEL_FORMAT で 0 @test(sake::guests wglctx::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 何も変えない
    pub(super) fn create(&mut self, aim: Aim) -> Result<Answer, End> {
        let target = match aim {
            Aim::NotDc => return Ok(Answer::fail(WinError::INVALID_HANDLE)),
            Aim::Ended => return Err(unsupported("wglCreateContext", Opengl32Case::EndedDc)),
            Aim::Live { target, .. } => target,
        };
        let Some(format) = self.chosen(target) else { return Ok(Answer::fail(INVALID_PIXEL_FORMAT)) };
        let handle = Hglrc(self.next);
        self.next = self.next.checked_add(1).ok_or(End::Limit(Resource::Objects))?;
        self.contexts.insert(handle, Held { format, memory: matches!(target, Target::Memory(_)), group: handle, state: None });
        Ok(Answer::quiet(handle.0))
    }

    /// 文脈 `context` を描く先 `aim` につなぎ、スレッド `thread` の今のものにする。
    ///
    /// # 契約
    /// - 拒む: ウィンドウの文脈をメモリ DC で使う (とその逆の) ことは測っていないので `End`
    /// - 後: つなげたら 1。NULL の文脈は、今の文脈を外して 1 (外すものが無く DC も NULL なら 0 と ERROR_INVALID_HANDLE)。DC か文脈でないハンドルは ERROR_INVALID_HANDLE、別のスレッドの今の文脈は ERROR_BUSY、形式が違えば ERROR_INVALID_PIXEL_FORMAT で 0 になり、今の文脈も外れる。消した DC は ERROR_TRANSFORM_NOT_SUPPORTED で 0 になり、今の文脈は残る @test(sake::guests wglctx::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 今の文脈を外した後で止まる
    fn make_current(&mut self, thread: ThreadId, dc: Hgdi, aim: Aim, context: Hglrc) -> Result<Answer, End> {
        if context.0 == 0 {
            let released = self.current.remove(&thread).is_some();
            return Ok(if released || dc.0 != 0 { Answer::quiet(1) } else { Answer::fail(WinError::INVALID_HANDLE) });
        }
        if aim == Aim::Ended && self.contexts.contains_key(&context) {
            return Ok(Answer::fail(ENDED_DC));
        }
        self.current.remove(&thread);
        if self.user_of(context).is_some() && aim != Aim::NotDc {
            return Ok(Answer::fail(BUSY));
        }
        let (Aim::Live { target, size: (width, height), .. }, Some(held)) = (aim, self.contexts.get_mut(&context)) else {
            return Ok(Answer::fail(WinError::INVALID_HANDLE));
        };
        if self.formats.get(&target) != Some(&held.format) {
            return Ok(Answer::fail(INVALID_PIXEL_FORMAT));
        }
        if held.memory != matches!(target, Target::Memory(_)) {
            return Err(unsupported("wglMakeCurrent", Opengl32Case::ContextOfOtherSurface));
        }
        held.state.get_or_insert_with(|| Box::new(Context::new(held.format.format(), width, height)));
        self.surfaces.insert(target);
        self.current.insert(thread, Current { context, dc });
        Ok(Answer::quiet(1))
    }

    /// 文脈 `context` を消す。
    ///
    /// # 契約
    /// - 後: 消して 1 (スレッド `thread` の今の文脈なら外してから)。文脈でないハンドルは ERROR_INVALID_HANDLE、別のスレッドの今の文脈は ERROR_BUSY で 0 @test(sake::guests wglctx::the_default_host_matches_windows)
    /// - 変える: self
    fn delete(&mut self, thread: ThreadId, context: Hglrc) -> Answer {
        match self.user_of(context) {
            Some(user) if user != thread => return Answer::fail(BUSY),
            Some(_) => self.thread_exited(thread),
            None => {}
        }
        if self.contexts.remove(&context).is_some() { Answer::quiet(1) } else { Answer::fail(WinError::INVALID_HANDLE) }
    }

    /// 文脈 `from` の状態の組 `mask` を文脈 `to` に写す。
    ///
    /// # 契約
    /// - 拒む: 一度も今のものにしていない `from` と、別のスレッドの今の文脈の `from` は測っていないので `End`
    /// - 後: 写して 1。文脈でないハンドルと、どれかのスレッドの今の文脈の `to` は 0 と ERROR_INVALID_HANDLE @test(sake::guests wglctx::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 何も変えない
    fn copy(&mut self, thread: ThreadId, from: Hglrc, to: Hglrc, mask: Mask) -> Result<Answer, End> {
        const API: &str = "wglCopyContext";
        if !self.contexts.contains_key(&to) || self.user_of(to).is_some() {
            return Ok(Answer::fail(WinError::INVALID_HANDLE));
        }
        let Some(source) = self.contexts.get(&from) else { return Ok(Answer::fail(WinError::INVALID_HANDLE)) };
        if self.user_of(from).is_some_and(|user| user != thread) {
            return Err(unsupported(API, Opengl32Case::CopyFromOtherThread));
        }
        let state = source.state.clone().ok_or(unsupported(API, Opengl32Case::CopyFromUnusedContext))?;
        if let Some(held) = self.contexts.get_mut(&to) {
            let format = held.format.format();
            held.state.get_or_insert_with(|| Box::new(Context::new(format, 0, 0))).groups.restore(&state.groups, mask);
        }
        Ok(Answer::quiet(1))
    }

    /// 文脈 `to` に、文脈 `from` のリストとテクスチャを使わせる。
    ///
    /// # 契約
    /// - 拒む: 同じ文脈どうしは Windows が落ちるので `End`
    /// - 後: 同じ組にして 1。文脈でないハンドルは ERROR_INVALID_HANDLE、もう他の文脈と組になっている `to` は ERROR_INVALID_PARAMETER で 0 @test(sake::guests wglctx::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 何も変えない
    fn share(&mut self, from: Hglrc, to: Hglrc) -> Result<Answer, End> {
        let (Some(group), Some(other)) = (self.contexts.get(&from).map(|held| held.group), self.contexts.get(&to).map(|held| held.group)) else {
            return Ok(Answer::fail(WinError::INVALID_HANDLE));
        };
        if from == to {
            return Err(unsupported("wglShareLists", Opengl32Case::ShareWithItself));
        }
        if self.contexts.iter().any(|(handle, held)| *handle != to && held.group == other) {
            return Ok(Answer::fail(WinError::INVALID_PARAMETER));
        }
        if let Some(held) = self.contexts.get_mut(&to) {
            held.group = group;
        }
        Ok(Answer::quiet(1))
    }
}

/// # 契約
/// - 拒む: [`Opengl32::copy`] の拒む文脈なら `End`
/// - 後: [`Opengl32::copy`] の答え @test(sake::guests wglctx::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (u32, u32, u32)) -> Result<Reply, End>)]
fn wgl_copy_context(ctx: &mut Ctx<'_, '_, Opengl32>, (from, to, mask): (u32, u32, u32)) -> Result<Reply, End> {
    let thread = ctx.thread();
    ctx.dll_mut().copy(thread, Hglrc(from), Hglrc(to), Mask(mask))?.reply(ctx)
}

/// # 契約
/// - 拒む: 消した DC なら `End`。ハンドルが尽きれば `Limit(Objects)`
/// - 後: [`Opengl32::create`] の答え @test(sake::guests wglctx::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (u32,)) -> Result<Reply, End>)]
fn wgl_create_context(ctx: &mut Ctx<'_, '_, Opengl32>, (dc,): (u32,)) -> Result<Reply, End> {
    let aim = needs::aim(ctx, dc);
    ctx.dll_mut().create(aim)?.reply(ctx)
}

/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: [`Opengl32::delete`] の答え @test(sake::guests wglctx::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (u32,)) -> Result<Reply, End>)]
fn wgl_delete_context(ctx: &mut Ctx<'_, '_, Opengl32>, (context,): (u32,)) -> Result<Reply, End> {
    let thread = ctx.thread();
    ctx.dll_mut().delete(thread, Hglrc(context)).reply(ctx)
}

/// # 契約
/// - 拒む: なし
/// - 後: スレッドの今の文脈、無ければ NULL。最後のエラーは変えない @test(sake::guests wglctx::the_default_host_matches_windows)
/// - 変える: なし
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, ()) -> Result<Reply, End>)]
fn wgl_get_current_context(ctx: &mut Ctx<'_, '_, Opengl32>, (): ()) -> Result<Reply, End> {
    Ok(Reply::Return(ctx.dll().current.get(&ctx.thread()).map_or(0, |current| current.context.0)))
}

/// # 契約
/// - 拒む: なし
/// - 後: スレッドの今の文脈を今のものにしたときの DC、無ければ NULL。最後のエラーは変えない @test(sake::guests wglctx::the_default_host_matches_windows)
/// - 変える: なし
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, ()) -> Result<Reply, End>)]
fn wgl_get_current_dc(ctx: &mut Ctx<'_, '_, Opengl32>, (): ()) -> Result<Reply, End> {
    Ok(Reply::Return(ctx.dll().current.get(&ctx.thread()).map_or(0, |current| current.dc.0)))
}

/// # 契約
/// - 拒む: [`Opengl32::make_current`] の拒む組なら `End`
/// - 後: [`Opengl32::make_current`] の答え @test(sake::guests wglctx::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 今の文脈を外した後か、最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (u32, u32)) -> Result<Reply, End>)]
fn wgl_make_current(ctx: &mut Ctx<'_, '_, Opengl32>, (dc, context): (u32, u32)) -> Result<Reply, End> {
    let (aim, thread) = (needs::aim(ctx, dc), ctx.thread());
    ctx.dll_mut().make_current(thread, Hgdi(dc), aim, Hglrc(context))?.reply(ctx)
}

/// # 契約
/// - 拒む: 同じ文脈どうしなら `End`
/// - 後: [`Opengl32::share`] の答え @test(sake::guests wglctx::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (u32, u32)) -> Result<Reply, End>)]
fn wgl_share_lists(ctx: &mut Ctx<'_, '_, Opengl32>, (from, to): (u32, u32)) -> Result<Reply, End> {
    ctx.dll_mut().share(Hglrc(from), Hglrc(to))?.reply(ctx)
}
