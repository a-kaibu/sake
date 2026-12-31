//! 自分でイベントを取り出すアプリのメソッドの表: `NSApplication` の取り出しと送り、`NSEvent`、`NSDate`。

use super::{Assembly, Method, Methods, Sending, methods};

/// `assembly` にメソッドの呼び口を置いた表。
pub(super) struct Tables {
    /// `NSApplication` に足すメソッド。
    pub(super) application: Methods,
    /// `NSEvent`
    pub(super) event: Methods,
    /// `NSDate` のクラスメソッド。
    pub(super) date_class: Methods,
}

/// 表を作る。
pub(super) fn tables(assembly: &mut Assembly) -> Tables {
    let application = methods([
        (b"nextEventMatchingMask:untilDate:inMode:dequeue:", assembly.awaiting()),
        (b"sendEvent:", assembly.send_with_fourth(Method::Sending(Sending::SendEvent))),
        (b"updateWindows", assembly.ask(Method::Events(EventMethod::UpdateWindows))),
    ]);
    let event = methods([
        (b"type", assembly.ask(Method::Events(EventMethod::Type))),
        (b"modifierFlags", assembly.ask(Method::Events(EventMethod::ModifierFlags))),
        (b"locationInWindow", assembly.ask(Method::Events(EventMethod::Location))),
    ]);
    let date_class = methods([
        (b"distantPast", assembly.ask(Method::Date(DateMethod::Past))),
        (b"distantFuture", assembly.ask(Method::Date(DateMethod::Future))),
        (b"dateWithTimeIntervalSinceNow:", assembly.ask(Method::Date(DateMethod::SinceNow))),
    ]);
    Tables { application, event, date_class }
}

/// `NSEvent` と、イベントの取り出しのメソッド。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EventMethod {
    /// `-[NSApplication nextEventMatchingMask:untilDate:inMode:dequeue:]` の始め。
    Next,
    /// `-[NSApplication updateWindows]`
    UpdateWindows,
    /// `-[NSEvent type]`
    Type,
    /// `-[NSEvent modifierFlags]`
    ModifierFlags,
    /// `-[NSEvent locationInWindow]`
    Location,
}

/// `NSDate` のクラスメソッド。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DateMethod {
    /// `+distantPast`
    Past,
    /// `+distantFuture`
    Future,
    /// `+dateWithTimeIntervalSinceNow:`
    SinceNow,
}
