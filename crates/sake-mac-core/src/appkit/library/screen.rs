//! `NSScreen` のメソッドの表と、画面を覆う CoreGraphics の関数。

use super::{Assembly, Method, Methods, methods};
use crate::appkit::screen::{NOTHING_CAPTURED, SHIELDING};

/// CoreGraphics のインストール名。その関数は AppKit の頁にある。
pub const COREGRAPHICS: &[u8] = b"/System/Library/Frameworks/CoreGraphics.framework/Versions/A/CoreGraphics";

/// `NSScreen` のメソッド。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScreenMethod {
    /// `+screens`
    Screens,
    /// `+mainScreen`
    Main,
    /// `-frame`
    Frame,
    /// `-visibleFrame`
    Visible,
    /// `-backingScaleFactor`
    Scale,
}

/// インスタンスメソッドと、クラスメソッドの表。
pub(super) fn tables(assembly: &mut Assembly) -> [Methods; 2] {
    let mut ask = |method| assembly.ask(Method::Screen(method));
    [
        methods([(b"frame", ask(ScreenMethod::Frame)), (b"visibleFrame", ask(ScreenMethod::Visible)), (b"backingScaleFactor", ask(ScreenMethod::Scale))]),
        methods([(b"screens", ask(ScreenMethod::Screens)), (b"mainScreen", ask(ScreenMethod::Main))]),
    ]
}

/// CoreGraphics の関数の名前と番地。
pub(super) fn functions(assembly: &mut Assembly) -> [(&'static [u8], u64); 2] {
    let mut answering = |value: u32| {
        let at = assembly.code.begin();
        // mov eax, value ; ret
        assembly.code.put(&[0xB8]);
        assembly.code.put(&value.to_le_bytes());
        assembly.code.put(&[0xC3]);
        at
    };
    [(b"_CGShieldingWindowLevel", answering(SHIELDING)), (b"_CGReleaseAllDisplays", answering(NOTHING_CAPTURED))]
}
