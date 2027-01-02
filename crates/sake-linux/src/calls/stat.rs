//! ファイルの状態: stat64・stat・statx の欄の並び。

use sake_files::Links;
use sake_linux_core::userns::{Global, View};
use sake_core::host::{Clock, Console, Control};
use sake_files::store::Store;
use sake_files::{Identity, Kind, Mounted, Path, Shown, Stat, Time, Times, Device, outside_number, pipe_number};
use sake_guestmem::region::Region;

use crate::abi::Abi;
use crate::calls::{Address, Name, Service};
use crate::calls::files::{AT_CURRENT, AT_EMPTY_PATH, failure, start};
use crate::calls::{narrow, volume};
use crate::end::state;
use crate::errno::Errno;
use crate::input::Input;
use crate::mman::Failure;
use sake_linux_core::inode::{Attributes, Stamp};
use sake_linux_core::volume::Mount;
pub(super) use sake_linux_core::inode::Layout;

/// 一つの塊の大きさ (st_blksize)。
const BLOCK: u32 = 4096;
/// `/proc` の下の塊の大きさ。
const PROC_BLOCK: u32 = 1024;
/// 木の番号 `number` のものの inode の番号 (0 は無いことを表すので、1 から数える)。
pub(crate) const fn inode_of(number: u64) -> u64 {
    number.saturating_add(1)
}

/// 木の中のものの inode の番号。
fn node_inode(stat: &Stat) -> u64 {
    // (名前空間の番号は、リンクの指す名前の番号そのもの)
    if stat.mounted == Mounted::Namespaces { stat.number } else { inode_of(stat.number) }
}

/// `shown` の inode の番号。`stat` の答えと `/proc` に書く番号は、どれもこれ。
///
/// # 契約
/// - 後: `fstat` の `st_ino` と同じ @test(lock_listing_matches_linux)
pub(crate) fn shown_inode(shown: &Shown) -> u64 {
    match shown {
        Shown::Node(stat) => node_inode(stat),
        Shown::Pipe { number, .. } | Shown::Socket { number, .. } | Shown::Ring { number, .. } => pipe_number(*number),
        Shown::Outside(outside) => outside_number(*outside),
        Shown::Anonymous => ANONYMOUS_NUMBER,
    }
}

/// 根の木の置き場所の番号 (st_dev)。
pub(crate) const DEVICE: u32 = Mount::Root.device();
/// パイプの置き場所の番号。
const PIPE_DEVICE: u32 = Mount::Pipes.device();
/// sockfs の装置番号。
const SOCKET_DEVICE: u32 = Mount::Sockets.device();
/// anon_inodefs の装置番号と、その一つだけの節の番号。
const ANONYMOUS_DEVICE: u32 = Mount::Anonymous.device();
const ANONYMOUS_NUMBER: u64 = 1;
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

/// 大きさの欄が 64 ビットの、`abi` の並び。
///
/// # 契約
/// - 後: i386 は stat64、Arm64 と x86-64 はそれぞれの stat @test(files_match_linux) @test(sake-linux::arm64 arm64::programs_end_like_linux)
pub(super) const fn whole(abi: Abi) -> Layout {
    match abi {
        Abi::I386 => Layout::Wide,
        Abi::Arm64 => Layout::Long,
        Abi::X64 => Layout::X64,
    }
}

/// ファイルの層の時刻を、並びにする形に。
const fn stamp(time: Time) -> Stamp {
    Stamp { seconds: time.seconds, nanos: time.nanos }
}

/// statx の欄と旗が使えるか。
pub(super) const fn admit_statx(flags: u32, mask: u32) -> Result<(), Errno> {
    if mask & RESERVED != 0 || flags & !STATX_FLAGS != 0 || flags & STATX_SYNC == STATX_SYNC { Err(Errno::Invalid) } else { Ok(()) }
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
            Kind::Fifo => 0o010_000,
            Kind::Socket => 0o140_000,
        };
        let special = match stat.kind {
            Kind::Device(device) => numbered(device),
            Kind::File | Kind::Directory | Kind::Link | Kind::Fifo | Kind::Socket => 0,
        };
        Ok(Shape {
            device: volume::mount(stat.mounted).device(),
            number: node_inode(&stat),
            mode: kind | u32::from(stat.mode),
            links: u32::try_from(stat.links).map_err(|_| state("リンク数"))?,
            owner: stat.owner,
            size: stat.size,
            block: if stat.mounted == Mounted::Processes { PROC_BLOCK } else { BLOCK },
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
        // (端末は大きい番号が 5 の 2 と、136 の下)
        Device::Ptmx => return 0x502,
        Device::Tty => return 0x500,
        Device::Terminal(number) => return sake_linux_core::ttyctl::device_number(number),
        Device::Null => 3,
        Device::Zero => 5,
        Device::Full => 7,
        Device::Random => 8,
        Device::Urandom => 9,
        Device::KernelLog => 11,
    };
    0x100 | minor
}

