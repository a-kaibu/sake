//! 描画の文脈の作成と削除と、今の文脈の付け替え。全て Windows 実機 (guest/wglctx.golden) で測った。

use kome::{Resource, ThreadId};
use sake_gdi32_core::dc::Hgdi;
use sake_geom::Size;
use sake_num::{Absent, OrAbsent as _};
use sake_winapi::step::Halt;

use super::calls::unmeasured;
use super::{Current, Driver};
use crate::cases::GlCase;
use crate::enable::Mask;
use crate::frame::Frame;
use crate::held::{self, ContextHandle, NeverCurrent};
use crate::surface::{Aim, Answer, Link, Refused, Target, copied, link};

impl Driver {
    /// 描く先 `aim` の文脈を作る。
    ///
    /// # 契約
    /// - 拒む: ハンドルが尽きれば `Exhausted(Objects)`
    /// - 後: 新しい文脈のハンドル。DC でなければ ERROR_INVALID_HANDLE、形式を選んでいなければ ERROR_INVALID_PIXEL_FORMAT で 0 @test(sake::guests wglctx::the_default_host_matches_windows)
    ///
    /// # Errors
    ///
    /// 扱わない使い方か、ハンドルが尽きた。
    pub fn create(&mut self, aim: Aim) -> Result<Answer, Halt> {
        let (target, format) = match self.seen(aim).start().ok_or(Halt::Refused(GlCase::EndedDc.into()))? {
            Ok(start) => start,
            Err(refused) => return Ok(Answer::fail(refused)),
        };
        let handle = held::create(&mut self.contexts, &mut self.next, format, matches!(target, Target::Memory(_))).ok_or(Halt::Exhausted(Resource::Objects))?;
        Ok(Answer::quiet(handle.0))
    }

    /// 文脈 `context` を描く先 `aim` につなぎ、スレッド `thread` の今のものにする。
    ///
    /// # 契約
    /// - 拒む: ウィンドウの文脈をメモリ DC で使う (とその逆の) ことは測っていない
    /// - 後: つなげたら 1 で、ラスタの位置の縦は面の一番下へ戻る。NULL の文脈は、今の文脈を外して 1 (外すものが無く DC も NULL なら 0 と ERROR_INVALID_HANDLE)。DC か文脈でないハンドルは ERROR_INVALID_HANDLE、別のスレッドの今の文脈は ERROR_BUSY、形式が違えば ERROR_INVALID_PIXEL_FORMAT で 0 になり、今の文脈も外れる。消した DC は ERROR_TRANSFORM_NOT_SUPPORTED で 0 になり、今の文脈は残る @test(sake::guests wglctx::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 今の文脈を外した後で止まる
    ///
    /// # Errors
    ///
    /// 扱わない使い方。
    pub fn make_current(&mut self, thread: ThreadId, dc: Hgdi, aim: Aim, context: ContextHandle) -> Result<Answer, Halt> {
        if context.0 == 0 {
            let released = self.current.remove(&thread).is_some();
            return Ok(if released || dc.0 != 0 { Answer::quiet(1) } else { Answer::fail(Refused::InvalidHandle) });
        }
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
        let (target, Size { width, height }) = match link(aim, held.as_ref().map(|held| (held.format(), held.memory())), chosen, busy) {
            Link::To(target, size) => (target, size),
            Link::Refused(answer) => return Ok(answer),
            Link::OtherSurface => return Err(Halt::Refused(GlCase::ContextOfOtherSurface.into())),
        };
        if let Some(held) = held {
            // 初めの窓も、ラスタの位置の戻る所も、面が前に使われたときの大きさで決まる。
            let Size { width: across, height: before } = self.surfaces.get(&target).map(Frame::size).absent(Absent::NotFound, Size { width, height });
            held.make_current(Size { width: across, height: before });
            if let Some((state, _)) = held.state() {
                state.made_current();
            }
        }
        if let Some(number) = chosen {
            self.fit(target, number, Size { width, height });
        }
        self.current.insert(thread, Current { context, dc, target });
        Ok(Answer::quiet(1))
    }

    /// 文脈 `context` を消す。
    ///
    /// # 契約
    /// - 後: 消して 1 (スレッド `thread` の今の文脈なら外してから)。文脈でないハンドルは ERROR_INVALID_HANDLE、別のスレッドの今の文脈は ERROR_BUSY で 0 @test(sake::guests wglctx::the_default_host_matches_windows)
    pub fn delete(&mut self, thread: ThreadId, context: ContextHandle) -> Answer {
        let usage = self.usage(thread, context);
        let answer = held::delete(&mut self.contexts, &mut self.shared, context, usage);
        if answer.value != 0 {
            self.current.retain(|_, current| current.context != context);
        }
        answer
    }

    /// 文脈 `from` の状態の組 `mask` を文脈 `to` に写す。
    ///
    /// # 契約
    /// - 拒む: 一度も今のものにしていない `from` と、別のスレッドの今の文脈の `from` は測っていない
    /// - 後: 写して 1。テクスチャは名前と値だけが写る。文脈でないハンドルと、どれかのスレッドの今の文脈の `to` は 0 と ERROR_INVALID_HANDLE @test(sake::guests wglctx::the_default_host_matches_windows)
    ///
    /// # Errors
    ///
    /// 扱わない使い方。
    pub fn copy(&mut self, thread: ThreadId, (from, to): (ContextHandle, ContextHandle), mask: Mask) -> Result<Answer, Halt> {
        let answer = copied(self.known_usage(thread, from), self.known_usage(thread, to)).map_err(unmeasured)?;
        if answer.value == 0 {
            return Ok(answer);
        }
        held::copy(&mut self.contexts, from, to, mask).map_err(|NeverCurrent| Halt::Refused(GlCase::CopyFromUnusedContext.into()))?;
        Ok(answer)
    }

    /// 文脈 `to` に、文脈 `from` のリストとテクスチャを使わせる。
    ///
    /// # 契約
    /// - 拒む: 同じ文脈どうしは Windows が落ちる
    /// - 後: 同じ組にして 1。文脈でないハンドルは ERROR_INVALID_HANDLE、もう他の文脈と組になっている `to` と、名前の付いたテクスチャかリストを持つ `to` は ERROR_INVALID_PARAMETER で 0 @test(sake::guests wglctx::the_default_host_matches_windows)
    ///
    /// # Errors
    ///
    /// 扱わない使い方。
    pub fn share(&mut self, (from, to): (ContextHandle, ContextHandle)) -> Result<Answer, Halt> {
        held::share(&mut self.contexts, &mut self.shared, from, to).map_err(unmeasured)
    }
}
