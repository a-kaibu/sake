//! `statfs` の並びと、`/proc/mounts` の内容。

use crate::errno::Errno;

/// 塊のバイト数。
const BLOCK: u64 = 4096;
/// 名前の長さの上限。
const NAME_LIMIT: u64 = 255;
/// 繋いだ tmpfs の装置の番号の始まり。
const FIRST_TEMPORARY: u32 = 40;
/// `f_flags`: 値が正しい印。
const VALID: u64 = 0x20;
/// `f_flags`: 読んだ時刻を必要なときだけ書き換える。
const RELATIME: u64 = 0x1000;

/// ものの置かれている所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mount {
    /// 根の木 (tmpfs)。
    Root,
    /// `/proc`。
    Processes,
    /// `/dev`。
    Devices,
    /// `/dev/shm` (tmpfs)。
    Shared,
    /// パイプ。
    Pipes,
    /// ソケット (sockfs)。
    Sockets,
    /// 名前の無い節 (anon_inodefs)。
    Anonymous,
    /// 名前空間の節 (nsfs)。
    Namespaces,
    /// `/sys` (sysfs)。
    System,
    /// `mount` で繋いだ tmpfs と、その番号。
    Temporary(u32),
}

impl Mount {
    /// `f_type` (`include/uapi/linux/magic.h`)。
    const fn magic(self) -> u64 {
        match self {
            Mount::Root | Mount::Devices | Mount::Shared | Mount::Temporary(_) => 0x0102_1994,
            Mount::Processes => 0x9fa0,
            Mount::Pipes => 0x5049_5045,
            Mount::Sockets => 0x534F_434B,
            Mount::Anonymous => 0x0904_1934,
            Mount::Namespaces => 0x6E73_6673,
            Mount::System => 0x6265_6572,
        }
    }

    /// 置き場所の番号 (`st_dev` と `f_fsid` の下の語)。大きい番号は 0。
    #[must_use]
    pub const fn device(self) -> u32 {
        match self {
            Mount::Root => 32,
            Mount::Processes => 21,
            Mount::Devices => 6,
            Mount::Shared => 26,
            Mount::Pipes => 14,
            Mount::Sockets => 9,
            Mount::Anonymous => 15,
            Mount::Namespaces => 4,
            Mount::System => 22,
            // (名前の無い装置の番号は、始めからある所の後に続く)
            Mount::Temporary(number) => FIRST_TEMPORARY.saturating_add(number),
        }
    }

    /// `f_flags`。
    const fn flags(self) -> u64 {
        match self {
            Mount::Root | Mount::Processes | Mount::Devices | Mount::Shared | Mount::System | Mount::Temporary(_) => VALID | RELATIME,
            Mount::Pipes | Mount::Sockets | Mount::Anonymous | Mount::Namespaces => VALID,
        }
    }
}

/// 一つの所の大きさ。塊は 4096 バイト。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Volume {
    /// 所。
    pub mount: Mount,
    /// 全ての塊の数。
    pub blocks: u64,
    /// 空いた塊の数。
    pub free: u64,
    /// 持てるものの数。
    pub files: u64,
    /// 後いくつ持てるか。
    pub free_files: u64,
    /// 通った繋ぎの設定。
    pub settings: Settings,
}

/// 繋ぎごとの設定。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Settings {
    /// `MS_RDONLY`。
    pub read_only: bool,
    /// `MS_NOSUID`。
    pub nosuid: bool,
    /// `MS_NODEV`。
    pub nodev: bool,
    /// `MS_NOEXEC`。
    pub noexec: bool,
}

impl Settings {
    /// `f_flags` の旗 (`ST_RDONLY`・`ST_NOSUID`・`ST_NODEV`・`ST_NOEXEC`)。
    const fn flags(self) -> u64 {
        (if self.read_only { 1 } else { 0 }) | (if self.nosuid { 2 } else { 0 }) | (if self.nodev { 4 } else { 0 }) | (if self.noexec { 8 } else { 0 })
    }

    /// `/proc/<番号>/mounts` と `mountinfo` の、繋ぎごとの設定の欄。
    pub(crate) fn options(self) -> String {
        let mut options = String::from(if self.read_only { "ro" } else { "rw" });
        for (set, name) in [(self.nosuid, ",nosuid"), (self.nodev, ",nodev"), (self.noexec, ",noexec")] {
            if set {
                options.push_str(name);
            }
        }
        options.push_str(",relatime");
        options
    }
}

/// 構造体の並び。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Record {
    /// i386 の `struct statfs` (語は 32 ビット)。
    Narrow,
    /// i386 の `struct statfs64`。
    Wide,
    /// 64 ビットの `struct statfs`。
    Long,
}

impl Record {
    /// 構造体のバイト数。
    #[must_use]
    pub const fn size(self) -> usize {
        match self {
            Record::Narrow => 64,
            Record::Wide => 84,
            Record::Long => 120,
        }
    }
}

