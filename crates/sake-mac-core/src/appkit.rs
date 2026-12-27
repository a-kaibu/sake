//! AppKit のアプリ: デリゲートに知らせる順番 ([`Lifecycle`]) と、窓と部品の状態 ([`views::Screen`])。
//!
//! 順番と初めの値は macOS 26 の記録 (`guest/mac/golden/launch.stdout` と `appkit.stdout`)。

pub mod library;
pub mod scene;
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

/// アプリの一生の状態。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Lifecycle {
    stage: Stage,
    closing: Closing,
    /// `run` に入った。
    ran: bool,
}

impl Lifecycle {
    /// まだ何も知らせていない状態。
    ///
    /// 篩型で絞らない: 値を取らない
    #[must_use]
    pub const fn new() -> Self {
        Self { stage: Stage::Fresh, closing: Closing::Open, ran: false }
    }

    /// 見えている最後の窓を閉じた。
    ///
    /// # 契約
    /// - 後: 起動し終えた `run` が一度聞く @test(sake-mac-core appkit::tests::closing_the_last_window_is_asked_once)
    /// - 変える: self
    pub const fn closed_last_window(&mut self) {
        self.closing = Closing::Closed;
    }

    /// `run` に入ったことがあるか。
    ///
    /// 篩型で絞らない: どの状態でも
    #[must_use]
    pub const fn ran(self) -> bool {
        self.ran
    }

    /// `finishLaunching` が次に送るもの。起動の知らせだけで、送り終えたら `None`。
    ///
    /// # 契約
    /// - 後: 起動の知らせは、`run` と合わせて一度ずつ @test(sake-mac-core appkit::tests::each_notice_comes_once)
    /// - 変える: self
    pub const fn launch(&mut self) -> Option<Notice> {
        let (next, notice) = match self.stage {
            Stage::Fresh => (Stage::Launching, Some(Notice::WillFinishLaunching)),
            Stage::Launching => (Stage::Launched, Some(Notice::DidFinishLaunching)),
            Stage::Launched => (Stage::Launched, None),
            Stage::Terminating => (Stage::Terminating, None),
        };
        self.stage = next;
        notice
    }

    /// `run` が次に送るもの。`yes` は直前に送ったものの答え (BOOL)。送るものが無ければ `None`。
    ///
    /// # 契約
    /// - 後: `WillFinishLaunching`、`DidFinishLaunching` の順に一度ずつ @test(sake-mac-core appkit::tests::each_notice_comes_once)
    /// - 後: 閉じたら一度だけ聞き、答えが真なら `Terminate` @test(sake-mac-core appkit::tests::closing_the_last_window_is_asked_once)
    /// - 変える: self
    pub const fn run(&mut self, yes: bool) -> Option<Notice> {
        self.ran = true;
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
    /// - 変える: self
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
