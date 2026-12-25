//! ファイルの状態: stat64・stat・statx の欄の並び。

use sake_core::host::{Clock, Console, Control};
use sake_files::store::Store;
use sake_files::{Identity, Kind, Path, Shown, Stat, Time, Times, Device};
use sake_guestmem::region::Region;

use crate::abi::Abi;
use crate::calls::{Address, Service};
use crate::calls::files::{AT_CURRENT, AT_EMPTY_PATH, failure, start};
use crate::calls::transfer::SMALL_END;
use crate::calls::narrow;
use crate::end::state;
use crate::errno::Errno;
use crate::input::Input;
use crate::mman::Failure;

/// 一つの塊の大きさ (st_blksize)。
const BLOCK: u32 = 4096;
/// `/proc` の下の塊の大きさ。
const PROC_BLOCK: u32 = 1024;
/// 木の置き場所の番号 (st_dev)。0 の組の 32 番。
const DEVICE: u32 = 32;
/// パイプの置き場所の番号。0 の組の 14 番。
const PIPE_DEVICE: u32 = 14;
/// statx の、必ず答える欄 (STATX_BASIC_STATS)。
const BASIC: u32 = 0x7FF;
/// statx の、作った時刻の欄 (STATX_BTIME)。
const BORN: u32 = 0x800;
/// statx の、使ってはいけない欄 (STATX__RESERVED)。
const RESERVED: u32 = 0x8000_0000;
/// statx の旗: リンクをたどらない・自動で繋がない・空の名前・同期の仕方。
const STATX_FLAGS: u32 = 0x7900;
/// statx の旗: 同期の仕方の全て (同時に二つは選べない)。
const STATX_SYNC: u32 = 0x6000;
/// 最後のリンクをたどらない旗 (AT_SYMLINK_NOFOLLOW)。
pub(super) const NO_FOLLOW: u32 = 0x100;
/// fstatat64 の旗の全て。
const FSTATAT_FLAGS: u32 = 0x1900;

/// 状態の並びの形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Layout {
    /// i386 の stat64。
    Wide,
    /// i386 の古い stat (大きさは 32 ビット)。
    Narrow,
    /// Arm64 の stat (asm-generic/stat.h)。
    Long,
}

impl Layout {
    /// 大きさの欄が 64 ビットの、`abi` の並び。
    ///
    /// # 契約
    /// - 後: i386 は stat64、Arm64 は stat @test(files_match_linux) @test(sake-linux::arm64 arm64::programs_end_like_linux)
    pub(super) const fn whole(abi: Abi) -> Layout {
        match abi {
            Abi::I386 => Layout::Wide,
            Abi::Arm64 => Layout::Long,
        }
    }
}

/// 示すもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Shape {
    device: u32,
    number: u64,
    mode: u32,
    links: u32,
    owner: Identity,
    size: u64,
    /// 一つの塊の大きさ (st_blksize)。
    block: u32,
    /// 512 バイトを一つとする、置いている所の数。
    blocks: u64,
    /// 時刻。作った時刻は、答えないもの (パイプ) もある。
    times: Times,
    born: bool,
    /// 装置の番号 (`st_rdev`)。上の 8 ビットが大きい番号、下が小さい番号。装置でなければ 0。
    special: u32,
}

impl Shape {
    /// 木の中のものの示し方。
    ///
    /// # 契約
    /// - 拒む: リンク数が欄に収まらなければ内部の食い違い
    /// - 後: 種類は権限の上のビット。番号は 1 から @test(files_match_linux)
    fn of(stat: Stat) -> Result<Shape, Failure> {
        let kind = match stat.kind {
            Kind::File => 0o100_000,
            Kind::Directory => 0o040_000,
            Kind::Link => 0o120_000,
            Kind::Device(_) => 0o020_000,
        };
        let special = match stat.kind {
            Kind::Device(device) => numbered(device),
            Kind::File | Kind::Directory | Kind::Link => 0,
        };
        Ok(Shape {
            device: DEVICE,
            number: stat.number.saturating_add(1),
            mode: kind | u32::from(stat.mode),
            links: u32::try_from(stat.links).map_err(|_| state("リンク数"))?,
            owner: stat.owner,
            size: stat.size,
            block: if stat.kernel { PROC_BLOCK } else { BLOCK },
            blocks: stat.held / 512,
            times: stat.times,
            born: true,
            special,
        })
    }
}

/// Linux の装置の番号 (大きい番号は 1 の mem)。
///
/// # 契約
/// - 後: `Documentation/admin-guide/devices.txt` の番号 @test(devices_match_linux)
const fn numbered(device: Device) -> u32 {
    let minor = match device {
        Device::Null => 3,
        Device::Zero => 5,
        Device::Full => 7,
        Device::Random => 8,
        Device::Urandom => 9,
    };
    0x100 | minor
}

