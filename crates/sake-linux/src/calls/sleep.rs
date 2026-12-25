//! 時間を待つシステムコール。

use sake_core::host::{Clock, Console, Control};
use sake_files::store::Store;
use sake_guestmem::region::Region;

use crate::calls::time::{Pair, SECOND, Shape, since_1970};
use crate::calls::{Address, Service};
use crate::end::{Case, state};
use crate::errno::Errno;
use crate::input::Input;
use crate::mman::{Failure, Waits};

/// 時計の指す時刻まで待つ旗 (TIMER_ABSTIME)。
pub(super) const UNTIL: u32 = 1;

/// 待ち時間のナノ秒の数。
///
/// # 契約
/// - 拒む: 秒が負か、ナノ秒が 1 秒以上なら EINVAL
/// - 後: ナノ秒の数。64 ビットを超えれば最大の値 @test(sake-linux calls::sleep::tests::spans_are_checked_and_saturate)
///
/// 篩型で絞らない: 組はどの値でも (ゲストが決める)
fn span((seconds, nanos): Pair) -> Result<u64, Errno> {
    let seconds = u64::try_from(seconds).map_err(|_| Errno::Invalid)?;
    if nanos < SECOND { Ok(seconds.saturating_mul(SECOND).saturating_add(nanos)) } else { Err(Errno::Invalid) }
}

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// clock_nanosleep(2) と nanosleep(2)。残りの時間は、シグナルが中断したときにだけ書く ([`Service::interrupted`])。
    ///
    /// # 契約
    /// - 拒む: 無い時計なら EINVAL、待てない時計なら EOPNOTSUPP、読めない番地なら EFAULT、正しくない時間なら EINVAL。使った CPU の時間と、記述子の指す時計は扱わない使い方
    /// - 後: `at` の時間が過ぎるか、旗があれば時計がその時刻になるまで待った。待つ間は他のプロセスが進む @test(sleeping_matches_linux) @test(sleeping_takes_the_asked_time)
    /// - 変える: self.host, self.memory
    /// - 失敗: 変えうる self.memory — スタックを伸ばした後で断る
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, u32, u32, Address, Shape) -> Result<u64, Failure>)]
    pub(super) fn sleep(&mut self, clock: u32, flags: u32, at: Address, shape: Shape) -> Result<u64, Failure> {
        match clock {
            0 | 1 | 7 | 8 | 9 | 11 => {}
            // 調整の無いものと粗いもの、スレッドの使った CPU の時間。
            3..=6 => return Err(Errno::NotSupported.into()),
            2 | 0x8000_0000.. => return Err(Failure::Unsupported(Case::OtherClock)),
            _ => return Err(Errno::Invalid.into()),
        }
        let bytes = self.given(at, shape.size(self.abi))?.ok_or(Errno::BadAddress)?;
        let asked = span(shape.pair(self.abi, &bytes))?;
        // (目覚ましの付く時計は、電池で動く時計のある機械だけが待てる)
        if clock == 8 || clock == 9 {
            return Err(Errno::NotSupported.into());
        }
        // (時刻を指す待ちも、今からの長さにする。続ける呼び出しは、始めに決めた時刻まで)
        let length = if flags & UNTIL == 0 {
            asked
        } else if clock == 0 || clock == 11 {
            let wall = since_1970(self.host.wall());
            asked.saturating_sub(wall.seconds.saturating_mul(SECOND).saturating_add(wall.nanos))
        } else {
            asked.saturating_sub(self.host.now().nanos())
        };
        let now = self.host.now().nanos();
        let until = self.deadline(Some(length.min(u64::MAX.saturating_sub(now)))).ok_or(state("待ち終える時刻"))?;
        if !self.others {
            self.host.sleep_until(until);
        } else if self.host.now() < until {
            return Err(Failure::Waits(Waits { case: Case::EndlessPoll, done: 0, until: Some(until), input: false }));
        }
        Ok(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spans_are_checked_and_saturate() {
        assert_eq!([(0, 0), (2, 5), (-1, 0), (0, 999_999_999), (0, 1_000_000_000), (i64::MAX, 1)].map(span), [Ok(0), Ok(2_000_000_005), Err(Errno::Invalid), Ok(999_999_999), Err(Errno::Invalid), Ok(u64::MAX)]);
    }
}
