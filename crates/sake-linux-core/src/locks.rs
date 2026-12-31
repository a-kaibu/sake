//! fcntl の範囲の鍵の、`struct flock` の読み書きと範囲の計算。

use crate::errno::Errno;

#[cfg(test)]
mod tests;

/// `F_RDLCK`。
pub const READ: i16 = 0;
/// `F_WRLCK`。
pub const WRITE: i16 = 1;
/// `F_UNLCK`。
pub const UNLOCK: i16 = 2;

/// 位置の上限 (`OFFSET_MAX`)。長さ 0 の鍵はここまで。
pub const END: u64 = i64::MAX.cast_unsigned();

/// `struct flock` の並び。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layout {
    /// i386 の `struct flock` (位置は 32 ビット)。
    Narrow,
    /// i386 の `struct flock64` (詰めた 24 バイト)。
    Packed,
    /// 64 ビットの `struct flock` (32 バイト)。
    Wide,
}

/// `struct flock` の中身。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Flock {
    /// `l_type`。
    pub kind: i16,
    /// `l_whence`。
    pub whence: i16,
    /// `l_start`。
    pub start: i64,
    /// `l_len`。
    pub length: i64,
    /// `l_pid`。
    pub pid: i32,
}

impl Layout {
    /// バイト数。
    #[must_use]
    #[flux_rs::spec(fn(Self) -> usize{n: n <= 32})]
    pub const fn size(self) -> usize {
        match self {
            Layout::Narrow => 16,
            Layout::Packed => 24,
            Layout::Wide => 32,
        }
    }

    /// 始め・長さ・pid の欄の位置。
    const fn places(self) -> (usize, usize, usize) {
        match self {
            Layout::Narrow => (4, 8, 12),
            Layout::Packed => (4, 12, 20),
            Layout::Wide => (8, 16, 24),
        }
    }

    /// 読む。
    ///
    /// # 契約
    /// - 後: 足りないバイトは 0 @test(sake-linux-core locks::tests::written_records_read_back)
    #[must_use]
    pub fn read(self, bytes: &[u8]) -> Flock {
        let (start, length, pid) = self.places();
        let (start, length) = match self {
            Layout::Narrow => (i64::from(i32::from_le_bytes(taken(bytes, start))), i64::from(i32::from_le_bytes(taken(bytes, length)))),
            Layout::Packed | Layout::Wide => (i64::from_le_bytes(taken(bytes, start)), i64::from_le_bytes(taken(bytes, length))),
        };
        Flock { kind: i16::from_le_bytes(taken(bytes, 0)), whence: i16::from_le_bytes(taken(bytes, 2)), start, length, pid: i32::from_le_bytes(taken(bytes, pid)) }
    }

    /// `record` を `bytes` の欄に書く。欄の間は変えない。
    ///
    /// # 契約
    /// - 拒む: 32 ビットの欄に始めが入らなければ EOVERFLOW
    /// - 後: 入らない長さは欄の上限 @test(sake-linux-core locks::tests::written_records_read_back)
    pub fn write(self, record: Flock, bytes: &mut [u8]) -> Result<(), Errno> {
        let (start, length, pid) = self.places();
        put(bytes, 0, &record.kind.to_le_bytes());
        put(bytes, 2, &record.whence.to_le_bytes());
        match self {
            Layout::Narrow => {
                let Ok(first) = i32::try_from(record.start) else { return Err(Errno::Overflow) };
                let long = match i32::try_from(record.length) {
                    Ok(long) => long,
                    Err(std::num::TryFromIntError { .. }) => i32::MAX,
                };
                put(bytes, start, &first.to_le_bytes());
                put(bytes, length, &long.to_le_bytes());
            }
            Layout::Packed | Layout::Wide => {
                put(bytes, start, &record.start.to_le_bytes());
                put(bytes, length, &record.length.to_le_bytes());
            }
        }
        put(bytes, pid, &record.pid.to_le_bytes());
        Ok(())
    }
}

fn taken<const N: usize>(bytes: &[u8], at: usize) -> [u8; N] {
    let mut out = [0; N];
    for (byte, from) in out.iter_mut().zip(bytes.iter().skip(at)) {
        *byte = *from;
    }
    out
}

fn put(bytes: &mut [u8], at: usize, from: &[u8]) {
    for (byte, value) in bytes.iter_mut().skip(at).zip(from) {
        *byte = *value;
    }
}

/// `l_start` の基準にする位置。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bases {
    /// 今の位置 (`SEEK_CUR`)。
    pub position: i64,
    /// ファイルの大きさ (`SEEK_END`)。
    pub size: i64,
}

/// `record` の掛かる範囲の始めと終わり (両端を含む)。
///
/// # 契約
/// - 拒む: 知らない `l_whence` か、始めより前になる範囲は EINVAL、位置の上限を超えれば EOVERFLOW
/// - 後: 始めは終わりより後でなく、どちらも上限まで @test(sake-linux-core locks::tests::ranges_stay_in_the_file)
pub const fn range(record: Flock, bases: Bases) -> Result<(u64, u64), Errno> {
    let base = match record.whence {
        0 => 0,
        1 => bases.position,
        2 => bases.size,
        _ => return Err(Errno::Invalid),
    };
    let Some(start) = base.checked_add(record.start) else { return Err(Errno::Overflow) };
    if start < 0 {
        return Err(Errno::Invalid);
    }
    let (first, last) = if record.length > 0 {
        let Some(last) = start.checked_add(record.length.saturating_sub(1)) else { return Err(Errno::Overflow) };
        (start, last)
    } else if record.length < 0 {
        let first = start.saturating_add(record.length);
        if first < 0 {
            return Err(Errno::Invalid);
        }
        (first, start.saturating_sub(1))
    } else {
        (start, i64::MAX)
    };
    Ok((first.cast_unsigned(), last.cast_unsigned()))
}
