//! `ioctl` の命令の番号の分け方。

/// 装置だけが知る命令の組の番号 (フロッピー・HDIO・ブロック装置・コンソール・loop・VT・watchdog・RTC)。
const DEVICE_FAMILIES: [u8; 8] = [0x02, 0x03, 0x12, 0x4B, 0x4C, 0x56, 0x57, 0x70];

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
    let mut at = 0;
    while at < DEVICE_FAMILIES.len() {
        if DEVICE_FAMILIES[at] == family {
            return true;
        }
        at += 1;
    }
    false
}
