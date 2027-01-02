//! 文脈の持つ選択の状態と、glSelectBuffer・glRenderMode の行い。

use sake_num::{Absent, OrAbsent};
use sake_save::Save;

use super::{NameOp, Offered, Picking, Taken};
use crate::error::GlError;
use crate::feedback::{Feeding, Layout};

/// GL_RENDER。
const RENDER: u32 = 0x1c00;
/// GL_FEEDBACK。
const FEEDBACK: u32 = 0x1c01;
/// GL_SELECT。
const SELECT: u32 = 0x1c02;

/// 当たりを書くバッファ (glSelectBuffer)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Buffer {
    /// ゲストの番地。
    pub at: u32,
    /// 語の数の限り。
    pub size: usize,
}

/// 記録を書くバッファ (glFeedbackBuffer)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Returned {
    /// 番地と語の数の限り。
    pub buffer: Buffer,
    /// 頂点の記録の形。
    pub layout: Layout,
}

/// 描き方を替えて分かること。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Switched {
    /// 選択かフィードバックを終えたなら、書く番地と語。
    pub taken: Option<(u32, Taken)>,
}

impl Switched {
    /// glRenderMode の返す値。
    ///
    /// # 契約
    /// - 後: 選択を終えたなら記録の数、フィードバックを終えたなら語の数、他は 0 @test(modes_follow_the_calls)
    #[must_use]
    pub const fn answer(&self) -> i32 {
        match &self.taken {
            Some((_, taken)) => taken.hits,
            None => 0,
        }
    }
}

/// 選択の状態。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Selection {
    /// 渡されたバッファ。
    buffer: Option<Buffer>,
    /// 選択の間の名前と当たり。
    picking: Option<Picking>,
    /// 渡されたフィードバックのバッファ。
    returned: Option<Returned>,
    /// フィードバックの間の記録。
    feeding: Option<Feeding>,
    /// バッファの無い選択を断られてから、次の選択を始めるまで。Windows の名前の数は決まらない値になる。
    lost: bool,
}

impl Selection {
    /// 文脈を作ったときの状態。
    pub const START: Selection = Selection { buffer: None, picking: None, returned: None, feeding: None, lost: false };

    /// 選択の間なら、名前と当たり。
    ///
    /// # 契約
    /// - 後: 描き方が GL_SELECT の間だけ値がある @test(modes_follow_the_calls)
    pub const fn picking(&mut self) -> Option<&mut Picking> {
        self.picking.as_mut()
    }

    /// 選択の間か。
    ///
    /// # 契約
    /// - 後: [`Selection::picking`] に値があるか @test(modes_follow_the_calls)
    #[must_use]
    pub const fn is_selecting(&self) -> bool {
        self.picking.is_some()
    }

    /// フィードバックの間なら、その記録。
    ///
    /// # 契約
    /// - 後: 描き方が GL_FEEDBACK の間だけ値がある @test(feedback_follows_the_calls)
    pub const fn feeding(&mut self) -> Option<&mut Feeding> {
        self.feeding.as_mut()
    }

    /// 描く代わりに当たりか記録を取る間か。
    ///
    /// # 契約
    /// - 後: 描き方が GL_RENDER でないか @test(feedback_follows_the_calls)
    #[must_use]
    pub const fn is_diverting(&self) -> bool {
        self.picking.is_some() || self.feeding.is_some()
    }

    /// GL_RENDER_MODE の値。
    ///
    /// # 契約
    /// - 後: 選択の間は GL_SELECT、フィードバックの間は GL_FEEDBACK、他は GL_RENDER @test(modes_follow_the_calls) @test(feedback_follows_the_calls)
    #[must_use]
    pub const fn mode(&self) -> u32 {
        if self.is_selecting() {
            SELECT
        } else if self.feeding.is_some() {
            FEEDBACK
        } else {
            RENDER
        }
    }

    /// glFeedbackBuffer で渡されたバッファ。
    ///
    /// # 契約
    /// - 後: 最後に受け付けたもの。渡されていなければ `None` @test(feedback_follows_the_calls)
    #[must_use]
    pub const fn returned(&self) -> Option<Returned> {
        self.returned
    }

