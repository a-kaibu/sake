//! ファイルとディレクトリとパイプの時刻。今の時刻は OS の層が [`crate::Files::set_now`] で渡す。

/// 1970 年 1 月 1 日 0 時 (UTC) からの時刻。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Time {
    /// 秒。
    pub seconds: i64,
    /// 秒の中のナノ秒 (10 億より小さい)。
    pub nanos: u32,
}

/// 時刻の一つへの頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stamp {
    /// 変えない。
    Keep,
    /// 今の時刻にする。
    Now,
    /// この時刻にする。
    At(Time),
}

/// 時刻を変える頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Touch {
    /// 読んだ時刻。
    pub accessed: Stamp,
    /// 内容を変えた時刻。
    pub modified: Stamp,
}

impl Touch {
    /// どちらも今の時刻にする。
    pub const NOW: Touch = Touch { accessed: Stamp::Now, modified: Stamp::Now };
}

/// 一日の秒。
const DAY: i64 = 24 * 60 * 60;

/// ものの時刻。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Times {
    /// 読んだ時刻。
    pub accessed: Time,
    /// 内容を変えた時刻。
    pub modified: Time,
    /// 内容か状態を変えた時刻。
    pub changed: Time,
    /// 作った時刻。
    pub born: Time,
}

impl Times {
    /// `now` に作ったものの時刻。
    ///
    /// # 契約
    /// - 後: 四つとも `now` @test(times_match_linux)
    pub(crate) const fn new(now: Time) -> Times {
        Times { accessed: now, modified: now, changed: now, born: now }
    }

    /// 読んだことを残す (Linux の relatime)。
    ///
    /// # 契約
    /// - 後: 読んだ時刻が、変えた時刻のどちらかより新しくないか、一日以上前なら `now` になる @test(times_match_linux)
    /// - 変える: self
    pub(crate) fn note_read(&mut self, now: Time) {
        let old = now.seconds.saturating_sub(self.accessed.seconds) >= DAY;
        if self.accessed <= self.modified || self.accessed <= self.changed || old {
            self.accessed = now;
        }
    }

    /// 頼まれた時刻にする。
    ///
    /// # 契約
    /// - 後: 読んだ時刻と変えた時刻は `touch` の通り、状態を変えた時刻は `now` @test(touching_matches_linux)
    /// - 変える: self
    pub(crate) const fn touch(&mut self, touch: Touch, now: Time) {
        match touch.accessed {
            Stamp::Keep => {}
            Stamp::Now => self.accessed = now,
            Stamp::At(time) => self.accessed = time,
        }
        match touch.modified {
            Stamp::Keep => {}
            Stamp::Now => self.modified = now,
            Stamp::At(time) => self.modified = time,
        }
        self.changed = now;
    }

    /// 内容を変えたことを残す。
    ///
    /// # 契約
    /// - 後: 変えた時刻の二つが `now` @test(times_match_linux)
    /// - 変える: self
    pub(crate) const fn note_write(&mut self, now: Time) {
        self.modified = now;
        self.changed = now;
    }
}