impl Shape {
    /// 並びにする状態。持ち主は `view` から見た番号。
    fn attributes(&self, view: View) -> Attributes {
        let times = self.times;
        Attributes {
            device: self.device,
            number: self.number,
            mode: self.mode,
            links: self.links,
            user: view.users.seen(Global::new(self.owner.user)),
            group: view.groups.seen(Global::new(self.owner.group)),
            size: self.size,
            block: self.block,
            blocks: self.blocks,
            accessed: stamp(times.accessed),
            modified: stamp(times.modified),
            changed: stamp(times.changed),
            born: if self.born { Some(stamp(times.born)) } else { None },
            special: self.special,
        }
    }
}

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// 開いたものの示し方。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ EBADF
    /// - 後: 木の中のものはその状態、パイプは大きさ 0 の、持ち主だけが読み書きできるもの @test(files_match_linux)
    fn shape_open(&self, fd: i32) -> Result<Shape, Failure> {
        let shown = self.disk.files.stat_open(fd).map_err(failure)?;
        self.shape_of(shown)
    }

    /// `shown` の示し方。
    fn shape_of(&self, shown: Shown) -> Result<Shape, Failure> {
        let identity = self.identity();
        let pipe = |number, mode: u16, times| Shape { block: BLOCK, device: PIPE_DEVICE, number, mode: 0o010_000 | u32::from(mode), links: 1, owner: Identity { user: identity.user.number(), group: identity.group.number() }, size: 0, blocks: 0, times, born: false, special: 0 };
        let now = self.disk.started;
        let number = shown_inode(&shown);
        Ok(match shown {
            Shown::Node(stat) => Shape::of(stat)?,
            // (種類の無い、root の持つ、始めからある節)
            Shown::Anonymous => Shape { device: ANONYMOUS_DEVICE, mode: 0o600, owner: Identity { user: 0, group: 0 }, ..pipe(number, 0, Times { accessed: now, modified: now, changed: now, born: now }) },
            // (輪の節は anon_inode でも一つずつ作られ、作った利用者のもの)
            Shown::Ring { owner, .. } => Shape { device: ANONYMOUS_DEVICE, mode: 0o600, owner, ..pipe(number, 0, Times { accessed: now, modified: now, changed: now, born: now }) },
            Shown::Outside(_) => pipe(number, 0o600, Times { accessed: now, modified: now, changed: now, born: now }),
            Shown::Pipe { mode, times, .. } => pipe(number, mode, times),
            Shown::Socket { mode, times, .. } => Shape { device: SOCKET_DEVICE, mode: 0o140_000 | u32::from(mode), ..pipe(number, mode, times) },
        })
    }

    /// 名前か、空の名前と記述子の指すものの示し方。
    ///
    /// # 契約
    /// - 拒む: 無いか、たどれなければその理由
    /// - 後: 空の名前を許し、名前が空なら、記述子か今のディレクトリそのもの @test(files_match_linux)
    /// - 失敗: 変えうる self.disk — たどったリンクの読んだ時刻だけ
    #[flux_rs::spec(fn(&mut Self, u32, &[u8], u32) -> Result<Shape, Failure>)]
    fn shape_at(&mut self, from: u32, name: &[u8], flags: u32) -> Result<Shape, Failure> {
        if name.is_empty() && flags & AT_EMPTY_PATH != 0 {
            return if from == AT_CURRENT { self.disk.files.stat_current().map_err(failure).and_then(Shape::of) } else { self.shape_open(from.cast_signed()) };
        }
        let shown = self.disk.files.shown(Path { from: start(from), name }, if flags & NO_FOLLOW == 0 { Links::Follow } else { Links::Keep }).map_err(failure)?;
        self.shape_of(shown)
    }

    /// fstatat64(2)・stat64(2) など。
    ///
    /// # 契約
    /// - 拒む: 知らない旗なら EINVAL、名前に触れられなければ EFAULT、無いか、たどれないか、欄に収まらなければその理由
    /// - 後: `out` に状態の並び @test(files_match_linux)
    /// - 失敗: 変えうる self.disk, self.memory — たどったリンクの読んだ時刻と、前の部分を書いた後で断る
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
    /// - 失敗: 変えうる self.memory — 前の部分を書いた後で断る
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
    /// - 失敗: 変えうる self.memory — 前の部分を書いた後で断る
    #[flux_rs::spec(fn(&mut Self, Shape, Address, Layout) -> Result<u64, Failure>)]
    fn tell(&mut self, shape: Shape, out: Address, layout: Layout) -> Result<u64, Failure> {
        let mut attributes = shape.attributes(self.view());
        if layout == Layout::Narrow {
            attributes.user = narrow(attributes.user);
            attributes.group = narrow(attributes.group);
        }
        for (at, bytes) in attributes.fields(layout)? {
            if self.memory.copy_out(out.wrapping_add(at), &bytes)? < bytes.len() {
                return Err(Errno::BadAddress.into());
            }
        }
        Ok(0)
    }

    /// statx(2)。
    ///
    /// # 契約
    /// - 拒む: 名前に触れられなければ EFAULT、使えない欄か旗なら EINVAL、無いか、たどれなければその理由
    /// - 後: `out` に 256 バイトの状態の並び @test(files_match_linux)
    /// - 失敗: 変えうる self.disk, self.memory — たどったリンクの読んだ時刻と、前の部分を書いた後で断る
    #[flux_rs::spec(fn(&mut Self, u32, Name, u32, u32, Address) -> Result<u64, Failure>)]
    pub(super) fn stat_extended(&mut self, from: u32, name: Name, flags: u32, mask: u32, out: Address) -> Result<u64, Failure> {
        admit_statx(flags, mask)?;
        let name = self.fetched_name(name)?;
        let shape = self.shape_at(from, &name, flags)?;
        let bytes = shape.attributes(self.view()).extended(mask);
        if self.memory.copy_out(out, &bytes)? < bytes.len() { Err(Errno::BadAddress.into()) } else { Ok(0) }
    }
}