    /// glFeedbackBuffer。
    ///
    /// # Errors
    ///
    /// フィードバックの間と、知らない型と、負の数。
    ///
    /// # 契約
    /// - 拒む: フィードバックの間は [`GlError::InvalidOperation`]、次に知らない型は [`GlError::InvalidEnum`]、次に負の数は [`GlError::InvalidValue`] @test(feedback_follows_the_calls)
    /// - 失敗: 何も変えない @test(feedback_follows_the_calls)
    pub fn take_back(&mut self, Offered { size, kind, at }: Offered) -> Result<(), GlError> {
        if self.feeding.is_some() {
            return Err(GlError::InvalidOperation);
        }
        let layout = Layout::new(kind).ok_or(GlError::InvalidEnum)?;
        let Ok(size) = usize::try_from(size) else { return Err(GlError::InvalidValue) };
        self.returned = Some(Returned { buffer: Buffer { at, size }, layout });
        Ok(())
    }

    /// GL_NAME_STACK_DEPTH の値。
    ///
    /// # 契約
    /// - 拒む: バッファの無い選択を断られた後は `None`
    /// - 後: 積んだ名前の数。選択の間でなければ 0 @test(modes_follow_the_calls)
    #[must_use]
    pub const fn depth(&self) -> Option<usize> {
        match (&self.picking, self.lost) {
            (_, true) => None,
            (Some(picking), false) => Some(picking.depth()),
            (None, false) => Some(0),
        }
    }

    /// glSelectBuffer で渡された番地と語の数。渡されていなければ 0。
    ///
    /// # 契約
    /// - 後: 最後に受け付けたバッファ @test(modes_follow_the_calls)
    #[must_use]
    pub fn buffer(&self) -> Buffer {
        self.buffer.absent(Absent::Unset, Buffer { at: 0, size: 0 })
    }

    /// glSelectBuffer。
    ///
    /// # Errors
    ///
    /// 選択の間と、負の数。
    ///
    /// # 契約
    /// - 拒む: 選択の間は [`GlError::InvalidOperation`]、負の数は [`GlError::InvalidValue`] @test(modes_follow_the_calls)
    /// - 失敗: 何も変えない @test(modes_follow_the_calls)
    pub fn give(&mut self, size: i32, at: u32) -> Result<(), GlError> {
        if self.is_selecting() {
            return Err(GlError::InvalidOperation);
        }
        let Ok(size) = usize::try_from(size) else { return Err(GlError::InvalidValue) };
        self.buffer = Some(Buffer { at, size });
        Ok(())
    }

    /// 名前の積み場の呼び出し。選択の間でなければ何もしない。
    ///
    /// # Errors
    ///
    /// [`Picking::name`] の断り。
    ///
    /// # 契約
    /// - 後: 選択の間は [`Picking::name`] @test(modes_follow_the_calls)
    pub fn name(&mut self, op: NameOp) -> Result<(), GlError> {
        match &mut self.picking {
            Some(picking) => picking.name(op),
            None => Ok(()),
        }
    }

