//! 標準入出力のパイプの時刻。

use sake_files::{Time, Times};

/// 標準入力と標準出力のパイプの時刻。標準入力の書く側は別のプロセスなので、書いた時刻は、届いたのを初めて見た時とする。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StandardPipe {
    /// 最後に読もうとした時刻。
    pub(super) read: Time,
    /// 最後に届いた時刻。1970 年の始まり (0) と、まだ時刻を見ていない状態を分ける。
    written: Option<Time>,
    /// 届いたものを全て読んだ。
    pub(super) drained: bool,
    /// 標準出力と標準エラー出力のパイプを作った時刻。
    made: Option<Time>,
    /// 最後にそこへ書いた時刻。
    sent: Time,
}

impl StandardPipe {
    /// `now` に、届いて待っているものを見た。
    pub(super) fn seen(&mut self, now: Time) {
        self.times(now);
        if self.drained {
            self.written = Some(now);
        }
        self.drained = false;
    }

    /// 読む側の時刻 (XNU の `pipe_stat`)。何も届いていなければ、作った時刻の代わりに `now`。
    pub(super) fn times(&mut self, now: Time) -> Times {
        let written = *self.written.get_or_insert_with(|| {
            self.read = now;
            self.drained = true;
            now
        });
        Times { accessed: self.read, modified: written, changed: written, born: Time::default() }
    }

    /// `now` に、書く側へ書いた。
    pub(super) fn send(&mut self, now: Time) {
        self.sent_times(now);
        self.sent = now;
    }

    /// 書く側の時刻 (ファイルの層のパイプと同じく、読んだ時刻は作った時刻)。まだ作った時刻が無ければ `now`。
    pub(super) fn sent_times(&mut self, now: Time) -> Times {
        let made = *self.made.get_or_insert_with(|| {
            self.sent = now;
            now
        });
        Times { accessed: made, modified: self.sent, changed: self.sent, born: Time::default() }
    }
}

#[cfg(test)]
mod tests;
