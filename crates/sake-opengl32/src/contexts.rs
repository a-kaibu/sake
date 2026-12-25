//! 描画の文脈 (wglCreateContext など) と、スレッドごとの今の文脈。全て Windows 実機 (guest/wglctx.golden) で測った。

use sake_save::Save;
use kome::{Resource, ThreadId};
use sake_gl::context::Context;
use sake_gl::enable::{Group, Mask};
use sake_gl::format::Number;
use sake_gl::frame::Frame;
use sake_gl::shared::Shared;

use sake::end::End;
use sake::win::Reply;
use sake::win::api::{Api, api, unsupported};
use sake::win::args::{GlBits};
use crate::cases::Opengl32Case;
use sake::win::ctx::{Ctx, FromArg};
use sake::win::error::WinError;
use sake_gdi32::Hgdi;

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
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Save)]
#[save(transparent)]
pub(crate) struct Hglrc(pub(crate) u32);


impl FromArg for Hglrc {
    ///
    /// 篩型で絞らない: 語はどの値でも (ゲストとの間で移すだけ)
    fn from_arg(raw: u32) -> Self {
        Hglrc(raw)
    }
}

/// 覚えている文脈。
#[derive(Clone, Debug, Save)]
pub(super) struct Held {
    /// 作ったときの画素の形式。
    #[save(1)]
    format: Number,
    /// メモリ DC で作ったか。
    #[save(2)]
    memory: bool,
    /// リストとテクスチャを共にする組 (組を始めた文脈のハンドル)。
    #[save(3)]
    group: Hglrc,
    /// 状態。初めて今のものにしたときに、その描く先の大きさで作る。
    #[save(4)]
    state: Option<Box<Context>>,
    /// 状態が、今のものにする前の wglCopyContext で作ったものか。範囲は初めて今のものにしたときに決まる。
    #[save(5, absent = false)]
    unplaced: bool,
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
    context: Hglrc,
    /// wglMakeCurrent に渡した DC。
    #[save(2)]
    dc: Hgdi,
    /// その DC の描く先。
    #[save(3)]
    target: Target,
}

/// 呼び出したスレッドから見た、文脈の使われ方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Usage {
    /// どのスレッドの今の文脈でもない。
    Free,
    /// 呼び出したスレッドの今の文脈。
    Here,
    /// 別のスレッドの今の文脈。
    Elsewhere,
}

/// wglMakeCurrent のつなぎ方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Link {
    /// 描く先につなぐ (描く先と、その幅と高さ)。
    To(Target, (u32, u32)),
    /// つながずに答える。
    Refused(Answer),
    /// 測っていない組 (ウィンドウの文脈とメモリ DC、またはその逆)。
    OtherSurface,
}

/// 描く先 `aim` と、文脈の `held` (形式と、メモリ DC の文脈か) をつなげるか。`chosen` は描く先の形式、`busy` は別のスレッドの
/// 今の文脈か。
///
/// # 契約
/// - 後: 形式と描く先の種類の合う文脈だけをつなぐ。使われている文脈は ERROR_BUSY、DC か文脈でなければ ERROR_INVALID_HANDLE、形式が違えば ERROR_INVALID_PIXEL_FORMAT @kani(gl_context_links) @test(sake::guests wglctx::the_default_host_matches_windows)
fn link(aim: Aim, held: Option<(Number, bool)>, chosen: Option<Number>, busy: bool) -> Link {
    match (aim, held) {
        (Aim::Live { .. } | Aim::Ended, _) if busy => Link::Refused(Answer::fail(BUSY)),
        (Aim::Live { target, size, .. }, Some((format, memory))) => {
            if chosen != Some(format) {
                Link::Refused(Answer::fail(INVALID_PIXEL_FORMAT))
            } else if memory == matches!(target, Target::Memory(_)) {
                Link::To(target, size)
            } else {
                Link::OtherSurface
            }
        }
        (Aim::Live { .. } | Aim::Ended | Aim::NotDc, _) => Link::Refused(Answer::fail(WinError::INVALID_HANDLE)),
    }
}

