//! 描画の文脈 (wglCreateContext など) と、スレッドごとの今の文脈。全て Windows 実機 (guest/wglctx.golden) で測った。

use sake_gl::frame::Dims;
use sake_num::{Absent, OrAbsent};
use sake_save::Save;
use kome::{Resource, ThreadId};
use sake_gl::context::Context;
use sake_gl::held::{self, ContextHandle, NeverCurrent};
use sake_gl::enable::Mask;
use sake_gl::format::Number;
use sake_gl::frame::Frame;
use sake_gl::shared::Shared;

use sake::end::End;
use sake::win::Reply;
use sake::win::api::{Api, api, unsupported};
use sake::win::args::GlBits;
use crate::cases::Opengl32Case;
use sake::win::ctx::{Ctx, FromArg};
use sake_gl::surface::{Link, Refused, Usage, copied, link};
use sake_gdi32::Hgdi;
use sake_gl::frame::Plane;
use sake_gl::hint::HintRect;

use super::answers::{Aim, Answer, Respond, Target, halted};
use super::{Opengl32, needs};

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

/// 最初の文脈のハンドル。
pub(super) const FIRST_CONTEXT: u32 = 0x0001_0000;

/// 描画の文脈のハンドル (HGLRC)。
#[derive(Clone, Copy)]
pub(crate) struct Hglrc(pub(crate) u32);


impl FromArg for Hglrc {
    ///
    /// 篩型で絞らない: 語はどの値でも (ゲストとの間で移すだけ)
    fn from_arg(raw: u32) -> Self {
        Hglrc(raw)
    }
}

/// 今の文脈と、描く先。
pub(super) struct Stage<'a> {
    /// 文脈の状態。
    pub context: &'a mut Context,
    /// 組の文脈どうしが共にするもの。
    pub shared: &'a mut Shared,
    /// 描く先の面。
    pub frame: &'a mut Frame,
}

/// スレッドの今の文脈と DC。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) struct Current {
    /// 文脈。
    #[save(1)]
    context: ContextHandle,
    /// wglMakeCurrent に渡した DC。
    #[save(2)]
    dc: Hgdi,
    /// その DC の描く先。
    #[save(3)]
    target: Target,
}

/// 写す関数の名前。
const COPY: &str = "wglCopyContext";

impl Opengl32 {
    /// スレッド `thread` の今の文脈の状態。
    ///
    /// # 契約
    /// - 拒む: 今の文脈が無ければ `None`
    /// - 後: 最後に今のものにした文脈の状態と、その組の共にするもの @test(sake::guests glset::the_default_host_matches_windows)
    pub(super) fn current_state(&mut self, thread: ThreadId) -> Option<(&mut Context, &mut Shared)> {
        let held = self.contexts.get_mut(&self.current.get(&thread)?.context)?;
        let (context, group) = held.state()?;
        Some((context, self.shared.entry(group).or_default()))
    }

    /// 描く先 `target` の面を、形式 `number` の大きさ (幅と高さ) にする。
    ///
    /// # 契約
    /// - 後: 同じ形式と大きさの面があればそのまま、大きさだけが違えば左上を揃えて残し、形式が違うか無ければ全ての値が 0 の新しい面 @test(sake::guests glshare::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 大きさは描く先のもの
    #[flux_rs::spec(fn(&mut Self, Target, Number, (u32, u32)))]
    pub(super) fn fit(&mut self, target: Target, number: Number, (width, height): (u32, u32)) {
        let format = number.format();
        match self.surfaces.get_mut(&target).filter(|frame| frame.format() == format) {
            Some(frame) if frame.size() != (width, height) => frame.resize(Dims { width, height }),
            Some(_) => {}
            None => {
                self.surfaces.insert(target, Frame::new(format, Dims { width, height }));
            }
        }
    }

