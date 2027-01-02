//! opengl32 のプロセスごとの状態: 文脈、描く先の面、選んだ画素の形式と、スレッドごとの今の文脈。

use kome::ThreadId;
use sake_gdi32_core::dc::Hgdi;
use sake_geom::Size;
use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;
use sake_save::Save;

use crate::context::Context;
use crate::format::{List, Number};
use core::ops::Range;

use crate::frame::{Frame, Plane, Strip};
use crate::held::{ContextHandle, Held};
use crate::hint::HintRect;
use crate::shared::Shared;
use crate::surface::{Aim, Seen, Target, Usage};

pub mod address;
pub mod fitted;
pub mod surfacing;
pub mod swap;
pub mod calls;
mod contexts;
mod formats;
pub mod pixel;

#[cfg(test)]
pub(crate) mod tests;

/// 最初の文脈のハンドル。
const FIRST_CONTEXT: u32 = 0x0001_0000;

/// スレッドの今の文脈と DC。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Current {
    /// 文脈。
    pub context: ContextHandle,
    /// wglMakeCurrent に渡した DC。
    pub dc: Hgdi,
    /// その DC の描く先。
    pub target: Target,
}

/// 今の文脈と、描く先。
#[derive(Debug)]
pub struct Stage<'a> {
    /// 文脈の状態。
    pub context: &'a mut Context,
    /// 組の文脈どうしが共にするもの。
    pub shared: &'a mut Shared,
    /// 描く先の面。
    pub frame: &'a mut Frame,
}

/// opengl32 を読み込んでから放すまでの状態。
#[derive(Debug, Save)]
pub struct Driver {
    /// 描く先ごとに選んだ画素の形式。
    formats: BTreeMap<Target, Number>,
    /// 文脈を今のものにしたことのある描く先の面 (前の面の画素は、描く先から読み直す)。
    surfaces: BTreeMap<Target, Frame>,
    /// 文脈。
    contexts: BTreeMap<ContextHandle, Held>,
    /// 組の文脈どうしが共にするもの。
    shared: BTreeMap<ContextHandle, Shared>,
    /// スレッドごとの今の文脈。
    current: BTreeMap<ThreadId, Current>,
    /// 次の文脈のハンドル。
    next: u32,
    /// 形式の並びを使ったか (初めての成功だけが最後のエラーを残す)。
    pub listed: bool,
    /// 画素の形式の一覧。
    pub list: List,
    /// 描く先ごとの、次の入れ替えに知らせた四角 (glAddSwapHintRectWIN)。
    hints: BTreeMap<Target, Vec<HintRect>>,
    /// gdi32 の SetPixelFormat を呼んだか。opengl32 を放しても残る。
    pub asked: bool,
    /// 描く先へ書き終えた画素の置き場 (次の書き込みに使い回す)。
    spare: Vec<u32>,
}

impl Default for Driver {
    fn default() -> Driver {
        Driver { formats: BTreeMap::new(), hints: BTreeMap::new(), surfaces: BTreeMap::new(), contexts: BTreeMap::new(), shared: BTreeMap::new(), current: BTreeMap::new(), next: FIRST_CONTEXT, listed: false, asked: false, list: List::Generic, spare: Vec::new() }
    }
}

impl Driver {
    /// 描く先 `target` の面 `plane` の行 `rows` の写し。面が無いか行が無ければ `None`。
    pub(crate) fn strip(&mut self, (target, plane): (Target, Plane), rows: Range<u32>) -> Option<Strip> {
        if rows.is_empty() {
            return None;
        }
        let frame = self.surfaces.get(&target)?;
        Some(frame.strip(plane, rows, core::mem::take(&mut self.spare))).filter(|strip| !strip.pixels.is_empty())
    }

    /// 書き終えた置き場 `pixels` を残す。
    pub(crate) fn keep(&mut self, pixels: Vec<u32>) {
        if pixels.capacity() > self.spare.capacity() {
            self.spare = pixels;
        }
    }

    /// opengl32 が載っていないときと同じ状態にする。
    ///
    /// # 契約
    /// - 後: 選んだ形式と文脈は無い。SetPixelFormat を呼んだことだけが残る @test(sake::guests pixopen::the_default_host_matches_windows)
    pub fn unload(&mut self) {
        *self = Driver { asked: self.asked, ..Driver::default() };
    }

    /// スレッド `thread` の今の文脈の状態と、その組の共にするもの。
    ///
    /// # 契約
    /// - 拒む: 今の文脈が無ければ `None`
    /// - 後: 最後に今のものにした文脈の状態 @test(sake::guests glset::the_default_host_matches_windows)
    pub fn current_state(&mut self, thread: ThreadId) -> Option<(&mut Context, &mut Shared)> {
        let held = self.contexts.get_mut(&self.current.get(&thread)?.context)?;
        let (context, group) = held.state()?;
        Some((context, self.shared.entry(group).or_default()))
    }

