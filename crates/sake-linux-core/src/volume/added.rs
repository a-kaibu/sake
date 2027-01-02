//! 後から繋いだ tmpfs の、`/proc/<番号>/mounts` と `mountinfo` の行。

use super::{Mount, mount_number};

/// tmpfs の根の、何も指定しないときの権限。
const DEFAULT_MODE: u16 = 0o1777;

/// 繋いだ先のある所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Parent {
    /// 後から繋いだ所と、その tmpfs の番号。
    Added(u32),
    /// 起動のときからある所。
    Built(Mount),
}

/// 後から繋いだ一つの所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Added<'a> {
    /// 繋いだ先のある所。
    pub parent: Parent,
    /// 所。
    pub mount: Mount,
    /// 繋いだ先の名前。
    pub point: &'a [u8],
    /// 繋いだものの名前。
    pub source: &'a [u8],
    /// `MS_NOSUID`。
    pub nosuid: bool,
    /// `MS_NODEV`。
    pub nodev: bool,
    /// 根の権限。
    pub mode: u16,
    /// 根の持ち主の利用者。
    pub user: u32,
    /// 根の持ち主のグループ。
    pub group: u32,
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

impl Added<'_> {
    /// 繋ぎごとの設定。
    fn options(&self) -> String {
        format!("rw{}{},relatime", if self.nosuid { ",nosuid" } else { "" }, if self.nodev { ",nodev" } else { "" })
    }

    /// ファイルシステムの側の、既定と違う設定 (Linux の `shmem_show_options`)。
    fn settings(&self) -> String {
        let mut settings = String::new();
        if self.mode != DEFAULT_MODE {
            settings = format!(",mode={:03o}", self.mode);
        }
        if self.user != 0 {
            settings = format!("{settings},uid={}", self.user);
        }
        if self.group != 0 {
            settings = format!("{settings},gid={}", self.group);
        }
        format!("{settings},inode64")
    }

    pub(super) fn table_line(&self, out: &mut Vec<u8>) {
        mangle(self.source, out);
        out.push(b' ');
        mangle(self.point, out);
        out.extend_from_slice(format!(" tmpfs {}{} 0 0\n", self.options(), self.settings()).as_bytes());
    }

    pub(super) fn info_line(&self, out: &mut Vec<u8>) {
        let parent = match self.parent {
            Parent::Added(number) => mount_number(Mount::Temporary(number)),
            Parent::Built(mount) => mount_number(mount),
        };
        let number = mount_number(self.mount);
        out.extend_from_slice(format!("{number} {parent} 0:{} / ", self.mount.device()).as_bytes());
        mangle(self.point, out);
        out.extend_from_slice(format!(" {} - tmpfs ", self.options()).as_bytes());
        mangle(self.source, out);
        out.extend_from_slice(format!(" rw{}\n", self.settings()).as_bytes());
    }
}
