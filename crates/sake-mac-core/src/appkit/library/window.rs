//! `NSWindow` のメソッドの表。

use super::{Assembly, Method, Methods, Window, methods};

/// `assembly` にメソッドの呼び口を置いて、表を返す。
pub(super) fn table(assembly: &mut Assembly) -> Methods {
    methods([
        (b"initWithContentRect:styleMask:backing:defer:", assembly.ask(Method::Window(Window::Init))),
        (b"contentView", assembly.ask(Method::Window(Window::ContentView))),
        (b"title", assembly.ask(Method::Window(Window::Title))),
        (b"setTitle:", assembly.ask(Method::Window(Window::SetTitle))),
        (b"makeKeyAndOrderFront:", assembly.ask(Method::Window(Window::OrderFront))),
        (b"isVisible", assembly.ask(Method::Window(Window::IsVisible))),
        (b"close", assembly.ask(Method::Window(Window::Close))),
        (b"center", assembly.ask(Method::Window(Window::Center))),
        (b"setIsVisible:", assembly.ask(Method::Window(Window::SetIsVisible))),
        (b"makeMainWindow", assembly.ask(Method::Window(Window::MakeMain))),
        // (key の窓かを読むメソッドは無いので、受けたときに変わるものは主な窓と同じ)
        (b"makeKeyWindow", assembly.ask(Method::Window(Window::MakeMain))),
        (b"isMainWindow", assembly.ask(Method::Window(Window::IsMain))),
        (b"makeFirstResponder:", assembly.ask(Method::Window(Window::MakeFirstResponder))),
        (b"initWithContentRect:styleMask:backing:defer:screen:", assembly.ask(Method::Window(Window::InitOnScreen))),
        (b"setContentView:", assembly.ask(Method::Window(Window::SetContentView))),
        (b"level", assembly.ask(Method::Window(Window::Level))),
        (b"setLevel:", assembly.ask(Method::Window(Window::SetLevel))),
        (b"canBecomeKeyWindow", assembly.ask(Method::Window(Window::CanBecomeKey))),
        (b"display", assembly.ask(Method::Window(Window::Display))),
        (b"setFrame:display:animate:", assembly.ask(Method::Window(Window::SetFrameAnimated))),
        (b"performClose:", assembly.closing()),
    ])
}