    /// glRenderMode。
    ///
    /// # Errors
    ///
    /// 知らない描き方と、バッファを渡していない描き方。
    ///
    /// # 契約
    /// - 拒む: 知らない語は [`GlError::InvalidEnum`]、バッファの無い GL_SELECT と GL_FEEDBACK は [`GlError::InvalidOperation`] @test(modes_follow_the_calls) @test(feedback_follows_the_calls)
    /// - 後: 選択やフィードバックを終えたなら、その記録。GL_SELECT は空の名前で、GL_FEEDBACK は空の記録で始める @test(modes_follow_the_calls) @test(feedback_follows_the_calls)
    pub fn switch(&mut self, mode: u32) -> Result<Switched, GlError> {
        let (picking, feeding) = match (mode, self.buffer, self.returned) {
            (RENDER, _, _) => (None, None),
            (SELECT, Some(buffer), _) => (Some(Picking::new(buffer.size)), None),
            (SELECT, None, _) => {
                self.lost = true;
                return Err(GlError::InvalidOperation);
            }
            (FEEDBACK, _, Some(returned)) => (None, Some(Feeding::new(returned.layout, returned.buffer.size))),
            (FEEDBACK, _, None) => return Err(GlError::InvalidOperation),
            _ => return Err(GlError::InvalidEnum),
        };
        self.lost &= picking.is_none();
        let (selected, back) = (self.buffer().at, self.returned.map(|returned| returned.buffer.at));
        let picked = core::mem::replace(&mut self.picking, picking).map(|picking| (selected, picking.finish()));
        let fed = core::mem::replace(&mut self.feeding, feeding).zip(back).map(|(feeding, at)| (at, feeding.finish()));
        Ok(Switched { taken: picked.or(fed) })
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use crate::select::Offered;
    use super::{FEEDBACK, RENDER, SELECT, Selection};
    use crate::error::GlError;
    use crate::select::NameOp;

    proptest! {
        /// 受け付けたバッファへの選択を終えると、積んだ名前の当たりが返る。
        #[test]
        fn modes_follow_the_calls(size in 4i32..64, name in any::<u32>(), depth in any::<u32>(), other in 0u32..0x1c00) {
            let mut selection = Selection::START;
            prop_assert_eq!(selection.switch(SELECT), Err(GlError::InvalidOperation));
            prop_assert_eq!((selection.depth(), selection.mode()), (None, RENDER));
            prop_assert_eq!(selection.give(size.wrapping_neg(), 8), Err(GlError::InvalidValue));
            prop_assert_eq!(selection.name(NameOp::Pop), Ok(()));
            prop_assert_eq!(selection.give(size, 8), Ok(()));
            prop_assert_eq!(selection.switch(SELECT).map(|left| left.answer()), Ok(0));
            prop_assert_eq!((selection.depth(), selection.mode(), selection.buffer().at), (Some(0), SELECT, 8));
            prop_assert_eq!(selection.give(size, 8), Err(GlError::InvalidOperation));
            prop_assert_eq!(selection.switch(FEEDBACK), Err(GlError::InvalidOperation));
            prop_assert_eq!(selection.switch(other), Err(GlError::InvalidEnum));
            prop_assert_eq!(selection.name(NameOp::Push(name)), Ok(()));
            selection.picking().unwrap().touch(depth);
            let left = selection.switch(RENDER).unwrap();
            prop_assert_eq!(left.answer(), 1);
            prop_assert_eq!(left.taken.map(|(at, taken)| (at, taken.words)), Some((8, vec![1, depth, depth, name])));
            prop_assert!(!selection.is_selecting() && selection.picking().is_none());
        }
    }

    proptest! {
        /// フィードバックを終えると、書いた語の数が返り、型と数の誤りは何も変えない。
        #[test]
        fn feedback_follows_the_calls(size in 0i32..8, kind in 0x600u32..=0x604, bad in 0u32..0x600) {
            let mut selection = Selection::START;
            prop_assert_eq!(selection.switch(FEEDBACK), Err(GlError::InvalidOperation));
            prop_assert_eq!(selection.take_back(Offered { size: -1, kind: bad, at: 4 }), Err(GlError::InvalidEnum));
            prop_assert_eq!(selection.take_back(Offered { size: -1, kind, at: 4 }), Err(GlError::InvalidValue));
            prop_assert_eq!((selection.returned(), selection.is_diverting()), (None, false));
            prop_assert_eq!(selection.take_back(Offered { size, kind, at: 4 }), Ok(()));
            prop_assert_eq!(selection.switch(FEEDBACK).map(|left| left.answer()), Ok(0));
            prop_assert_eq!((selection.mode(), selection.is_diverting(), selection.is_selecting()), (FEEDBACK, true, false));
            prop_assert_eq!(selection.take_back(Offered { size, kind, at: 4 }), Err(GlError::InvalidOperation));
            selection.feeding().unwrap().value(1.0);
            let left = selection.switch(RENDER).unwrap();
            prop_assert_eq!(left.answer(), if size == 0 { -1 } else { 1 });
            prop_assert_eq!(left.taken.map(|(at, _)| at), Some(4));
        }
    }
}