    /// スレッド `thread` の今の文脈の状態と、描く先の面。
    ///
    /// # 契約
    /// - 拒む: 今の文脈が無ければ `None`
    /// - 後: 最後に今のものにした文脈の状態と、その DC の描く先の面 @test(sake::guests gldib::the_default_host_matches_windows)
    /// - 変える: なし
    pub(super) fn stage(&mut self, thread: ThreadId) -> Option<Stage<'_>> {
        let current = self.current.get(&thread)?;
        let held = self.contexts.get_mut(&current.context)?;
        let (context, group) = held.state()?;
        Some(Stage { context, shared: self.shared.entry(group).or_default(), frame: self.surfaces.get_mut(&current.target)? })
    }

    /// スレッド `thread` の今の文脈の描く先の、次の入れ替えに四角 `rect` を知らせる。裏の面の無い描く先は入れ替えないので、覚えない。
    ///
    /// # 契約
    /// - 拒む: 今の文脈が無いか裏の面が無ければ何もしない
    /// - 後: 描く先の知らせの終わりに `rect` を足す @test(sake::guests wglext::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 四角はどの値でも
    #[flux_rs::spec(fn(&mut Self, ThreadId, HintRect))]
    pub(super) fn hint(&mut self, thread: ThreadId, rect: HintRect) {
        let Some(target) = self.current.get(&thread).map(|current| current.target) else { return };
        if self.surfaces.get(&target).is_some_and(|frame| !frame.pixels(Plane::Back).is_empty()) {
            self.hints.entry(target).or_default().push(rect);
        }
    }

    /// 描く先 `target` の知らせを取り出す。
    ///
    /// # 契約
    /// - 後: 知らせた順の四角。知らせは残らない @test(sake::guests wglext::the_default_host_matches_windows)
    /// - 変える: self
    pub(super) fn take_hints(&mut self, target: Target) -> Vec<HintRect> {
        self.hints.remove(&target).absent(Absent::NotFound, Vec::new())
    }

    /// 描く先 `target` の面を書き換える。
    ///
    /// # 契約
    /// - 拒む: 文脈を今のものにしたことの無い描く先なら `None`
    /// - 後: 描く先の面 @test(sake::guests wglext::the_default_host_matches_windows)
    pub(super) fn surface_mut(&mut self, target: Target) -> Option<&mut Frame> {
        self.surfaces.get_mut(&target)
    }

    /// 描く先 `target` の面。
    ///
    /// # 契約
    /// - 拒む: 文脈を今のものにしたことの無い描く先なら `None`
    /// - 後: 描く先の面 @test(sake::guests glshare::the_default_host_matches_windows)
    pub(super) fn surface(&self, target: Target) -> Option<&Frame> {
        self.surfaces.get(&target)
    }

    /// スレッド `thread` の、今の文脈を付けた DC と描く先と、その形式。
    ///
    /// # 契約
    /// - 拒む: 今の文脈が無ければ `None`
    /// - 後: wglMakeCurrent に渡した DC @test(sake::guests gldib::the_default_host_matches_windows)
    pub(super) fn aimed(&self, thread: ThreadId) -> Option<(Hgdi, Target, Number)> {
        let current = self.current.get(&thread)?;
        Some((current.dc, current.target, self.chosen(current.target)?))
    }

    /// 文脈 `context` を今のものにしているスレッド。
    ///
    /// # 契約
    /// - 拒む: どのスレッドの今の文脈でもなければ `None`
    /// - 後: 今のものにしているただ一つのスレッド @test(sake::guests wglctx::the_default_host_matches_windows)
    fn user_of(&self, context: ContextHandle) -> Option<ThreadId> {
        self.current.iter().find(|(_, current)| current.context == context).map(|(thread, _)| *thread)
    }

    /// スレッド `thread` から見た、文脈 `context` の使われ方。
    ///
    /// # 契約
    /// - 後: 今のものにしているスレッドが無いか、`thread` か、他か @test(sake::guests wglctx::the_default_host_matches_windows)
    fn usage(&self, thread: ThreadId, context: ContextHandle) -> Usage {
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
    fn known_usage(&self, thread: ThreadId, context: ContextHandle) -> Option<Usage> {
        self.contexts.contains_key(&context).then(|| self.usage(thread, context))
    }

    /// スレッドが終わった: 今の文脈を外す。
    ///
    /// # 契約
    /// - 後: `thread` の今の文脈は無い。文脈は残る @test(sake::guests wglctx::the_default_host_matches_windows)
    /// - 変える: self
    pub(crate) fn thread_exited(&mut self, thread: ThreadId) {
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
        let (target, format) = match self.seen(aim).start().ok_or(unsupported("wglCreateContext", Opengl32Case::EndedDc))? {
            Ok(start) => start,
            Err(refused) => return Ok(Answer::fail(refused)),
        };
        let handle = held::create(&mut self.contexts, &mut self.next, format, matches!(target, Target::Memory(_))).ok_or(End::Limit(Resource::Objects))?;
        Ok(Answer::quiet(handle.0))
    }

    /// 文脈 `context` を描く先 `aim` につなぎ、スレッド `thread` の今のものにする。
    ///
    /// # 契約
    /// - 拒む: ウィンドウの文脈をメモリ DC で使う (とその逆の) ことは測っていないので `End`
    /// - 後: つなげたら 1 で、ラスタの位置の縦は面の一番下へ戻る。NULL の文脈は、今の文脈を外して 1 (外すものが無く DC も NULL なら 0 と ERROR_INVALID_HANDLE)。DC か文脈でないハンドルは ERROR_INVALID_HANDLE、別のスレッドの今の文脈は ERROR_BUSY、形式が違えば ERROR_INVALID_PIXEL_FORMAT で 0 になり、今の文脈も外れる。消した DC は ERROR_TRANSFORM_NOT_SUPPORTED で 0 になり、今の文脈は残る @test(sake::guests wglctx::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 今の文脈を外した後で止まる
    fn make_current(&mut self, thread: ThreadId, dc: Hgdi, aim: Aim, context: Hglrc) -> Result<Answer, End> {
        if context.0 == 0 {
            let released = self.current.remove(&thread).is_some();
            return Ok(if released || dc.0 != 0 { Answer::quiet(1) } else { Answer::fail(Refused::InvalidHandle) });
        }
        let context = ContextHandle(context.0);
        if aim == Aim::Ended && self.contexts.contains_key(&context) {
            return Ok(Answer::fail(Refused::EndedDc));
        }
        self.current.remove(&thread);
        let busy = self.user_of(context).is_some();
        let chosen = match aim {
            Aim::Live { target, .. } => self.chosen(target),
            Aim::Ended | Aim::NotDc => None,
        };
        let held = self.contexts.get_mut(&context);
        let (target, (width, height)) = match link(aim, held.as_ref().map(|held| (held.format(), held.memory())), chosen, busy) {
            Link::To(target, size) => (target, size),
            Link::Refused(answer) => return Ok(answer),
            Link::OtherSurface => return Err(unsupported("wglMakeCurrent", Opengl32Case::ContextOfOtherSurface)),
        };
        if let Some(held) = held {
            // 初めの窓も、ラスタの位置の戻る所も、面が前に使われたときの大きさで決まる。
            let (across, before) = self.surfaces.get(&target).map(Frame::size).absent(Absent::NotFound, (width, height));
            held.make_current(Dims { width: across, height: before });
            if let Some((state, _)) = held.state() {
                state.made_current();
            }
        }
        if let Some(number) = chosen {
            self.fit(target, number, (width, height));
        }
        self.current.insert(thread, Current { context, dc, target });
        Ok(Answer::quiet(1))
    }

    /// 文脈 `context` を消す。
    ///
    /// # 契約
    /// - 後: 消して 1 (スレッド `thread` の今の文脈なら外してから)。文脈でないハンドルは ERROR_INVALID_HANDLE、別のスレッドの今の文脈は ERROR_BUSY で 0 @test(sake::guests wglctx::the_default_host_matches_windows)
    /// - 変える: self
    fn delete(&mut self, thread: ThreadId, context: Hglrc) -> Answer {
        let handle = ContextHandle(context.0);
        let usage = self.usage(thread, handle);
        let answer = held::delete(&mut self.contexts, &mut self.shared, handle, usage);
        if answer.value != 0 {
            self.current.retain(|_, current| current.context != handle);
        }
        answer
    }

    /// 文脈 `from` の状態の組 `mask` を文脈 `to` に写す。
    ///
    /// # 契約
    /// - 拒む: 一度も今のものにしていない `from` と、別のスレッドの今の文脈の `from` は測っていないので `End`
    /// - 後: 写して 1。テクスチャは名前と値だけが写る。文脈でないハンドルと、どれかのスレッドの今の文脈の `to` は 0 と ERROR_INVALID_HANDLE @test(sake::guests wglctx::the_default_host_matches_windows)
    /// - 失敗: 何も変えない
    fn copy(&mut self, thread: ThreadId, from: Hglrc, to: Hglrc, mask: Mask) -> Result<Answer, End> {
        let answer = copied(self.known_usage(thread, ContextHandle(from.0)), self.known_usage(thread, ContextHandle(to.0))).map_err(halted(COPY))?;
        if answer.value == 0 {
            return Ok(answer);
        }
        held::copy(&mut self.contexts, ContextHandle(from.0), ContextHandle(to.0), mask).map_err(|NeverCurrent| unsupported(COPY, Opengl32Case::CopyFromUnusedContext))?;
        Ok(answer)
    }

    /// 文脈 `to` に、文脈 `from` のリストとテクスチャを使わせる。
    ///
    /// # 契約
    /// - 拒む: 同じ文脈どうしは Windows が落ちるので `End`
    /// - 後: 同じ組にして 1。文脈でないハンドルは ERROR_INVALID_HANDLE、もう他の文脈と組になっている `to` と、名前の付いたテクスチャかリストを持つ `to` は ERROR_INVALID_PARAMETER で 0 @test(sake::guests wglctx::the_default_host_matches_windows)
    /// - 失敗: 何も変えない
    fn share(&mut self, from: Hglrc, to: Hglrc) -> Result<Answer, End> {
        held::share(&mut self.contexts, &mut self.shared, ContextHandle(from.0), ContextHandle(to.0)).map_err(halted("wglShareLists"))
    }
}