/// 使われ方が `usage` の文脈 (`known` は文脈のハンドルか) を消す答え。
///
/// # 契約
/// - 後: 別のスレッドの今の文脈は ERROR_BUSY、文脈でないハンドルは ERROR_INVALID_HANDLE で 0、他は 1 @kani(gl_context_ends) @test(sake::guests wglctx::the_default_host_matches_windows)
const fn deleted(usage: Usage, known: bool) -> Answer {
    match usage {
        Usage::Elsewhere => Answer::fail(BUSY),
        Usage::Free | Usage::Here => {
            if known { Answer::quiet(1) } else { Answer::fail(WinError::INVALID_HANDLE) }
        }
    }
}

/// 文脈から文脈へ写す答え。文脈でないハンドルは `None`。
///
/// # 契約
/// - 拒む: 別のスレッドの今の文脈から写すことは測っていないので `End`
/// - 後: 写せるなら 1。文脈でないハンドルと、使われている写し先は 0 と ERROR_INVALID_HANDLE @kani(gl_context_ends) @test(sake::guests wglctx::the_default_host_matches_windows)
fn copied(from: Option<Usage>, to: Option<Usage>) -> Result<Answer, End> {
    match (from, to) {
        (Some(Usage::Free | Usage::Here), Some(Usage::Free)) => Ok(Answer::quiet(1)),
        (Some(Usage::Elsewhere), Some(Usage::Free)) => Err(unsupported(COPY, Opengl32Case::CopyFromOtherThread)),
        (Some(_) | None, Some(Usage::Here | Usage::Elsewhere) | None) | (None, Some(Usage::Free)) => Ok(Answer::fail(WinError::INVALID_HANDLE)),
    }
}

/// リストとテクスチャを使わせる答え。`known` は両方が文脈のハンドルか、`same` は同じ文脈か、`joined` は写し先がもう他の文脈と
/// 組になっているか、名前の付いたテクスチャを持つか。
///
/// # 契約
/// - 拒む: 同じ文脈どうしは Windows が落ちるので `End`
/// - 後: 使わせられるなら 1。文脈でないハンドルは ERROR_INVALID_HANDLE、組になっている写し先は ERROR_INVALID_PARAMETER で 0 @kani(gl_context_ends) @test(sake::guests wglctx::the_default_host_matches_windows)
fn shared(known: bool, same: bool, joined: bool) -> Result<Answer, End> {
    if !known {
        Ok(Answer::fail(WinError::INVALID_HANDLE))
    } else if same {
        Err(unsupported("wglShareLists", Opengl32Case::ShareWithItself))
    } else if joined {
        Ok(Answer::fail(WinError::INVALID_PARAMETER))
    } else {
        Ok(Answer::quiet(1))
    }
}

/// 写す関数の名前。
const COPY: &str = "wglCopyContext";

#[cfg(kani)]
mod proofs;

