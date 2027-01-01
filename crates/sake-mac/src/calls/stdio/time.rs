//! 時刻と暦の関数。

use sake_core::host::{Clock, Console};
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_mac_core::calendar::{self, Request, Tm, Zoned};
use sake_mac_core::time::Moment;
use sake_mem::guest::len64;
use sake_process::input::Input;
use super::super::{Service, Stop};
use crate::end::Case;

/// `gmtime_r` の地域の名前。
const UNIVERSAL: &[u8] = b"UTC\0";

/// `errno` の EOVERFLOW。
const OVERFLOW: u8 = 84;

/// 実行を始めたときに、機械が起動してから経っていた時間 (ナノ秒)。`mach_absolute_time` は起動からの時間で、始めた所でも 0 に
/// ならない。
pub(crate) const BOOTED: u64 = 60_000_000_000;

impl<R: Region, S: Store, H: Clock + Console, I: Input> Service<'_, R, S, H, I> {
    /// 今の時刻。
    pub(in crate::calls) fn moment(&mut self) -> Moment {
        Moment::from_unix_time(self.host.wall().since_unix_epoch())
    }

    /// `time(at)`
    pub(super) fn time(&mut self, at: u64) -> Result<u64, Stop> {
        let seconds = self.moment().seconds;
        if at != 0 {
            self.store(at, &seconds.to_le_bytes())?;
        }
        Ok(seconds)
    }

    /// `mach_absolute_time()`
    pub(super) fn uptime(&mut self) -> u64 {
        BOOTED.saturating_add(self.host.now().nanos())
    }

    /// `mach_timebase_info(info)`: x86-64 の macOS の `mach_absolute_time` はナノ秒なので、分子も分母も 1 (記録
    /// `guest/mac/golden/appkit-loop.stdout`)。
    pub(super) fn timebase(&mut self, at: u64) -> Result<u64, Stop> {
        self.store(at, &[1_u32.to_le_bytes(), 1_u32.to_le_bytes()].concat())?;
        Ok(0)
    }

    /// `gettimeofday(timeval, timezone)`
    pub(super) fn time_of_day(&mut self, value: u64, zone: u64) -> Result<u64, Stop> {
        let Moment { seconds, microseconds } = self.moment();
        if value != 0 {
            self.store(value, &[&seconds.to_le_bytes()[..], &microseconds.to_le_bytes()].concat())?;
        }
        // (macOS のカーネルは地域を持たず、どちらの欄も 0)
        if zone != 0 {
            self.store(zone, &[0; 8])?;
        }
        Ok(0)
    }

    /// ゲストの `struct tm` を読む。
    pub(super) fn fields(&mut self, at: u64) -> Result<(Tm, u64), Stop> {
        let held = self.take(at, calendar::SIZE)?;
        let bytes: &[u8; calendar::SIZE] = held.as_slice().try_into().map_err(|_| Stop::Unmeasured(Case::Address))?;
        let zone = bytes.last_chunk().map(|zone| u64::from_le_bytes(*zone)).ok_or(Stop::Unmeasured(Case::Address))?;
        Ok((Tm::read(bytes), zone))
    }

    /// 協定世界時の名前の番地。
    pub(super) fn universal(&mut self) -> Result<u64, Stop> {
        if self.libc.zone == 0 {
            let at = self.allocate(len64(UNIVERSAL.len()))?;
            self.store(at, UNIVERSAL)?;
            self.libc.zone = at;
        }
        Ok(self.libc.zone)
    }

    /// `gmtime_r(time, tm)`。年が収まらなければ NULL と EOVERFLOW。
    pub(super) fn broken_down(&mut self, time: u64, tm: u64) -> Result<u64, Stop> {
        let held = self.take(time, 8)?;
        let &[a, b, c, d, e, f, g, h] = held.as_slice() else { return Err(Stop::Unmeasured(Case::Address)) };
        let Some(fields) = calendar::broken_down(i64::from_le_bytes([a, b, c, d, e, f, g, h])) else {
            self.set_errno(OVERFLOW)?;
            return Ok(0);
        };
        let zone = self.universal()?;
        self.store(tm, &fields.write(zone))?;
        Ok(tm)
    }

    /// `timegm(tm)`: 秒を返し、欄を範囲の中に直して書き戻す。
    pub(super) fn summed(&mut self, tm: u64) -> Result<u64, Stop> {
        let (fields, _) = self.fields(tm)?;
        // (受けない欄では構造体にも errno にも触らず、受けた呼び出しは EOVERFLOW を残す)
        let Some(seconds) = calendar::timegm(&fields) else { return Ok(u64::MAX) };
        self.set_errno(OVERFLOW)?;
        let fields = calendar::broken_down(seconds).ok_or(Stop::Unmeasured(Case::Format))?;
        let zone = self.universal()?;
        self.store(tm, &fields.write(zone))?;
        Ok(seconds.cast_unsigned())
    }

    /// `strftime(buffer, size, format, tm)`: 終わりの 0 まで入れば長さ、入らなければ入る分を書いて 0。
    pub(super) fn dated(&mut self, buffer: u64, size: u64, format: u64, tm: u64) -> Result<u64, Stop> {
        let pattern = self.whole(format)?;
        let (fields, zone) = self.fields(tm)?;
        let zone = if zone == 0 { None } else { Some(self.whole(zone)?) };
        let mut text = calendar::format(&pattern, Zoned { tm: fields, zone: zone.as_deref() });
        let length = len64(text.len());
        text.push(0);
        let room = usize::try_from(size).map_err(|_| Stop::Unmeasured(Case::Format))?;
        text.truncate(room);
        self.store(buffer, &text)?;
        Ok(if length < size { length } else { 0 })
    }

    /// `strptime(text, pattern, tm)`: 読み終えた所の番地、失敗は NULL。読んだ欄は失敗しても残る。
    pub(super) fn parsed(&mut self, text: u64, pattern: u64, tm: u64) -> Result<u64, Stop> {
        let input = self.whole(text)?;
        let format = self.whole(pattern)?;
        let held = self.take(tm, calendar::SIZE)?;
        let (fields, zone) = self.fields(tm)?;
        let parsed = calendar::parse(Request { text: &input, pattern: &format }, fields);
        let zone = if parsed.universal { self.universal()? } else { zone };
        let mut bytes = parsed.tm.write(zone);
        // (九つの `int` の後の詰め物は変えない)
        if let (Some(new), Some(old)) = (bytes.get_mut(36..40), held.get(36..40)) {
            new.copy_from_slice(old);
        }
        if bytes != held {
            self.store(tm, &bytes)?;
        }
        Ok(match parsed.used {
            Some(used) => text.wrapping_add(len64(used)),
            None => 0,
        })
    }
}
