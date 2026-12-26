//! `ioctl` の命令の番号の分け方。

/// `command` が、ある装置だけが知る命令か。その装置でない記述子は知らない命令として断る
/// (普通の利用者で測った: `guest/linux/process.c` の場面 `device_commands`)。
///
/// # 契約
/// - 後: 命令の 2 バイト目が装置の組の番号なら `true` @test(processes_behave_like_linux)
///
/// 篩型で絞らない: 番号はどの値でも (ゲストが決める)
#[must_use]
pub const fn for_a_device(command: u32) -> bool {
    let [_, family, ..] = command.to_le_bytes();
    // フロッピー、HDIO、ブロック装置、コンソール (0x4B と 0x56)、loop、watchdog、RTC の組。
    matches!(family, 0x02 | 0x03 | 0x12 | 0x4B | 0x4C | 0x56 | 0x57 | 0x70)
}