impl Opengl32 {
    /// スレッド `thread` の今の文脈の状態。
    ///
    /// # 契約
    /// - 拒む: 今の文脈が無ければ `None`
    /// - 後: 最後に今のものにした文脈の状態と、その組の共にするもの @test(sake::guests glset::the_default_host_matches_windows)
    pub(super) fn current_state(&mut self, thread: ThreadId) -> Option<(&mut Context, &mut Shared)> {
        let held = self.contexts.get_mut(&self.current.get(&thread)?.context)?;
        Some((held.state.as_deref_mut()?, self.shared.entry(held.group).or_default()))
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
            Some(frame) if frame.size() != (width, height) => frame.resize(width, height),
            Some(_) => {}
            None => {
                self.surfaces.insert(target, Frame::new(format, width, height));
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
        Some(Stage { context: held.state.as_deref_mut()?, shared: self.shared.entry(held.group).or_default(), frame: self.surfaces.get_mut(&current.target)? })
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
    fn user_of(&self, context: Hglrc) -> Option<ThreadId> {
        self.current.iter().find(|(_, current)| current.context == context).map(|(thread, _)| *thread)
    }

    /// スレッド `thread` から見た、文脈 `context` の使われ方。
    ///
    /// # 契約
    /// - 後: 今のものにしているスレッドが無いか、`thread` か、他か @test(sake::guests wglctx::the_default_host_matches_windows)
    fn usage(&self, thread: ThreadId, context: Hglrc) -> Usage {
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
    fn known_usage(&self, thread: ThreadId, context: Hglrc) -> Option<Usage> {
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
        let handle = Hglrc(self.next);
        self.next = self.next.checked_add(1).ok_or(End::Limit(Resource::Objects))?;
        self.contexts.insert(handle, Held { format, memory: matches!(target, Target::Memory(_)), group: handle, state: None, unplaced: false });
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
            return Ok(if released || dc.0 != 0 { Answer::quiet(1) } else { Answer::fail(WinError::INVALID_HANDLE) });
        }
        if aim == Aim::Ended && self.contexts.contains_key(&context) {
            return Ok(Answer::fail(ENDED_DC));
        }
        self.current.remove(&thread);
        let busy = self.user_of(context).is_some();
        let chosen = match aim {
            Aim::Live { target, .. } => self.chosen(target),
            Aim::Ended | Aim::NotDc => None,
        };
        let held = self.contexts.get_mut(&context);
        let (target, (width, height)) = match link(aim, held.as_ref().map(|held| (held.format, held.memory)), chosen, busy) {
            Link::To(target, size) => (target, size),
            Link::Refused(answer) => return Ok(answer),
            Link::OtherSurface => return Err(unsupported("wglMakeCurrent", Opengl32Case::ContextOfOtherSurface)),
        };
        if let Some(held) = held {
            let format = held.format.format();
            // 初めの窓も、ラスタの位置の戻る所も、面が前に使われたときの大きさで決まる。
            let (across, before) = self.surfaces.get(&target).map_or((width, height), Frame::size);
            let state = held.state.get_or_insert_with(|| Box::new(Context::new(format, across, before)));
            if core::mem::replace(&mut held.unplaced, false) {
                state.groups.place(across, before);
            }
            state.groups.current.raster.lower(before);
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
        let answer = deleted(self.usage(thread, context), self.contexts.contains_key(&context));
        if answer.value != 0 {
            self.current.retain(|_, current| current.context != context);
            if let Some(Held { group, state, .. }) = self.contexts.remove(&context) {
                if let (Some(mut state), Some(shared)) = (state, self.shared.get_mut(&group)) {
                    state.textures.release(shared);
                }
                if self.contexts.values().all(|held| held.group != group) {
                    self.shared.remove(&group);
                }
            }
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
        let answer = copied(self.known_usage(thread, from), self.known_usage(thread, to))?;
        if answer.value == 0 {
            return Ok(answer);
        }
        let (groups, held) = self.contexts.get(&from).and_then(|source| source.state.as_ref()).map(|state| (state.groups, state.textures.held)).ok_or(unsupported(COPY, Opengl32Case::CopyFromUnusedContext))?;
        if let Some(target) = self.contexts.get_mut(&to) {
            let format = target.format.format();
            target.unplaced |= target.state.is_none();
            let state = target.state.get_or_insert_with(|| Box::new(Context::new(format, 0, 0)));
            state.groups.restore(&groups, mask);
            if mask.has(Group::Texture) {
                // 名前と値だけが写る。写し先の今のテクスチャは替わらない。
                state.textures.held = held;
            }
        }
        Ok(answer)
    }

    /// 文脈 `to` に、文脈 `from` のリストとテクスチャを使わせる。
    ///
    /// # 契約
    /// - 拒む: 同じ文脈どうしは Windows が落ちるので `End`
    /// - 後: 同じ組にして 1。文脈でないハンドルは ERROR_INVALID_HANDLE、もう他の文脈と組になっている `to` と、名前の付いたテクスチャを持つ `to` は ERROR_INVALID_PARAMETER で 0 @test(sake::guests wglctx::the_default_host_matches_windows)
    /// - 失敗: 何も変えない
    fn share(&mut self, from: Hglrc, to: Hglrc) -> Result<Answer, End> {
        let group = |context: Hglrc| self.contexts.get(&context).map(|held| held.group);
        let (source, other) = (group(from), group(to));
        let joined = self.contexts.iter().any(|(handle, held)| *handle != to && Some(held.group) == other) || other.and_then(|group| self.shared.get(&group)).is_some_and(|shared| !shared.textures.is_empty());
        let answer = shared(source.is_some() && other.is_some(), from == to, joined)?;
        if let (1, Some(group), Some(held)) = (answer.value, source, self.contexts.get_mut(&to)) {
            self.shared.remove(&core::mem::replace(&mut held.group, group));
        }
        Ok(answer)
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
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (Hgdi, Hglrc)) -> Result<Reply, End>)]
fn wgl_make_current(ctx: &mut Ctx<'_, '_, Opengl32>, (dc, context): (Hgdi, Hglrc)) -> Result<Reply, End> {
    let (aim, thread) = (needs::aim(ctx, dc), ctx.thread());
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
