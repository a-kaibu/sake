//! 押しの扱いの途中で持つもの。

use sake_geom::Point;
use sake_save::Save;
use sake_winapi::args::Hwnd;
use sake_winapi::step::Step;

use super::super::ItemId;
use super::super::metrics::hit;
use super::{Call, Message, Next, Stepped};

const LEFT_DOUBLE: u32 = 0x0203;
pub(super) const RIGHT_DOWN: u32 = 0x0204;

/// 押しの扱いの、次に答えを待つ所。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) enum Stage {
    /// SetFocus が戻った。
    Focused,
    /// 焦点を移した後の窓の様子が届いた。
    Refocused,
    /// SetCapture か WaitMessage が戻った。
    Captured,
    /// 押した点を画面の座標にした。
    Located,
    /// PeekMessageW が戻った。
    Peeked,
    /// 待ちの間に届いたマウス以外のメッセージを配った (PostQuitMessage なら投函し直した)。
    Dispatched,
    /// ReleaseCapture が戻った。真は引きずり。
    Released(bool),
    /// 待ち終えた後の窓の様子が届いた。
    Ready(bool),
    /// 引きずりの知らせが戻った。
    Dragged,
    /// 押しの知らせが戻った。
    Told,
    /// 様子が届いた。値は知らせの戻り値。
    Answered(u32),
    /// GetMessagePos が戻った。
    Positioned,
    /// 焦点を移し終えたら 0。
    Ended,
}

/// 押しの扱いの途中。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Press {
    pub(super) message: Message,
    pub(super) stage: Stage,
    /// 押した所の項目と TVHT_*。
    pub(super) item: Option<ItemId>,
    pub(super) flags: u32,
    /// 押した点の画面の座標。
    pub(super) down: Option<Point<i32>>,
    /// TVS_DISABLEDRAGDROP。
    pub(super) fixed: bool,
}

impl Press {
    /// 押しを受けた窓。
    ///
    /// # 契約
    /// - 後: 窓 @test(sake::guests treemouse::the_default_host_matches_windows)
    #[must_use]
    pub const fn hwnd(&self) -> Hwnd {
        self.message.hwnd
    }

    pub(super) const fn right(&self) -> bool {
        self.message.message == RIGHT_DOWN
    }

    pub(super) const fn double(&self) -> bool {
        self.message.message == LEFT_DOUBLE
    }

    pub(super) const fn labelled(&self) -> bool {
        self.flags & hit::LABEL != 0
    }

    /// 右の押しは、ボタンでない項目の行なら、その項目を落とし先にする。
    pub(super) const fn aimed(&self) -> bool {
        self.right() && self.item.is_some() && self.flags & hit::BUTTON == 0
    }

    /// 上げか引きずりを待つ押しか: 右の押しと、名前の上の左の押し。
    pub(super) const fn waits(&self) -> bool {
        self.right() || (!self.double() && self.labelled() && !self.fixed)
    }

    pub(super) fn then(mut self, stage: Stage, call: Call) -> Stepped {
        self.stage = stage;
        Ok(Step::Ask(call, Next::Mouse(Box::new(self))))
    }
}
