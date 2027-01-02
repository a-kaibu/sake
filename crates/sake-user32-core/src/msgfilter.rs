//! 取り出すメッセージの選び方 (GetMessageA・PeekMessageA の hwnd・first・last)。

#[cfg(kani)]
mod proofs;

use sake_save::Save;
use sake_winapi::args::Hwnd;

use crate::changes::MessageRange;

/// 取り出すメッセージの選び方。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Filter {
    /// 宛先。
    pub target: Target,
    /// 番号の範囲。上限 0 は上限なし、逆順は両端を含む区間の外側。`None` なら全て。
    pub range: Option<(u32, u32)>,
}

/// 取り出すメッセージの宛先。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Target {
    /// 全て (hwnd が NULL)。
    Any,
    /// スレッドへのメッセージだけ (hwnd が -1)。
    Thread,
    /// このウィンドウへのメッセージだけ。
    Window(Hwnd),
}

impl Filter {
    /// `first`・`last` から作る。両方 0 なら全ての番号。
    ///
    /// # 契約
    /// - 後: `first` と `last` が両方 0 なら全ての番号、他は指定した両端の順を保つ @kani(user_message_filter)
    #[must_use]
    pub const fn new(target: Target, range: MessageRange) -> Filter {
        let MessageRange { first, last } = range;
        Filter { target, range: if first == 0 && last == 0 { None } else { Some((first, last)) } }
    }

    /// `hwnd` 宛ての `message` を選ぶか。
    ///
    /// # 契約
    /// - 後: 宛先と番号の範囲の両方に合うか。上限 0 は下限以上。逆順は閉区間の外側、順方向は閉区間の内側 @kani(user_message_filter)
    #[must_use]
    pub const fn accepts(&self, hwnd: Hwnd, message: u32) -> bool {
        let target = match self.target {
            Target::Any => true,
            Target::Thread => hwnd.0 == 0,
            Target::Window(window) => window.0 == hwnd.0,
        };
        let range = match self.range {
            None => true,
            Some((first, last)) => MessageRange { first, last }.holds(message),
        };
        target && range
    }
}
