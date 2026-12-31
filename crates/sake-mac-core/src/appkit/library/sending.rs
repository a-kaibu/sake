//! 次に送るメッセージをホストに聞くメソッドの一覧。

/// メッセージを送るメソッド。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sending {
    /// `-[NSApplication run]`
    Run,
    /// `-[NSApplication terminate:]`
    Terminate,
    /// `-[NSApplication finishLaunching]`
    FinishLaunching,
    /// `-[NSWindow performClose:]`。閉じてよいかを聞くものがあれば、それを送る。
    PerformClose,
    /// `performClose:` の問いの答え。
    ShouldClose,
    /// `-[NSButton performClick:]`
    PerformClick,
    /// `-[NSMenu performActionForItemAtIndex:]`
    PerformItem,
    /// `-[NSNotificationCenter postNotificationName:object:]` の次の配り先。
    Post,
    /// イベントの取り出しが、次に送るもの。送るものが無ければ、答えのイベント。
    Await,
    /// `-[NSApplication sendEvent:]`
    SendEvent,
    /// 走っているパネルが、次に送るもの。送るものが無ければ、`runModal` の答え。
    Modal,
    /// 読んでいる nib が、次に送るもの。送るものが無ければ、読み込みの答え。
    Nib,
}