/// # 契約
/// - 拒む: [`Opengl32::copy`] の拒む文脈なら `End`
/// - 後: [`Opengl32::copy`] の答え @test(sake::guests wglctx::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (Hglrc, Hglrc, GlBits)) -> Result<Reply, End>)]
fn wgl_copy_context(ctx: &mut Ctx<'_, '_, Opengl32>, (from, to, mask): (Hglrc, Hglrc, GlBits)) -> Result<Reply, End> {
    let thread = ctx.thread();
    ctx.dll_mut().copy(thread, from, to, Mask(mask.0))?.reply(ctx)
}

/// # 契約
/// - 拒む: 消した DC なら `End`。ハンドルが尽きれば `Limit(Objects)`
/// - 後: [`Opengl32::create`] の答え @test(sake::guests wglctx::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (Hgdi,)) -> Result<Reply, End>)]
fn wgl_create_context(ctx: &mut Ctx<'_, '_, Opengl32>, (dc,): (Hgdi,)) -> Result<Reply, End> {
    let aim = needs::aim(ctx, "wglCreateContext", dc)?;
    ctx.dll_mut().create(aim)?.reply(ctx)
}

/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: [`Opengl32::delete`] の答え @test(sake::guests wglctx::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (Hglrc,)) -> Result<Reply, End>)]
fn wgl_delete_context(ctx: &mut Ctx<'_, '_, Opengl32>, (context,): (Hglrc,)) -> Result<Reply, End> {
    let thread = ctx.thread();
    ctx.dll_mut().delete(thread, context).reply(ctx)
}

