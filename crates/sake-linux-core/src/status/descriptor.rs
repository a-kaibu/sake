//! `/proc/<番号>/fdinfo` の内容。

/// `/proc/<番号>/fdinfo/<記述子>` の内容。旗は 8 進で、前に 0 を付ける。
///
/// # 契約
/// - 後: 位置、旗、所の番号、inode の番号の四行 @test(descriptor_details_match_linux)
#[must_use]
pub fn fdinfo(Opening { position, flags, mount, inode }: Opening) -> Vec<u8> {
    format!("pos:\t{position}\nflags:\t0{flags:o}\nmnt_id:\t{mount}\nino:\t{inode}\n").into_bytes()
}

/// `fdinfo` の四つの欄。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Opening {
    /// 位置。
    pub position: i64,
    /// 開いた旗。
    pub flags: u32,
    /// ある所の番号。
    pub mount: usize,
    /// inode の番号。
    pub inode: u64,
}
