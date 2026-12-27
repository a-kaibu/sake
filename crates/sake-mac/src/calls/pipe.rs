//! 標準入出力のパイプの時刻。

use sake_files::{Time, Times};

/// 標準入力と標準出力のパイプの時刻。標準入力の書く側は別のプロセスなので、書いた時刻は、届いたのを初めて見た時とする。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StandardPipe {
    /// 最後に読もうとした時刻。
    pub(super) read: Time,
    /// 最後に届いた時刻。
    pub(super) written: Time,
    /// 届いたものを全て読んだ。
    pub(super) drained: bool,
    /// 標準出力と標準エラー出力のパイプを作った時刻。
    pub(super) made: Time,
    /// 最後にそこへ書いた時刻。
    pub(super) sent: Time,
}

impl StandardPipe {
    /// `now` に、届いて待っているものを見た。
    pub(super) fn seen(&mut self, now: Time) {
        if self.written == Time::default() {
            (self.read, self.written) = (now, now);
        } else if self.drained {
            self.written = now;
        }
        self.drained = false;
    }

    /// 読む側の時刻 (XNU の `pipe_stat`)。何も届いていなければ、作った時刻の代わりに `now`。
    pub(super) fn times(&mut self, now: Time) -> Times {
        if self.written == Time::default() {
            (self.read, self.written) = (now, now);
            self.drained = true;
        }
        Times { accessed: self.read, modified: self.written, changed: self.written, born: Time::default() }
    }

    /// `now` に、書く側へ書いた。
    pub(super) fn send(&mut self, now: Time) {
        self.sent_times(now);
        self.sent = now;
    }

    /// 書く側の時刻 (ファイルの層のパイプと同じく、読んだ時刻は作った時刻)。まだ作った時刻が無ければ `now`。
    pub(super) fn sent_times(&mut self, now: Time) -> Times {
        if self.made == Time::default() {
            (self.made, self.sent) = (now, now);
        }
        Times { accessed: self.made, modified: self.sent, changed: self.sent, born: Time::default() }
    }
}
