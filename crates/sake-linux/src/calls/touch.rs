//! 時刻を変えるシステムコール: utime・utimes・futimesat・utimensat。

use sake::host::{Clock, Console, Control};
use sake_files::store::Store;
use sake_files::{Path, Stamp, Time, Touch};
use sake_guestmem::region::Region;

use crate::calls::files::{AT_CURRENT, AT_EMPTY_PATH, failure, start};
use crate::calls::stat::NO_FOLLOW;
use crate::calls::time::{Pair, narrow_pair, wide_pair};
use crate::calls::{Address, Service};
use crate::end::Case;
use crate::errno::Errno;
use crate::input::Input;
use crate::mman::Failure;

/// 今の時刻にする、ナノ秒の値 (UTIME_NOW)。
const NOW: u32 = 0x3FFF_FFFF;
/// 変えない、ナノ秒の値 (UTIME_OMIT)。
const OMIT: u32 = 0x3FFF_FFFE;
/// 1 秒のナノ秒。
const SECOND: u32 = 1_000_000_000;

/// 時刻の組の並びの形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Layout {
    /// 秒が二つ (utimbuf)。
    Seconds,
    /// 秒とマイクロ秒の組が二つ (old_timeval32)。
    Micros,
    /// 32 ビットの秒とナノ秒の組が二つ (old_timespec32)。
    Narrow,
    /// 64 ビットの秒とナノ秒の組が二つ (__kernel_timespec)。
    Wide,
}

/// 並び `bytes` の、`from` からの `N` バイト。
///
/// # 契約
/// - 後: `N` バイト。並びの先は 0
///
/// 篩型で絞らない: 場所はどこでも
#[flux_rs::spec(fn(&[u8], usize) -> [u8; N])]
fn field<const N: usize>(bytes: &[u8], from: usize) -> [u8; N] {
    let mut field = [0; N];
    field.iter_mut().zip(bytes.iter().skip(from)).for_each(|(to, byte)| *to = *byte);
    field
}

/// 組の一つの頼み。
///
/// # 契約
/// - 拒む: ナノ秒が 1 秒以上で、今でも変えないでもなければ EINVAL
/// - 後: 今の時刻か、変えないか、その時刻 @test(touching_matches_linux)
const fn stamped((seconds, nanos): Pair) -> Result<Stamp, Errno> {
    match nanos {
        NOW => Ok(Stamp::Now),
        OMIT => Ok(Stamp::Keep),
        0..SECOND => Ok(Stamp::At(Time { seconds, nanos })),
        SECOND.. => Err(Errno::Invalid),
    }
}

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// ゲストの `at` の、読んだ時刻と変えた時刻の組。
    ///
    /// # 契約
    /// - 拒む: 読めなければ EFAULT、マイクロ秒が 1 秒以上なら EINVAL
    /// - 後: 二つの組。`at` が 0 なら、どちらも今 @test(touching_matches_linux)
    /// - 変える: self.memory
    /// - 失敗: 変えうる self.memory — スタックを伸ばした後で断る
    ///
    /// 篩型で絞らない: 番地はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, Address, Layout) -> Result<[Pair; 2], Failure>)]
    fn pairs(&mut self, at: Address, layout: Layout) -> Result<[Pair; 2], Failure> {
        const BOTH_NOW: [Pair; 2] = [(0, NOW); 2];
        match layout {
            Layout::Seconds => Ok(self.given::<8>(at)?.map_or(BOTH_NOW, |bytes| {
                // (秒が二つ並ぶ。ナノ秒は 0)
                [0, 4].map(|from| (i64::from(i32::from_le_bytes(field(&bytes, from))), 0))
            })),
            Layout::Micros => {
                let Some(bytes) = self.given::<16>(at)? else { return Ok(BOTH_NOW) };
                let nanos = |(seconds, micros): Pair| if micros < 1_000_000 { Ok((seconds, micros.saturating_mul(1000))) } else { Err(Errno::Invalid) };
                Ok([nanos(narrow_pair(field(&bytes, 0)))?, nanos(narrow_pair(field(&bytes, 8)))?])
            }
            Layout::Narrow => Ok(self.given::<16>(at)?.map_or(BOTH_NOW, |bytes| [0, 8].map(|from| narrow_pair(field(&bytes, from))))),
            Layout::Wide => Ok(self.given::<32>(at)?.map_or(BOTH_NOW, |bytes| [0, 16].map(|from| wide_pair(field(&bytes, from))))),
        }
    }

    /// utimensat(2) と、その前の形。
    ///
    /// # 契約
    /// - 拒む: 時刻か名前に触れられなければ EFAULT、知らない旗か、1 秒以上のナノ秒なら EINVAL、無いか変えられなければその理由。`AT_EMPTY_PATH` の空の名前は扱わない使い方
    /// - 後: 名前の指すもの、名前の番地が 0 なら記述子そのものの時刻が、`at` の通り @test(touching_matches_linux)
    /// - 変える: self.disk, self.memory
    /// - 失敗: 変えうる self.disk, self.memory — スタックを伸ばした後で断る
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, u32, Address, Address, u32, Layout) -> Result<u32, Failure>)]
    pub(super) fn touch(&mut self, from: u32, name: Address, at: Address, flags: u32, layout: Layout) -> Result<u32, Failure> {
        let pairs = self.pairs(at, layout)?;
        if pairs.iter().all(|(_, nanos)| *nanos == OMIT) {
            return Ok(0);
        }
        let [accessed, modified] = pairs.map(stamped);
        let touch = accessed.and_then(|accessed| Ok(Touch { accessed, modified: modified? }));
        if name == 0 && from != AT_CURRENT {
            if flags != 0 {
                return Err(Errno::Invalid.into());
            }
            self.disk.files.opened(from.cast_signed()).map_err(failure)?;
            return self.disk.files.touch_open(from.cast_signed(), touch?).map(|()| 0).map_err(failure);
        }
        if flags & !(NO_FOLLOW | AT_EMPTY_PATH) != 0 {
            return Err(Errno::Invalid.into());
        }
        let name = self.name_at(name)?;
        if name.is_empty() && flags & AT_EMPTY_PATH != 0 {
            return Err(Failure::Unsupported(Case::EmptyPath));
        }
        let (path, follow) = (Path { from: start(from), name: &name }, flags & NO_FOLLOW == 0);
        match touch {
            Ok(touch) => self.disk.files.touch(path, follow, touch).map(|()| 0).map_err(failure),
            // (ナノ秒は、名前をたどった後で確かめられる)
            Err(refused) => self.disk.files.stat(path, follow).map_err(failure).and(Err(refused.into())),
        }
    }
}
