//! `/proc` の列挙の中の、名前の位置。

use crate::{Answer, Failure};

/// `/proc` の列挙の中の、`net`・`sys`・`stat`・`mounts` の位置 (`net` は `.` と `..` の次)。
const NETWORK_PLACE: i64 = 2;
const SYSTEM_PLACE: i64 = 3;
const STATISTICS_PLACE: i64 = 4;
const MOUNTS_PLACE: i64 = 5;
/// `uptime`・`cpuinfo`・`loadavg`・`meminfo` の位置。Linux はプロセスでない名前を、長さの順、同じ長さはバイトの順に並べる。
const UPTIME_PLACE: i64 = 6;
const PROCESSORS_PLACE: i64 = 7;
const LOAD_PLACE: i64 = 8;
const MEMORY_PLACE: i64 = 9;
/// `modules`・`version`・`partitions`・`filesystems`・`vmstat`・`sysvipc`・`locks`・`bus`・`fs`・`swaps`・`tty` の位置。
const MODULES_PLACE: i64 = 10;
const VERSION_PLACE: i64 = 11;
const PARTITIONS_PLACE: i64 = 12;
const FILESYSTEMS_PLACE: i64 = 13;
const PAGING_PLACE: i64 = 14;
const LISTINGS_PLACE: i64 = 15;
const LOCKS_PLACE: i64 = 16;
const BUS_PLACE: i64 = 17;
const FS_PLACE: i64 = 18;
const SWAPS_PLACE: i64 = 19;
const TTY_PLACE: i64 = 20;
/// `/proc` の列挙の中の、`self` と `thread-self` の位置 (Linux の FIRST_PROCESS_ENTRY とその次)。
const SELF_PLACE: i64 = 256;
const THREAD_SELF_PLACE: i64 = 257;
/// 番号 0 のプロセスの位置 (Linux の TGID_OFFSET)。
const PROCESS_PLACE: i64 = 258;

/// `/proc` の中の名前 `text` の位置。
pub(super) fn place_in_processes(text: &[u8]) -> Answer<i64> {
    if text == b"self" {
        return Ok(SELF_PLACE);
    }
    if text == b"thread-self" {
        return Ok(THREAD_SELF_PLACE);
    }
    // (プロセスでない名前は、Linux では `self` より前に並ぶ)
    match text {
        b"net" => return Ok(NETWORK_PLACE),
        b"sys" => return Ok(SYSTEM_PLACE),
        b"stat" => return Ok(STATISTICS_PLACE),
        b"mounts" => return Ok(MOUNTS_PLACE),
        b"uptime" => return Ok(UPTIME_PLACE),
        b"cpuinfo" => return Ok(PROCESSORS_PLACE),
        b"loadavg" => return Ok(LOAD_PLACE),
        b"meminfo" => return Ok(MEMORY_PLACE),
        b"modules" => return Ok(MODULES_PLACE),
        b"version" => return Ok(VERSION_PLACE),
        b"partitions" => return Ok(PARTITIONS_PLACE),
        b"filesystems" => return Ok(FILESYSTEMS_PLACE),
        b"vmstat" => return Ok(PAGING_PLACE),
        b"sysvipc" => return Ok(LISTINGS_PLACE),
        b"locks" => return Ok(LOCKS_PLACE),
        b"bus" => return Ok(BUS_PLACE),
        b"fs" => return Ok(FS_PLACE),
        b"swaps" => return Ok(SWAPS_PLACE),
        b"tty" => return Ok(TTY_PLACE),
        _ => {}
    }
    let unknown = Failure::Broken("/proc の知らない名前");
    let Ok(text) = std::str::from_utf8(text) else { return Err(unknown) };
    let Ok(number) = text.parse::<u32>() else { return Err(unknown) };
    Ok(PROCESS_PLACE.saturating_add(number.into()))
}