    /// スレッド `thread` の今の文脈と DC。
    #[must_use]
    pub fn current(&self, thread: ThreadId) -> Option<&Current> {
        self.current.get(&thread)
    }

    /// 描く先 `target` の面を、形式 `number` の大きさ `size` にする。
    ///
    /// # 契約
    /// - 後: 同じ形式と大きさの面があればそのまま、大きさだけが違えば左上を揃えて残し、形式が違うか無ければ全ての値が 0 の新しい面 @test(sake::guests glshare::the_default_host_matches_windows)
    pub fn fit(&mut self, target: Target, number: Number, size: Size<u32>) {
        let format = number.format();
        match self.surfaces.get_mut(&target).filter(|frame| frame.format() == format) {
            Some(frame) if frame.size() != (size.width, size.height) => frame.resize(size),
            Some(_) => {}
            None => {
                self.surfaces.insert(target, Frame::new(format, size));
            }
        }
    }

    /// スレッド `thread` の今の文脈の状態と、描く先の面。
    ///
    /// # 契約
    /// - 拒む: 今の文脈が無ければ `None`
    /// - 後: 最後に今のものにした文脈の状態と、その DC の描く先の面 @test(sake::guests gldib::the_default_host_matches_windows)
    pub fn stage(&mut self, thread: ThreadId) -> Option<Stage<'_>> {
        let current = self.current.get(&thread)?;
        let held = self.contexts.get_mut(&current.context)?;
        let (context, group) = held.state()?;
        Some(Stage { context, shared: self.shared.entry(group).or_default(), frame: self.surfaces.get_mut(&current.target)? })
    }

    /// スレッド `thread` の今の文脈の描く先の、次の入れ替えに四角 `rect` を知らせる。裏の面の無い描く先は入れ替えないので、覚えない。
    pub fn hint(&mut self, thread: ThreadId, rect: HintRect) {
        let Some(target) = self.current.get(&thread).map(|current| current.target) else { return };
        if self.surfaces.get(&target).is_some_and(|frame| !frame.pixels(Plane::Back).is_empty()) {
            self.hints.entry(target).or_default().push(rect);
        }
    }

    /// 描く先 `target` に、次の入れ替えの知らせがあるか。
    #[must_use]
    pub fn hinted(&self, target: Target) -> bool {
        self.hints.contains_key(&target)
    }

    /// 描く先 `target` の知らせを取り出す。
    pub fn take_hints(&mut self, target: Target) -> Vec<HintRect> {
        self.hints.remove(&target).absent(Absent::NotFound, Vec::new())
    }

    /// 描く先 `target` の面を書き換える。
    pub fn surface_mut(&mut self, target: Target) -> Option<&mut Frame> {
        self.surfaces.get_mut(&target)
    }

    /// 描く先 `target` の面。
    #[must_use]
    pub fn surface(&self, target: Target) -> Option<&Frame> {
        self.surfaces.get(&target)
    }

    /// スレッド `thread` の、今の文脈を付けた DC と描く先と、その形式。
    #[must_use]
    pub fn aimed(&self, thread: ThreadId) -> Option<(Hgdi, Target, Number)> {
        let current = self.current.get(&thread)?;
        Some((current.dc, current.target, self.chosen(current.target)?))
    }

    /// 文脈 `context` を今のものにしているスレッド。
    #[must_use]
    pub fn user_of(&self, context: ContextHandle) -> Option<ThreadId> {
        self.current.iter().find(|(_, current)| current.context == context).map(|(thread, _)| *thread)
    }

    /// スレッド `thread` から見た、文脈 `context` の使われ方。
    #[must_use]
    pub fn usage(&self, thread: ThreadId, context: ContextHandle) -> Usage {
        match self.user_of(context) {
            None => Usage::Free,
            Some(user) if user == thread => Usage::Here,
            Some(_) => Usage::Elsewhere,
        }
    }

    /// 文脈 `context` があれば、スレッド `thread` から見た使われ方。
    #[must_use]
    pub fn known_usage(&self, thread: ThreadId, context: ContextHandle) -> Option<Usage> {
        self.contexts.contains_key(&context).then(|| self.usage(thread, context))
    }

    /// スレッドが終わった: 今の文脈を外す。
    pub fn thread_exited(&mut self, thread: ThreadId) {
        self.current.remove(&thread);
    }

    /// スレッド `thread` に今の文脈があるか。
    #[must_use]
    pub fn is_current(&self, thread: ThreadId) -> bool {
        self.current.contains_key(&thread)
    }

    /// 描く先 `aim` の、選んだ形式と面の有り無し。
    #[must_use]
    pub fn seen(&self, aim: Aim) -> Seen {
        match aim {
            Aim::Live { target, depth, .. } => Seen::Live { target, depth, chosen: self.chosen(target), linked: self.surfaces.contains_key(&target) },
            Aim::Ended => Seen::Ended,
            Aim::NotDc => Seen::NotDc,
        }
    }
}
