//! 繋ぎごとの設定と、その見せ方。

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
    pub(super) const fn flags(self) -> u64 {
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