/// 値の下の 32 ビット。
const fn low(value: u64) -> [u8; 4] {
    let [a, b, c, d, ..] = value.to_le_bytes();
    [a, b, c, d]
}

/// 値の下の 16 ビット。
const fn half(value: u32) -> [u8; 2] {
    let [a, b, ..] = value.to_le_bytes();
    [a, b]
}

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// 開いたものの示し方。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ EBADF
    /// - 後: 木の中のものはその状態、パイプは大きさ 0 の、持ち主だけが読み書きできるもの @test(files_match_linux)
    ///
    /// 篩型で絞らない: 記述子はどの値でも (ゲストが決める)
    fn shape_open(&self, fd: i32) -> Result<Shape, Failure> {
        let identity = self.thread.identity();
        let pipe = |number, mode: u16, times| Shape { block: BLOCK, device: PIPE_DEVICE, number, mode: 0o010_000 | u32::from(mode), links: 1, owner: Identity { user: identity.user, group: identity.group }, size: 0, blocks: 0, times, born: false, special: 0 };
        let now = self.disk.started;
        Ok(match self.disk.files.stat_open(fd).map_err(failure)? {
            Shown::Node(stat) => Shape::of(stat)?,
            Shown::Outside(outside) => pipe(u64::from(outside).saturating_add(1), 0o600, Times { accessed: now, modified: now, changed: now, born: now }),
            Shown::Pipe { number, mode, times, .. } => pipe(number.saturating_add(4), mode, times),
        })
    }

    /// 名前か、空の名前と記述子の指すものの示し方。
    ///
    /// # 契約
    /// - 拒む: 無いか、たどれなければその理由
    /// - 後: 空の名前を許し、名前が空なら、記述子か今のディレクトリそのもの @test(files_match_linux)
    /// - 変える: self.disk
    /// - 失敗: 変えうる self.disk — たどったリンクの読んだ時刻だけ
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, u32, &[u8], u32) -> Result<Shape, Failure>)]
    fn shape_at(&mut self, from: u32, name: &[u8], flags: u32) -> Result<Shape, Failure> {
        if name.is_empty() && flags & AT_EMPTY_PATH != 0 {
            return if from == AT_CURRENT { self.disk.files.stat_current().map_err(failure).and_then(Shape::of) } else { self.shape_open(from.cast_signed()) };
        }
        self.disk.files.stat(Path { from: start(from), name }, flags & NO_FOLLOW == 0).map_err(failure).and_then(Shape::of)
    }

    /// fstatat64(2)・stat64(2) など。
    ///
    /// # 契約
    /// - 拒む: 知らない旗なら EINVAL、名前に触れられなければ EFAULT、無いか、たどれないか、欄に収まらなければその理由
    /// - 後: `out` に状態の並び @test(files_match_linux)
    /// - 変える: self.disk, self.memory
    /// - 失敗: 変えうる self.disk, self.memory — たどったリンクの読んだ時刻と、前の部分を書いた後で断る
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, u32, Address, Address, u32, Layout) -> Result<u64, Failure>)]
    pub(super) fn stat(&mut self, from: u32, name: Address, out: Address, flags: u32, layout: Layout) -> Result<u64, Failure> {
        if flags & !FSTATAT_FLAGS != 0 {
            return Err(Errno::Invalid.into());
        }
        let name = self.name_or_empty(name, flags)?;
        let shape = self.shape_at(from, &name, flags)?;
        self.tell(shape, out, layout)
    }

    /// fstat64(2)・fstat(2)。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ EBADF、欄に収まらなければ EOVERFLOW、書けなければ EFAULT
    /// - 後: `out` に状態の並び @test(files_match_linux)
    /// - 変える: self.memory
    /// - 失敗: 変えうる self.memory — 前の部分を書いた後で断る
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, i32, Address, Layout) -> Result<u64, Failure>)]
    pub(super) fn stat_open(&mut self, fd: i32, out: Address, layout: Layout) -> Result<u64, Failure> {
        let shape = self.shape_open(fd)?;
        self.tell(shape, out, layout)
    }

    /// 状態 `shape` を `layout` の並びで書く。
    ///
    /// # 契約
    /// - 拒む: 欄に収まらなければ EOVERFLOW、書けなければ EFAULT
    /// - 後: 並びの全ての欄。stat64 の間の空きは書かない @test(files_match_linux)
    /// - 変える: self.memory
    /// - 失敗: 変えうる self.memory — 前の部分を書いた後で断る
    ///
    /// 篩型で絞らない: 番地はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, Shape, Address, Layout) -> Result<u64, Failure>)]
    fn tell(&mut self, shape: Shape, out: Address, layout: Layout) -> Result<u64, Failure> {
        let mut put = |at: u64, bytes: &[u8]| -> Result<(), Failure> {
            if self.memory.copy_out(out.wrapping_add(at), bytes)? < bytes.len() { Err(Errno::BadAddress.into()) } else { Ok(()) }
        };
        let times = [shape.times.accessed, shape.times.modified, shape.times.changed];
        let halves = times.iter().flat_map(|time| [low(time.seconds.cast_unsigned()), time.nanos.to_le_bytes()]).collect::<Vec<_>>().concat();
        match layout {
            Layout::Long => {
                let mut bytes = [u64::from(shape.device), shape.number].map(u64::to_le_bytes).concat();
                bytes.extend([shape.mode, shape.links, shape.owner.user, shape.owner.group].map(u32::to_le_bytes).concat());
                bytes.extend([shape.special.into(), 0, shape.size, shape.block.into(), shape.blocks].map(u64::to_le_bytes).concat());
                bytes.extend(times.iter().flat_map(|time| [time.seconds.cast_unsigned(), time.nanos.into()]).flat_map(u64::to_le_bytes));
                bytes.extend([0; 8]);
                put(0, &bytes)?;
            }
            Layout::Wide => {
                put(0, &u64::from(shape.device).to_le_bytes())?;
                put(12, &[low(shape.number), shape.mode.to_le_bytes(), shape.links.to_le_bytes(), shape.owner.user.to_le_bytes(), shape.owner.group.to_le_bytes(), shape.special.to_le_bytes(), [0; 4]].concat())?;
                put(44, &shape.size.to_le_bytes())?;
                put(52, &shape.block.to_le_bytes())?;
                put(56, &shape.blocks.to_le_bytes())?;
                put(64, &halves)?;
                put(88, &shape.number.to_le_bytes())?;
            }
            Layout::Narrow => {
                if shape.size > SMALL_END.cast_unsigned() || shape.links > 0xFFFF {
                    return Err(Errno::Overflow.into());
                }
                let words = [shape.mode, shape.links, narrow(shape.owner.user), narrow(shape.owner.group)].map(half).concat();
                put(0, &[&shape.device.to_le_bytes()[..], &low(shape.number), &words, &shape.special.to_le_bytes(), &low(shape.size), &shape.block.to_le_bytes(), &low(shape.blocks), &halves, &[0; 8]].concat())?;
            }
        }
        Ok(0)
    }

    /// statx(2)。
    ///
    /// # 契約
    /// - 拒む: 名前に触れられなければ EFAULT、使えない欄か旗なら EINVAL、無いか、たどれなければその理由
    /// - 後: `out` に 256 バイトの状態の並び @test(files_match_linux)
    /// - 変える: self.disk, self.memory
    /// - 失敗: 変えうる self.disk, self.memory — たどったリンクの読んだ時刻と、前の部分を書いた後で断る
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, u32, Address, u32, u32, Address) -> Result<u64, Failure>)]
    pub(super) fn stat_extended(&mut self, from: u32, name: Address, flags: u32, mask: u32, out: Address) -> Result<u64, Failure> {
        if mask & RESERVED != 0 || flags & !STATX_FLAGS != 0 || flags & STATX_SYNC == STATX_SYNC {
            return Err(Errno::Invalid.into());
        }
        let name = self.name_or_empty(name, flags)?;
        let shape = self.shape_at(from, &name, flags)?;
        let field = |time: Time| [time.seconds.to_le_bytes(), u64::from(time.nanos).to_le_bytes()].concat();
        // (作った時刻は、頼まれたときだけ、持つものだけが答える)
        let (known, born) = if shape.born && mask & BORN != 0 { (BASIC | BORN, shape.times.born) } else { (BASIC, Time::default()) };
        let mut bytes = [known.to_le_bytes(), shape.block.to_le_bytes(), [0; 4], [0; 4], shape.links.to_le_bytes(), shape.owner.user.to_le_bytes(), shape.owner.group.to_le_bytes(), shape.mode.to_le_bytes()].concat();
        bytes.extend([shape.number, shape.size, shape.blocks, 0].map(u64::to_le_bytes).concat());
        bytes.extend([shape.times.accessed, born, shape.times.changed, shape.times.modified].map(field).concat());
        bytes.extend([shape.special >> 8, shape.special & 0xFF, 0, shape.device].map(u32::to_le_bytes).concat());
        bytes.resize(256, 0);
        if self.memory.copy_out(out, &bytes)? < bytes.len() { Err(Errno::BadAddress.into()) } else { Ok(0) }
    }
}
