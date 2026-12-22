//! ディレクトリの列挙: getdents64・getdents・readdir。

use sake::guest::len64;
use sake::host::{Clock, Console, Control};
use sake_cpu::alu::low32;
use sake_files::store::Store;
use sake_files::{Kind, Listed};
use sake_guestmem::region::Region;

use crate::calls::files::failure;
use crate::calls::{Address, Service};
use crate::errno::Errno;
use crate::input::Input;
use crate::mman::Failure;

/// 名前一つの並びの形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Layout {
    /// linux_dirent64: 番号・次の位置が 64 ビットで、種類は名前の前。
    Wide,
    /// i386 の linux_dirent: 番号・次の位置が 32 ビットで、種類は並びの最後のバイト。
    Narrow,
}

/// 並びの欄一つ: 場所と内容。
type Field = (usize, Vec<u8>);

/// 名前一つの並び。
#[derive(Clone, Debug, PartialEq, Eq)]
struct Record {
    /// 並び全体の長さ。
    len: usize,
    /// カーネルが書く順の欄。書けない欄に当たれば、その後の欄は書かない。
    fields: Vec<Field>,
}

impl Record {
    /// `listed` の並び。`next` は次の名前の位置、`first` は一度の呼び出しの初めの名前か。
    ///
    /// # 契約
    /// - 拒む: 番号が狭い形の欄に収まらなければ EOVERFLOW
    /// - 後: 番号・長さ・種類・名前・次の位置の欄。初めの名前なら、次の位置の欄に、まずその名前の位置を書く。長さは、広い形は 8、狭い形は 4 の倍数 @test(listing_into_little_room_matches_linux)
    ///
    /// 篩型で絞らない: 位置はどの値でも
    #[flux_rs::spec(fn(&Listed, i64, bool, Layout) -> Result<Record, Errno>)]
    fn new(listed: &Listed, next: i64, first: bool, layout: Layout) -> Result<Record, Errno> {
        let number = number(listed);
        let kind = vec![kind(listed.kind)];
        let place = |place: i64| match layout {
            Layout::Wide => (8, place.to_le_bytes().to_vec()),
            Layout::Narrow => (4, low32(place.cast_unsigned()).to_le_bytes().to_vec()),
        };
        // (前の名前の「次の位置」を書く所で、前が無ければ自分の欄に当たる)
        let mut fields: Vec<Field> = first.then(|| place(listed.place)).into_iter().collect();
        let (len, at) = match layout {
            Layout::Wide => {
                let len = listed.name.len().saturating_add(20).next_multiple_of(8);
                fields.extend([(0, number.to_le_bytes().to_vec()), (16, half(len)), (18, kind)]);
                (len, 19)
            }
            Layout::Narrow => {
                let len = listed.name.len().saturating_add(12).next_multiple_of(4);
                fields.extend([(0, narrow(number)?), (8, half(len)), (len.saturating_sub(1), kind)]);
                (len, 10)
            }
        };
        fields.extend(name(at, &listed.name));
        fields.push(place(next));
        Ok(Record { len, fields })
    }

    /// readdir(2) の並び: 番号、その名前の位置、名前の長さ、名前。
    ///
    /// # 契約
    /// - 拒む: 番号が欄に収まらなければ EOVERFLOW
    /// - 後: 四つの欄 @test(listing_matches_linux)
    fn single(listed: &Listed) -> Result<Record, Errno> {
        let number = narrow(number(listed))?;
        let mut fields = vec![(0, number), (4, low32(listed.place.cast_unsigned()).to_le_bytes().to_vec()), (8, half(listed.name.len()))];
        fields.extend(name(10, &listed.name));
        Ok(Record { len: listed.name.len().saturating_add(11), fields })
    }

    /// 元の内容 `old` の、書ける先頭の `room` バイトに欄を書いた内容と、全ての欄を書けたか。
    ///
    /// # 契約
    /// - 後: 順に欄を書き、`room` を超える欄からは書かない。欄の無い所は元のまま
    ///
    /// 篩型で絞らない: 長さはどの値でも
    #[flux_rs::spec(fn(&Self, &[u8], usize) -> (Vec<u8>, bool))]
    fn onto(&self, old: &[u8], room: usize) -> (Vec<u8>, bool) {
        let mut bytes: Vec<u8> = old.iter().copied().take(room).collect();
        for (at, field) in &self.fields {
            let Some(place) = at.checked_add(field.len()).and_then(|end| bytes.get_mut(*at..end)) else { return (bytes, false) };
            place.copy_from_slice(field);
        }
        (bytes, true)
    }
}

/// `at` からの名前の欄。終わりの 0 を先に書く。
///
/// # 契約
/// - 後: 終わりの 0 と、名前
///
/// 篩型で絞らない: 場所はどこでも
#[flux_rs::spec(fn(usize, &[u8]) -> [Field; 2])]
fn name(at: usize, name: &[u8]) -> [Field; 2] {
    [(at.saturating_add(name.len()), vec![0]), (at, name.to_vec())]
}

/// 長さの、16 ビットの欄。
///
/// # 契約
/// - 後: 下の 16 ビット (名前は 255 バイトまでなので、値は変わらない)
///
/// 篩型で絞らない: 長さはどの値でも
#[flux_rs::spec(fn(usize) -> Vec<u8>)]
fn half(len: usize) -> Vec<u8> {
    len.to_le_bytes().iter().copied().take(2).collect()
}

