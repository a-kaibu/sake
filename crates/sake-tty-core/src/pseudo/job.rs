//! 制御端末とジョブ制御の判断。端末はセッションと前面のプロセスグループを覚え、後ろのグループの読み書きを
//! 止めるか断るかを決める。

use super::{Local, Pseudo};

/// 端末を制御端末にしているセッション。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Controlling {
    /// セッションの番号。
    pub session: u32,
    /// 前面のプロセスグループ。
    pub foreground: u32,
}

/// 制御端末へのすること。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Access {
    /// 読む。
    Read,
    /// 書く (`TOSTOP` のときだけ調べる)。
    Write,
    /// 設定や前面のグループを替える。
    Change,
}

/// 呼んだプロセスの立場。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Caller {
    /// プロセスグループ。
    pub group: u32,
    /// 届くはずのシグナル (読みは SIGTTIN、他は SIGTTOU) を、無視するか止めている。
    pub deaf: bool,
    /// グループに、外で見ている親が居ない。
    pub orphaned: bool,
}

/// してよいかの答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// してよい。
    Allowed,
    /// 呼んだグループに SIGTTIN (読み) か SIGTTOU を送り、続いてからやり直す。
    Signal,
    /// `EIO`。
    Refused,
}

impl Pseudo {
    /// この端末を制御端末にしているセッション。
    #[must_use]
    pub const fn controlling(&self) -> Option<Controlling> {
        self.controlling
    }

    /// `controlling` の制御端末にするか、外す。外したら、それまでの持ち主。
    ///
    /// # 契約
    /// - 後: [`Pseudo::controlling`] は `controlling` @test(sake-tty-core pseudo::job::tests::the_foreground_group_may_do_anything)
    pub const fn set_controlling(&mut self, controlling: Option<Controlling>) -> Option<Controlling> {
        std::mem::replace(&mut self.controlling, controlling)
    }

    /// この端末を制御端末にするプロセス (`caller`) が `access` をしてよいか。
    ///
    /// # 契約
    /// - 後: 前面のグループは何でもできる。後ろのグループは、読みなら無視か親無しで EIO、他は SIGTTIN。書きと変更は無視なら通り、親無しで EIO、他は SIGTTOU @test(sake-tty-core pseudo::job::tests::the_foreground_group_may_do_anything)
    #[must_use]
    pub const fn check(&self, access: Access, caller: Caller) -> Verdict {
        let Some(controlling) = self.controlling else { return Verdict::Allowed };
        let background = controlling.foreground != caller.group;
        let checked = match access {
            Access::Read | Access::Change => background,
            Access::Write => background && self.termios.local(Local::STOP_BACKGROUND_WRITES),
        };
        if !checked {
            return Verdict::Allowed;
        }
        match access {
            Access::Read if caller.deaf || caller.orphaned => Verdict::Refused,
            Access::Write | Access::Change if caller.deaf => Verdict::Allowed,
            Access::Write | Access::Change if caller.orphaned => Verdict::Refused,
            Access::Read | Access::Write | Access::Change => Verdict::Signal,
        }
    }
}

#[cfg(test)]
mod tests;