/// `volume` を `record` の並びにする。
///
/// # 契約
/// - 拒む: 32 ビットの欄に収まらない数があれば EOVERFLOW
/// - 後: [`Record::size`] バイトで、残りの欄は 0 @test(files_match_linux) @test(sake-linux-core volume::tests::records_hold_the_numbers)
///
/// # Errors
///
/// 欄に収まらなければ [`Errno::Overflow`]。
pub fn record(volume: Volume, record: Record) -> Result<Vec<u8>, Errno> {
    let Volume { mount, blocks, free, files, free_files, settings } = volume;
    // (空きはどの利用者にも同じ。f_fsid は二つの 32 ビットの語)
    let counts = [blocks, free, free, files, free_files];
    let tail = [NAME_LIMIT, BLOCK, mount.flags() | settings.flags()];
    let (word, count) = match record {
        Record::Narrow => (4, 4),
        Record::Wide => (4, 8),
        Record::Long => (8, 8),
    };
    let mut out = Vec::with_capacity(record.size());
    put(&mut out, mount.magic(), word)?;
    put(&mut out, BLOCK, word)?;
    for value in counts {
        put(&mut out, value, count)?;
    }
    put(&mut out, mount.device().into(), 4)?;
    put(&mut out, 0, 4)?;
    for value in tail {
        put(&mut out, value, word)?;
    }
    out.resize(record.size(), 0);
    Ok(out)
}

/// `value` の下の `width` バイトを足す。
fn put(out: &mut Vec<u8>, value: u64, width: usize) -> Result<(), Errno> {
    let bytes = value.to_le_bytes();
    let (low, high) = bytes.split_at_checked(width).ok_or(Errno::Overflow)?;
    if high.iter().any(|byte| *byte != 0) {
        return Err(Errno::Overflow);
    }
    out.extend_from_slice(low);
    Ok(())
}

/// 根の木の入れ物の大きさ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Room {
    /// 塊の数。
    pub blocks: u64,
    /// 置けるファイルの数。
    pub files: u64,
}

mod added;
pub use added::{Added, Builtin, Contents};

/// 繋いである一つの所。
struct Listed {
    mount: Mount,
    /// ファイルシステムの種類と、繋いだものの名前。
    kind: &'static str,
    source: &'static str,
    /// 大きさの設定を持つか。
    sized: bool,
}

/// 起動のときからある所の全て。始めが根。
const LISTED: [Listed; 5] = [
    Listed { mount: Mount::Root, kind: "tmpfs", source: "tmpfs", sized: true },
    Listed { mount: Mount::System, kind: "sysfs", source: "sysfs", sized: false },
    Listed { mount: Mount::Processes, kind: "proc", source: "proc", sized: false },
    Listed { mount: Mount::Devices, kind: "devtmpfs", source: "devtmpfs", sized: true },
    Listed { mount: Mount::Shared, kind: "tmpfs", source: "tmpfs", sized: true },
];
/// `mountinfo` の根の繋ぎの番号。続く所は一つずつ大きく、根の親は 1。
const FIRST_MOUNT: u32 = 21;

/// `mountinfo` に出ない所の番号の始まり。
const FIRST_UNLISTED: u32 = 10;

/// `mountinfo` の繋ぎの番号。`id` は繋ぎの番号で、根の木は 0。
#[must_use]
pub const fn listed_number(id: u32) -> u32 {
    FIRST_MOUNT.saturating_add(id)
}

/// `mountinfo` に出ない所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unlisted {
    /// パイプ。
    Pipes,
    /// ソケット。
    Sockets,
    /// 名前の無い節。
    Anonymous,
    /// 名前空間の節。
    Namespaces,
}

impl Unlisted {
    /// `fdinfo` の繋ぎの番号。`mountinfo` のどの行の番号とも違う。
    #[must_use]
    pub const fn number(self) -> u32 {
        let after = match self {
            Unlisted::Pipes => 0,
            Unlisted::Sockets => 1,
            Unlisted::Anonymous => 2,
            Unlisted::Namespaces => 3,
        };
        FIRST_UNLISTED.saturating_add(after)
    }
}

/// ファイルシステムの側の設定。
fn settings(listed: &Listed, Room { blocks, files }: Room) -> String {
    let kibibytes = blocks.saturating_mul(BLOCK / 1024);
    if listed.sized { format!(",size={kibibytes}k,nr_inodes={files}") } else { String::new() }
}

/// `/proc/<番号>/mounts` の内容。繋ぎの表の順の行。
///
/// # 契約
/// - 後: `attached` の一行ずつ @test(processes_behave_like_linux) @test(sake-linux-core volume::tests::the_mounts_are_listed)
#[must_use]
pub fn mounts(room: Room, attached: &[Added<'_>]) -> Vec<u8> {
    let mut out = Vec::new();
    for one in attached {
        one.table_line(room, &mut out);
    }
    out
}

/// `/proc/<番号>/mountinfo` の内容。
///
/// # 契約
/// - 後: [`mounts`] と同じ所で、装置の番号は [`Mount::device`] @test(processes_behave_like_linux) @test(sake-linux-core volume::tests::the_mount_information_names_the_devices)
#[must_use]
pub fn mount_info(room: Room, attached: &[Added<'_>]) -> Vec<u8> {
    let mut out = Vec::new();
    for one in attached {
        one.info_line(room, &mut out);
    }
    out
}

/// `/proc/filesystems` の内容。
///
/// # 契約
/// - 後: [`mounts`] に出る三つのファイルシステムの種類。どれも装置が要らない @test(processes_behave_like_linux) @test(sake-linux-core volume::tests::the_mounts_are_listed)
#[must_use]
pub fn filesystems() -> Vec<u8> {
    b"nodev\tsysfs\nnodev\ttmpfs\nnodev\tproc\nnodev\tdevtmpfs\n".to_vec()
}

#[cfg(test)]
mod tests;