/// 番号の、32 ビットの欄。
///
/// # 契約
/// - 拒む: 収まらなければ EOVERFLOW
/// - 後: 同じ番号
///
/// 篩型で絞らない: 番号はどの値でも
#[flux_rs::spec(fn(u64) -> Result<Vec<u8>, Errno>)]
fn narrow(number: u64) -> Result<Vec<u8>, Errno> {
    u32::try_from(number).map(|number| number.to_le_bytes().to_vec()).map_err(|_| Errno::Overflow)
}

/// 種類の欄の値 (DT_DIR・DT_REG・DT_LNK)。
///
/// # 契約
/// - 後: 種類ごとに違う値 @test(listing_matches_linux)
#[flux_rs::spec(fn(Kind) -> u8{v: v <= 10})]
const fn kind(kind: Kind) -> u8 {
    match kind {
        Kind::Directory => 4,
        Kind::File => 8,
        Kind::Link => 10,
    }
}

/// ファイルの番号。置き場所の番号に 1 を足したもの (0 は使わない)。
///
/// # 契約
/// - 後: `stat` の示す番号と同じ @test(listing_matches_linux)
///
/// 篩型で絞らない: 番号はどの値でも
#[flux_rs::spec(fn(&Listed) -> u64)]
const fn number(listed: &Listed) -> u64 {
    listed.number.saturating_add(1)
}

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// getdents64(2)・getdents(2)。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ EBADF、ディレクトリでなければ ENOTDIR、消されていれば ENOENT、初めの名前が `count` に収まらなければ EINVAL、書けなければ EFAULT
    /// - 後: 書いた並びの長さの和。残りが無ければ 0 @test(listing_matches_linux)
    /// - 変える: self.disk, self.memory
    /// - 失敗: 変えうる self.disk, self.memory — 読んだ時刻と、書けない名前の前の部分
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, i32, Address, u32, Layout) -> Result<u64, Failure>)]
    pub(super) fn list(&mut self, fd: i32, at: Address, count: u32, layout: Layout) -> Result<u64, Failure> {
        let (count, mut done) = (u64::from(count), 0u64);
        let mut stopped = None;
        while let Some(listed) = self.disk.files.listed(fd).map_err(failure)? {
            // (次の位置は、並びを書けたときだけ残る)
            let next = self.disk.files.after(fd).map_err(failure)?;
            let written = Record::new(&listed, next, done == 0, layout).map_err(Failure::from).and_then(|record| {
                let len = len64(record.len);
                if len > count.saturating_sub(done) {
                    return Err(Errno::Invalid.into());
                }
                self.lay(at.wrapping_add(done), &record).map(|()| len)
            });
            match written {
                Ok(len) => done = done.saturating_add(len),
                Err(Failure::Errno(errno)) => {
                    stopped = Some(errno);
                    break;
                }
                Err(other) => return Err(other),
            }
            self.disk.files.pass(fd).map_err(failure)?;
        }
        self.disk.files.notice(fd).map_err(failure)?;
        match stopped {
            Some(errno) if done == 0 => Err(errno.into()),
            Some(_) | None => Ok(done),
        }
    }

    /// readdir(2)。名前を一つだけ答える。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ EBADF、ディレクトリでなければ ENOTDIR、消されていれば ENOENT、書けなければ EFAULT
    /// - 後: 名前があれば 1、残りが無ければ 0 @test(listing_matches_linux)
    /// - 変える: self.disk, self.memory
    /// - 失敗: 変えうる self.disk, self.memory — 読んだ時刻と、書けない名前の前の部分
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, i32, Address) -> Result<u64, Failure>)]
    pub(super) fn list_one(&mut self, fd: i32, at: Address) -> Result<u64, Failure> {
        let listed = self.disk.files.listed(fd).map_err(failure)?;
        self.disk.files.notice(fd).map_err(failure)?;
        let Some(listed) = listed else { return Ok(0) };
        self.lay(at, &Record::single(&listed)?)?;
        self.disk.files.pass(fd).map_err(failure)?;
        Ok(1)
    }

    /// ゲストの `at` に並びを書く。
    ///
    /// # 契約
    /// - 拒む: 欄の一つでも書けなければ EFAULT
    /// - 後: 全ての欄が書かれ、欄の間は変わらない @test(listing_matches_linux)
    /// - 変える: self.memory
    /// - 失敗: 変えうる self.memory — 書けない欄より前の欄だけ
    ///
    /// 篩型で絞らない: 番地はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, Address, &Record) -> Result<(), Failure>)]
    fn lay(&mut self, at: Address, record: &Record) -> Result<(), Failure> {
        let mut old = vec![0; record.len];
        let mut room = self.memory.copy_in(at, &mut old)?;
        loop {
            let (bytes, whole) = record.onto(&old, room);
            let wrote = self.memory.copy_out(at, &bytes)?;
            if wrote == bytes.len() {
                return if whole { Ok(()) } else { Err(Errno::BadAddress.into()) };
            }
            // (読めても書けない所があったので、書ける長さで作り直す)
            room = wrote;
        }
    }
}
