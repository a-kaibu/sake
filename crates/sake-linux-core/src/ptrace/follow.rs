//! 追われているスレッドの作る子と、新しいプログラムの知らせ。

use super::Options;
use crate::pidns::Shown;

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

/// 子の作り方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Born {
    /// fork。
    Fork,
    /// vfork。
    Vfork,
    /// clone (スレッド)。
    Clone,
}

impl Born {
    /// 知らせる出来事。
    #[must_use]
    pub const fn event(self) -> Event {
        match self {
            Born::Fork => Event::Fork,
            Born::Vfork => Event::Vfork,
            Born::Clone => Event::Clone,
        }
    }
}

/// 起きた出来事と、PTRACE_GETEVENTMSG で知らせる値。番号は追う側の名前空間で見える番号。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Happening {
    /// 子を作った。後ろは子の番号。
    Born(Born, Shown),
    /// vfork の子がメモリを手放した。後ろは子の番号。
    VforkDone(Shown),
    /// 新しいプログラムになった。後ろは替わる前の番号。
    Exec(Shown),
    /// スレッドが終わる。後ろは終わりの状態の語。
    Exit(u32),
    /// seccomp の知らせ。後ろは濾過の返した値。
    Seccomp(u32),
}

impl Happening {
    /// 出来事の種類。
    #[must_use]
    pub const fn event(self) -> Event {
        match self {
            Happening::Born(born, _) => born.event(),
            Happening::VforkDone(_) => Event::VforkDone,
            Happening::Exec(_) => Event::Exec,
            Happening::Exit(_) => Event::Exit,
            Happening::Seccomp(_) => Event::Seccomp,
        }
    }

    /// PTRACE_GETEVENTMSG の値。
    #[must_use]
    pub const fn message(self) -> u32 {
        match self {
            Happening::Born(_, thread) | Happening::VforkDone(thread) | Happening::Exec(thread) => thread.number(),
            Happening::Exit(word) | Happening::Seccomp(word) => word,
        }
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
    pub report: Option<Born>,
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
        let born = if birth.vfork {
            Born::Vfork
        } else if birth.thread {
            Born::Clone
        } else {
            Born::Fork
        };
        let report = if !birth.untraced && self.events.wants(born.event()) { Some(born) } else { None };
        Following { report, traced: report.is_some() || birth.asks }
    }
}