/// # 契約
/// - 拒む: なし
/// - 後: スレッドの今の文脈、無ければ NULL。最後のエラーは変えない @test(sake::guests wglctx::the_default_host_matches_windows)
/// - 変える: なし
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, ()) -> Result<Reply, End>)]
fn wgl_get_current_context(ctx: &mut Ctx<'_, '_, Opengl32>, (): ()) -> Result<Reply, End> {
    Ok(Reply::Return(ctx.dll().current.get(&ctx.thread()).map(|current| current.context.0).absent(Absent::Unset, 0)))
}

/// # 契約
/// - 拒む: なし
/// - 後: スレッドの今の文脈を今のものにしたときの DC、無ければ NULL。最後のエラーは変えない @test(sake::guests wglctx::the_default_host_matches_windows)
/// - 変える: なし
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, ()) -> Result<Reply, End>)]
fn wgl_get_current_dc(ctx: &mut Ctx<'_, '_, Opengl32>, (): ()) -> Result<Reply, End> {
    Ok(Reply::Return(ctx.dll().current.get(&ctx.thread()).map(|current| current.dc.0).absent(Absent::Unset, 0)))
}

/// # 契約
/// - 拒む: [`Opengl32::make_current`] の拒む組なら `End`
/// - 後: [`Opengl32::make_current`] の答え @test(sake::guests wglctx::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 今の文脈を外した後か、最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (Hgdi, Hglrc)) -> Result<Reply, End>)]
fn wgl_make_current(ctx: &mut Ctx<'_, '_, Opengl32>, (dc, context): (Hgdi, Hglrc)) -> Result<Reply, End> {
    let (aim, thread) = (needs::aim(ctx, "wglMakeCurrent", dc)?, ctx.thread());
    ctx.dll_mut().make_current(thread, dc, aim, context)?.reply(ctx)
}

/// # 契約
/// - 拒む: 同じ文脈どうしなら `End`
/// - 後: [`Opengl32::share`] の答え @test(sake::guests wglctx::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (Hglrc, Hglrc)) -> Result<Reply, End>)]
fn wgl_share_lists(ctx: &mut Ctx<'_, '_, Opengl32>, (from, to): (Hglrc, Hglrc)) -> Result<Reply, End> {
    ctx.dll_mut().share(from, to)?.reply(ctx)
}
