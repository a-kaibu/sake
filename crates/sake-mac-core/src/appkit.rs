//! AppKit のアプリの一生: デリゲートに知らせる順番。
//!
//! 順番は macOS 26 の記録 (`guest/mac/golden/launch.stdout`)。

pub mod library;

/// デリゲートに送る知らせ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Notice {
    /// `applicationWillFinishLaunching:`
    WillFinishLaunching,
    /// `applicationDidFinishLaunching:`
    DidFinishLaunching,
    /// `applicationWillTerminate:`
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

/// アプリの一生の状態。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Lifecycle {
    stage: Stage,
}

impl Lifecycle {
    /// まだ何も知らせていない状態。
    ///
    /// 篩型で絞らない: 値を取らない
    #[must_use]
    pub const fn new() -> Self {
        Self { stage: Stage::Fresh }
    }

    /// `run` が起動の途中で次に知らせること。起動し終えたら (と、終わりかけなら) `None`。
    ///
    /// # 契約
    /// - 後: `WillFinishLaunching`、`DidFinishLaunching` の順に一度ずつ @test(sake-mac-core appkit::tests::each_notice_comes_once)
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

    /// `terminate:` が次に知らせること。知らせ終えたら `None` で、プロセスを終える。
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
