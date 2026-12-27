//! プロセスの実時間のタイマーのシステムコール。

use sake_core::host::{Clock, Console, Control};
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_linux_core::time::{SECOND, span};
use sake_linux_core::timer::Setting;

use crate::calls::time::Shape;
use crate::calls::{Address, Service};
use crate::end::Case;
use crate::errno::Errno;
use crate::input::Input;
use crate::mman::Failure;

/// 実時間のタイマー (`ITIMER_REAL`)。
const REAL: u32 = 0;
/// CPU の時間で進むタイマー (`ITIMER_VIRTUAL`・`ITIMER_PROF`) の番号の上。
const PROF: u32 = 2;
/// 1 マイクロ秒のナノ秒。
const MICRO: u64 = 1_000;

/// ナノ秒を、秒と中のマイクロ秒にする。
const fn pair(nanos: u64) -> [u64; 2] {
    [nanos / SECOND, nanos % SECOND / MICRO]
}

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// タイマーの番号を確かめる。
    fn real(which: u32) -> Result<(), Failure> {
        match which {
            REAL => Ok(()),
            1..=PROF => Err(Failure::Unsupported(Case::CpuTimer)),
            _ => Err(Errno::Invalid.into()),
        }
    }

    /// `struct itimerval` (間隔、次まで) を `at` に書く。`at` が 0 なら書かない。
    fn put_timer(&mut self, at: u64, Setting { value, every }: Setting) -> Result<(), Failure> {
        if at == 0 {
            return Ok(());
        }
        let [every_seconds, every_micros] = pair(every);
        let [seconds, micros] = pair(value);
        let bytes = self.abi.encode(&[every_seconds, every_micros, seconds, micros]);
        if !self.abi.reaches(at, u64::try_from(bytes.len()).map_err(|_| Errno::BadAddress)?) || self.memory.copy_out(at, &bytes)? < bytes.len() {
            return Err(Errno::BadAddress.into());
        }
        Ok(())
    }

    /// 秒とマイクロ秒の組を、ナノ秒にする。
    fn timeval(&self, bytes: &[u8]) -> Result<u64, Failure> {
        let (seconds, micros) = Shape::Long.pair(self.abi, bytes);
        if micros >= SECOND / MICRO {
            return Err(Errno::Invalid.into());
        }
        Ok(span((seconds, micros.saturating_mul(MICRO)))?)
    }

    /// getitimer(2)。
    ///
    /// # 契約
    /// - 拒む: 無い番号なら EINVAL、書けない番地なら EFAULT。CPU の時間で進むタイマーは扱わない使い方
    /// - 後: 次に鳴るまでと間隔 @test(timers_ring_like_linux)
    /// - 変える: self.memory
    pub(super) fn get_timer(&mut self, which: u32, at: u64) -> Result<u64, Failure> {
        Self::real(which)?;
        if at == 0 {
            return Err(Errno::BadAddress.into());
        }
        let setting = self.process.timer.get(self.host.now().nanos());
        self.put_timer(at, setting)?;
        Ok(0)
    }

    /// setitimer(2)。新しい値の番地が 0 なら止める。
    ///
    /// # 契約
    /// - 拒む: 無い番号か正しくない時間なら EINVAL、読み書きできない番地なら EFAULT。CPU の時間で進むタイマーは扱わない使い方
    /// - 後: タイマーは頼みの通りで、`old` には前の残り @test(timers_ring_like_linux)
    /// - 変える: self.thread, self.memory
    pub(super) fn set_timer(&mut self, which: u32, new: Address, old: u64) -> Result<u64, Failure> {
        let size = Shape::Long.size(self.abi);
        let setting = match self.given(new, size.saturating_add(size))? {
            None => Setting::default(),
            Some(bytes) => {
                let (every, value) = bytes.split_at_checked(size).ok_or(Errno::BadAddress)?;
                Setting { every: self.timeval(every)?, value: self.timeval(value)? }
            }
        };
        Self::real(which)?;
        let before = self.process.timer.set(self.host.now().nanos(), setting);
        self.put_timer(old, before)?;
        Ok(0)
    }

    /// alarm(2)。
    ///
    /// # 契約
    /// - 後: `seconds` 秒の後に SIGALRM が届く。0 なら止める。戻り値は前の残りの秒 @test(timers_ring_like_linux)
    /// - 変える: self.thread
    pub(super) fn alarm(&mut self, seconds: u32) -> u64 {
        let now = self.host.now().nanos();
        self.process.timer.alarm(now, seconds)
    }
}
