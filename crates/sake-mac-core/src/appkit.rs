//! AppKit のアプリ: デリゲートに知らせる順番 ([`Lifecycle`]) と、窓と部品の状態 ([`views::Screen`])。
//!
//! 順番と初めの値は macOS 26 の記録 (`guest/mac/golden/launch.stdout` と `appkit.stdout`)。

pub mod blocks;
pub mod bundle;
pub mod events;
pub mod fonts;
pub mod library;
pub mod menus;
pub mod nib;
pub mod notifications;
pub mod range;
pub mod scene;
pub mod screen;
pub mod timers;
pub mod views;

/// アプリが送るメッセージ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Notice {
    /// デリゲートの `applicationWillFinishLaunching:`
    WillFinishLaunching,
    /// デリゲートの `applicationDidFinishLaunching:`
    DidFinishLaunching,
    /// デリゲートの `applicationShouldTerminateAfterLastWindowClosed:`
    AskAfterLastWindow,
    /// アプリの `terminate:`
    Terminate,
    /// デリゲートの `applicationWillTerminate:`
    WillTerminate,
}

/// どこまで知らせたか。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Stage {
    #[default]
    Fresh,
    Launching,
    Launched,
    Terminating,
}

/// 最後の窓を閉じたことの扱い。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Closing {
    #[default]
    Open,
    /// 閉じた。起動し終えた `run` が聞く。
    Closed,
    /// 終えるかを聞いて、答えを待っている。
    Asked,
}

/// `run` の回り具合。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Running {
    #[default]
    Never,
    Going,
    /// `stop:` を受けた。次に操作を一つ送り終えたら `run` は戻る。
    Stopping,
    Stopped,
}

/// アプリの一生の状態。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Lifecycle {
    stage: Stage,
    closing: Closing,
    running: Running,
    /// 操作を一つ送った。
    dispatched: bool,
}

impl Lifecycle {
    /// まだ何も知らせていない状態。
    #[must_use]
    pub const fn new() -> Self {
        Self { stage: Stage::Fresh, closing: Closing::Open, running: Running::Never, dispatched: false }
    }

    /// 見えている最後の窓を閉じた。
    ///
    /// # 契約
    /// - 後: 起動し終えた `run` が一度聞く @test(sake-mac-core appkit::tests::closing_the_last_window_is_asked_once)
    pub const fn closed_last_window(&mut self) {
        self.closing = Closing::Closed;
    }

    /// `run` に入ったことがあるか。
    #[must_use]
    pub const fn ran(self) -> bool {
        !matches!(self.running, Running::Never)
    }

    /// `isRunning` の答え。
    #[must_use]
    pub const fn running(self) -> bool {
        matches!(self.running, Running::Going)
    }

    /// `stop:`。`run` に入る前なら偽で、何も変えない (測っていない)。
    ///
    /// # 契約
    /// - 後: `run` は、次に操作を一つ送り終えるまで戻らない @test(sake-mac-core appkit::tests::stop_returns_after_the_next_event)
    pub const fn stop(&mut self) -> bool {
        match self.running {
            Running::Never => false,
            Running::Going => {
                self.running = Running::Stopping;
                true
            }
            Running::Stopping | Running::Stopped => true,
        }
    }

    /// 操作を一つ取り出して送る。
    pub const fn dispatch(&mut self) {
        self.dispatched = true;
    }

    /// 送るものが途切れた。`run` が戻るなら真。
    ///
    /// # 契約
    /// - 後: `stop:` の後に操作を送り終えていれば一度だけ真 @test(sake-mac-core appkit::tests::stop_returns_after_the_next_event)
    pub const fn returns(&mut self) -> bool {
        let returns = self.dispatched && matches!(self.running, Running::Stopping);
        self.dispatched = false;
        if returns {
            self.running = Running::Stopped;
        }
        returns
    }

    /// `finishLaunching` が次に送るもの。`applicationWillFinishLaunching:` だけで、送り終えたら `None`。
    ///
    /// # 契約
    /// - 後: 起動の知らせは、`run`・取り出しと合わせて一度ずつ @test(sake-mac-core appkit::tests::each_notice_comes_once)
    pub const fn launch(&mut self) -> Option<Notice> {
        if matches!(self.stage, Stage::Fresh) {
            self.stage = Stage::Launching;
            return Some(Notice::WillFinishLaunching);
        }
        None
    }

    /// `finishLaunching` の後の初めの取り出しが送る `applicationDidFinishLaunching:`。
    ///
    /// # 契約
    /// - 後: `launch` の後に一度だけ @test(sake-mac-core appkit::tests::each_notice_comes_once)
    pub const fn launched(&mut self) -> Option<Notice> {
        if matches!(self.stage, Stage::Launching) {
            self.stage = Stage::Launched;
            return Some(Notice::DidFinishLaunching);
        }
        None
    }

    /// `run` が次に送るもの。`yes` は直前に送ったものの答え (BOOL)。送るものが無ければ `None`。
    ///
    /// # 契約
    /// - 後: `WillFinishLaunching`、`DidFinishLaunching` の順に一度ずつ @test(sake-mac-core appkit::tests::each_notice_comes_once)
    /// - 後: 閉じたら一度だけ聞き、答えが真なら `Terminate` @test(sake-mac-core appkit::tests::closing_the_last_window_is_asked_once)
    pub const fn run(&mut self, yes: bool) -> Option<Notice> {
        if matches!(self.running, Running::Never | Running::Stopped) {
            self.running = Running::Going;
        }
        if matches!(self.closing, Closing::Asked) {
            self.closing = Closing::Open;
            if yes {
                return Some(Notice::Terminate);
            }
        }
        let (next, notice) = match (self.stage, self.closing) {
            (Stage::Fresh, _) => (Stage::Launching, Some(Notice::WillFinishLaunching)),
            (Stage::Launching, _) => (Stage::Launched, Some(Notice::DidFinishLaunching)),
            (Stage::Launched, Closing::Closed) => {
                self.closing = Closing::Asked;
                (Stage::Launched, Some(Notice::AskAfterLastWindow))
            }
            (Stage::Launched, Closing::Open | Closing::Asked) => (Stage::Launched, None),
            (Stage::Terminating, _) => (Stage::Terminating, None),
        };
        self.stage = next;
        notice
    }

    /// `terminate:` が次に送るもの。送り終えたら `None` で、プロセスを終える。
    ///
    /// # 契約
    /// - 後: `WillTerminate` を一度だけ。その後は起動の知らせも無い @test(sake-mac-core appkit::tests::each_notice_comes_once)
    pub const fn terminate(&mut self) -> Option<Notice> {
        let notice = match self.stage {
            Stage::Fresh | Stage::Launching | Stage::Launched => Some(Notice::WillTerminate),
            Stage::Terminating => None,
        };
        self.stage = Stage::Terminating;
        notice
    }
}

#[cfg(test)]
mod tests;
