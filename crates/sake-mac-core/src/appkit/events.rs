//! `run` を呼ばず自分でイベントを取り出すアプリの、イベントの形と待ち方。時刻は呼ぶ側の単調時計のナノ秒。
//!
//! macOS 26 の記録 (`guest/mac/golden/appkit-loop.stdout`): ボタンを押すと左の押し下げと離しの二つが順に返り、動作は離しを
//! `sendEvent:` に渡したときに送る。マスクに含まれない種類は返らない。`untilDate` を過ぎると nil。

use core::time::Duration;

/// 何も無い取り出しを続けてくり返すアプリを、次の取り出しまで休ませる時間。
const REST: u64 = 10_000_000;

/// 押すときに返るイベント。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// 左ボタンの押し下げ (`NSEventTypeLeftMouseDown`)。
    Down,
    /// 左ボタンの離し (`NSEventTypeLeftMouseUp`)。
    Up,
}

impl Phase {
    /// `-[NSEvent type]`。
    #[must_use]
    pub const fn number(self) -> u64 {
        match self {
            Self::Down => 1,
            Self::Up => 2,
        }
    }

    /// `NSEventMask` の `mask` がこの種類を含むか。
    ///
    /// # 契約
    /// - 後: 種類の番号のビットが立っていれば真 @test(sake-mac-core appkit::events::tests::a_mask_names_types_by_bit)
    #[must_use]
    pub const fn within(self, mask: u64) -> bool {
        let bit = match self {
            Self::Down => 1 << 1,
            Self::Up => 1 << 2,
        };
        mask & bit != 0
    }
}

/// `[NSDate dateWithTimeIntervalSinceNow:seconds]` の時刻。`now` より前は過ぎた時刻になる。
///
/// # 契約
/// - 拒む: 数でなければ `None` @test(sake-mac-core appkit::events::tests::a_date_is_so_long_after_now)
/// - 後: `seconds` 秒後 (時計の端を越えれば端) @test(sake-mac-core appkit::events::tests::a_date_is_so_long_after_now)
#[must_use]
pub fn since(now: u64, seconds: f64) -> Option<u64> {
    if seconds.is_nan() {
        return None;
    }
    // (時計に入らない長さは、端まで)
    let span = match Duration::try_from_secs_f64(seconds.abs()).map(|span| u64::try_from(span.as_nanos())) {
        Ok(Ok(nanos)) => nanos,
        Ok(Err(core::num::TryFromIntError { .. })) | Err(_) => u64::MAX,
    };
    Some(if seconds < 0.0 { now.saturating_sub(span) } else { now.saturating_add(span) })
}

/// イベントの無い取り出しを、どう答えるか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Idle {
    /// nil を返す。
    Nil,
    /// この時刻まで待ってから、もう一度見る。
    Wait(u64),
}

/// 取り出しが何も返さなかったことの記録。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Polling {
    /// 前の取り出しも何も返さなかった。
    emptied: bool,
    /// 休んでいるなら、明ける時刻。
    rest: Option<u64>,
}

/// 何も返せない取り出し。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Empty {
    /// 今の時刻。
    pub now: u64,
    /// `untilDate` の時刻。
    pub until: u64,
    /// 画面を操作する呼ぶ側がいる。
    pub interactive: bool,
}

impl Polling {
    /// イベントか動作を渡した。
    pub const fn delivered(&mut self) {
        self.emptied = false;
        self.rest = None;
    }

    /// 返すイベントが無い。
    ///
    /// 操作する呼ぶ側がいるのに、待たない取り出しを続けるアプリは、呼ぶ側に順が回らないので、二度目から少し休ませる。
    ///
    /// # 契約
    /// - 後: `until` が先なら、その時刻まで待つ @test(sake-mac-core appkit::events::tests::a_waiting_call_waits_until_its_date)
    /// - 後: 過ぎた `until` は nil。呼ぶ側がいて続けて空なら、一度休んでから nil @test(sake-mac-core appkit::events::tests::a_repeated_poll_rests_once)
    pub const fn nothing(&mut self, empty: Empty) -> Idle {
        if empty.now < empty.until {
            return Idle::Wait(empty.until);
        }
        if let Some(end) = self.rest
            && empty.now < end
        {
            return Idle::Wait(end);
        }
        if self.rest.is_none() && self.emptied && empty.interactive {
            let end = empty.now.saturating_add(REST);
            self.rest = Some(end);
            return Idle::Wait(end);
        }
        self.rest = None;
        self.emptied = true;
        Idle::Nil
    }

    /// 休んでいるなら、明ける時刻。
    #[must_use]
    pub const fn resting(self) -> Option<u64> {
        self.rest
    }
}

#[cfg(test)]
mod tests;
