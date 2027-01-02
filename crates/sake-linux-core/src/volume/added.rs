//! 後から繋いだ所の、`/proc/<番号>/mounts` と `mountinfo` の行。

use super::{LISTED, Listed, Mount, Room, added_number, mount_number, settings};

/// tmpfs の根の、何も指定しないときの権限。
const DEFAULT_MODE: u16 = 0o1777;

/// 起動のときからある所のうち、`mountinfo` に出るもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Builtin {
    /// 根の木。
    Root,
    /// `/sys`。
    System,
    /// `/proc`。
    Processes,
    /// `/dev`。
    Devices,
    /// `/dev/shm`。
    Shared,
}

impl Builtin {
    /// [`LISTED`] の行。
    const fn listed(self) -> &'static Listed {
        let [root, system, processes, devices, shared] = &LISTED;
        match self {
            Builtin::Root => root,
            Builtin::System => system,
            Builtin::Processes => processes,
            Builtin::Devices => devices,
            Builtin::Shared => shared,
        }
    }
}

/// 繋いだ先のある所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Parent {
    /// 後から繋いだ所と、その繋ぎの番号。
    Added(u32),
    /// 起動のときからある所。
    Built(Mount),
}

/// 繋いだもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Contents<'a> {
    /// `mount` で作った tmpfs。
    Temporary {
        /// tmpfs の番号 ([`Mount::Temporary`])。
        instance: u32,
        /// 繋いだものの名前。
        source: &'a [u8],
        /// 根の権限。
        mode: u16,
        /// 根の持ち主の利用者。
        user: u32,
        /// 根の持ち主のグループ。
        group: u32,
    },
    /// 起動のときからある所の一部 (bind)。
    Built(Builtin),
}

/// 後から繋いだ一つの所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Added<'a> {
    /// 繋ぎの番号。
    pub id: u32,
    /// 繋いだ先のある所。
    pub parent: Parent,
    /// 繋いだもの。
    pub contents: Contents<'a>,
    /// 置き場所の中の、繋いだ所の根の名前。
    pub root: &'a [u8],
    /// 繋いだ先の名前。
    pub point: &'a [u8],
    /// `MS_NOSUID`。
    pub nosuid: bool,
    /// `MS_NODEV`。
    pub nodev: bool,
}

/// 名前の中の空白・タブ・改行・`\` を、8 進の 3 桁にする (Linux の `mangle`)。
fn mangle(name: &[u8], out: &mut Vec<u8>) {
    for &byte in name {
        match byte {
            b' ' | b'\t' | b'\n' | b'\\' => out.extend_from_slice(format!("\\{byte:03o}").as_bytes()),
            _ => out.push(byte),
        }
    }
}

/// tmpfs の、既定と違う設定 (Linux の `shmem_show_options`)。
fn temporary_settings(mode: u16, user: u32, group: u32) -> String {
    let mut settings = String::new();
    if mode != DEFAULT_MODE {
        settings = format!(",mode={mode:03o}");
    }
    if user != 0 {
        settings = format!("{settings},uid={user}");
    }
    if group != 0 {
        settings = format!("{settings},gid={group}");
    }
    format!("{settings},inode64")
}

impl Added<'_> {
    /// 繋ぎごとの設定。
    fn options(&self) -> String {
        format!("rw{}{},relatime", if self.nosuid { ",nosuid" } else { "" }, if self.nodev { ",nodev" } else { "" })
    }

    /// ファイルシステムの種類と、その側の設定と、繋いだものの名前と、装置の番号。
    fn filesystem(&self, room: Room) -> (&'static str, String, &[u8], u32) {
        match self.contents {
            Contents::Temporary { instance, source, mode, user, group } => ("tmpfs", temporary_settings(mode, user, group), source, Mount::Temporary(instance).device()),
            Contents::Built(built) => {
                let listed = built.listed();
                (listed.kind, settings(listed, room), listed.source.as_bytes(), listed.mount.device())
            }
        }
    }

    pub(super) fn table_line(&self, room: Room, out: &mut Vec<u8>) {
        let (kind, settings, source, _) = self.filesystem(room);
        mangle(source, out);
        out.push(b' ');
        mangle(self.point, out);
        out.extend_from_slice(format!(" {kind} {}{settings} 0 0\n", self.options()).as_bytes());
    }

    pub(super) fn info_line(&self, room: Room, out: &mut Vec<u8>) {
        let (kind, settings, source, device) = self.filesystem(room);
        let parent = match self.parent {
            Parent::Added(id) => added_number(id),
            Parent::Built(mount) => mount_number(mount),
        };
        out.extend_from_slice(format!("{} {parent} 0:{device} ", added_number(self.id)).as_bytes());
        mangle(self.root, out);
        out.push(b' ');
        mangle(self.point, out);
        out.extend_from_slice(format!(" {} - {kind} ", self.options()).as_bytes());
        mangle(source, out);
        out.extend_from_slice(format!(" rw{settings}\n").as_bytes());
    }
}
