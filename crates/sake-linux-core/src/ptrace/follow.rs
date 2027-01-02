//! 追われているスレッドの作る子と、新しいプログラムの知らせ。

use super::Options;

/// 追う側に知らせる出来事 (PTRACE_EVENT_*)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// fork。
    Fork,
    /// vfork。
    Vfork,
    /// clone (スレッド)。
    Clone,
    /// 新しいプログラム。
    Exec,
    /// vfork の子がメモリを手放した。
    VforkDone,
    /// スレッドの終わり。
    Exit,
    /// seccomp の濾過が SECCOMP_RET_TRACE を返した。
    Seccomp,
}

impl Event {
    /// 出来事の番号。旗の語のビットの位置でもある。
    #[must_use]
    pub const fn number(self) -> u32 {
        match self {
            Event::Fork => 1,
            Event::Vfork => 2,
            Event::Clone => 3,
            Event::Exec => 4,
            Event::VforkDone => 5,
            Event::Exit => 6,
            Event::Seccomp => 7,
        }
    }

    /// 知らせを頼む旗 (PTRACE_O_TRACE*)。
    #[must_use]
    pub const fn option(self) -> u64 {
        1 << self.number()
    }
}

/// 頼まれた知らせの旗の組。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Events(u64);

impl Events {
    /// 何も頼まれていない。
    pub const NONE: Events = Events(0);

    /// 旗の語 `bits` のうち、知らせの旗。
    ///
    /// # 契約
    /// - 後: 出来事の旗だけ @test(sake-linux-core ptrace::tests::events_follow_the_options)
    #[must_use]
    pub const fn among(bits: u64) -> Events {
        Events(bits & (Event::Fork.option() | Event::Vfork.option() | Event::Clone.option() | Event::Exec.option() | Event::VforkDone.option() | Event::Exit.option() | Event::Seccomp.option()))
    }

    /// `event` の知らせを頼まれているか。
    #[must_use]
    pub const fn wants(self, event: Event) -> bool {
        self.0 & event.option() != 0
    }
}

/// 子の作り方のうち、追う側に関わること。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Birth {
    /// スレッドを作る。
    pub thread: bool,
    /// 親が子を待つ (CLONE_VFORK)。
    pub vfork: bool,
    /// CLONE_UNTRACED。
    pub untraced: bool,
    /// CLONE_PTRACE。
    pub asks: bool,
}

/// 作った子の扱い。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Following {
    /// 親が知らせる出来事。
    pub report: Option<Event>,
    /// 子も同じ追う側に追われる。
    pub traced: bool,
}

impl Options {
    /// 追われている親が `birth` で子を作るときの扱い。
    ///
    /// # 契約
    /// - 後: CLONE_UNTRACED なら知らせず、他は vfork、スレッドの clone、fork の順に選んだ出来事を旗があれば知らせる。子は知らせるか CLONE_PTRACE なら追う @test(sake-linux-core ptrace::tests::events_follow_the_options)
    #[must_use]
    pub const fn follows(self, birth: Birth) -> Following {
        let event = if birth.vfork {
            Event::Vfork
        } else if birth.thread {
            Event::Clone
        } else {
            Event::Fork
        };
        let report = if !birth.untraced && self.events.wants(event) { Some(event) } else { None };
        Following { report, traced: report.is_some() || birth.asks }
    }
}
