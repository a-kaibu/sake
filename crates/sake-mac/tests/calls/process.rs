//! プロセスの素性、ディレクトリの列挙、stat と時刻。

use sake_core::host::WallClock;
use sake_host_fake::{Behavior, FakeHost};

use crate::guest::{DATA, Guest, OUT, long};

#[test]
fn a_process_is_who_it_says() {
    let mut guest = Guest::new();
    let mut number = |number| guest.call(number, &[]).unwrap().unwrap().0;
    let [pid, parent, user, effective_user, group, effective_group] = [20, 39, 24, 25, 47, 43].map(&mut number);
    assert_eq!((pid, parent, user, effective_user, group, effective_group), (2, 1, 501, 501, 20, 20));
    // macOS の記録 (kikizake mac/cases/process.txt) の関係
    assert!(user == effective_user && group == effective_group && pid > 1 && parent > 0 && pid != parent);
    // 作ったファイルは利用者のもの
    guest.put(DATA, b"who\0");
    assert_eq!(guest.call(5, &[DATA, 0x202, 0o644]), Ok(Ok((3, 0))));
    assert_eq!(guest.call(339, &[3, OUT]), Ok(Ok((0, 0))));
    let stat = guest.get(OUT, 144);
    assert_eq!(u64::from(u32::from_le_bytes([stat[16], stat[17], stat[18], stat[19]])), effective_user);
}

/// ディレクトリの列挙は、struct dirent の並びと、読み始めた位置と、終わりの旗を書く。
#[test]
fn a_directory_is_listed_as_dirents() {
    let mut guest = Guest::new();
    guest.put(DATA, b"Ab\0");
    guest.put(DATA + 0x10, b".\0");
    assert_eq!(guest.call(5, &[DATA, 0x201, 0o600]), Ok(Ok((3, 0))));
    assert_eq!(guest.call(5, &[DATA + 0x10, 0, 0]), Ok(Ok((4, 0))));
    assert_eq!(guest.call(344, &[4, OUT, 1024, OUT + 0x1000]), Ok(Ok((96, 0))));
    // 三つ目は名前 "Ab" の普通のファイル: 番号の後に、d_seekoff 0、長さ 32、名前の長さ 2、種類 8
    let third = guest.get(OUT + 64, 32);
    assert_eq!(third[8..24], [0, 0, 0, 0, 0, 0, 0, 0, 32, 0, 2, 0, 8, b'A', b'b', 0]);
    assert_eq!(guest.get(OUT + 1020, 4), [1, 0, 0, 0]);
    assert_eq!(guest.get(OUT + 0x1000, 8), [0; 8]);
    assert_eq!(guest.call(344, &[3, OUT, 1024, OUT + 0x1000]), Ok(Err(22)));
}

/// stat64 の系は XNU の並びの struct stat を書き、utimes の系は struct timeval を読む。
#[test]
fn stat_and_times_reach_the_guest() {
    let mut guest = Guest::with_hello(b'a', 0o640);
    assert_eq!(guest.call(338, &[DATA, OUT]), Ok(Ok((0, 0))));
    let stat = guest.get(OUT, 144);
    // st_mode, st_nlink, st_uid, st_size, st_blocks, st_blksize
    assert_eq!(stat[4..8], [0xA0, 0x81, 1, 0]);
    assert_eq!(stat[16..20], 501_u32.to_le_bytes());
    assert_eq!((long(&stat, 96), long(&stat, 104), long(&stat, 112)), (5, 8, 4096));
    assert!(long(&stat, 80) > 0, "作った時刻はホストの壁時計");
    // 読んだ時刻 -5 秒、変えた時刻 7 秒と 150 万マイクロ秒
    let timevals: Vec<u8> = [-5_i64, 0, 7, 1_500_000].iter().flat_map(|value| value.to_le_bytes()).collect();
    guest.put(DATA + 0x200, &timevals);
    assert_eq!(guest.call(138, &[DATA, DATA + 0x200]), Ok(Ok((0, 0))));
    assert_eq!(guest.call(340, &[DATA, OUT]), Ok(Ok((0, 0))));
    let stat = guest.get(OUT, 144);
    assert_eq!((long(&stat, 32), long(&stat, 40), long(&stat, 48), long(&stat, 56)), (-5, 0, 8, 500_000_000));
    // 番地が 0 なら今の時刻
    assert_eq!(guest.call(139, &[3, 0]), Ok(Ok((0, 0))));
    assert_eq!(guest.call(339, &[3, OUT]), Ok(Ok((0, 0))));
    assert!(long(&guest.get(OUT, 144), 48) > 8);
    assert_eq!(guest.call(138, &[DATA, 1]), Ok(Err(14)));
    assert_eq!(guest.call(338, &[DATA, 1]), Ok(Err(14)));
    // パイプ: 大きさは待っている長さ、塊は PIPE_SIZE
    assert_eq!(guest.call(42, &[]), Ok(Ok((4, 5))));
    assert_eq!(guest.call(4, &[5, DATA + 0x100, 5]), Ok(Ok((5, 0))));
    assert_eq!(guest.call(339, &[4, OUT]), Ok(Ok((0, 0))));
    let stat = guest.get(OUT, 144);
    assert_eq!(stat[4..8], [0xB0, 0x11, 0, 0]);
    assert_eq!((long(&stat, 96), long(&stat, 104), long(&stat, 112)), (5, 1, 16384));
    assert_eq!(guest.call(139, &[4, 0]), Ok(Err(22)));
}

/// 書く側の時刻は、作った時刻のままの読んだ時刻と、書くたびに進む変えた時刻。
#[test]
fn standard_output_keeps_the_times_of_its_writes() {
    let mut guest = Guest::new();
    let at = |seconds, nanos| {
        let wall = WallClock::from_unix_time(core::time::Duration::new(seconds, nanos), -540);
        FakeHost::new(Behavior { wall, ..Behavior::default() })
    };
    let times = |guest: &mut Guest| {
        assert_eq!(guest.call(339, &[1, OUT]), Ok(Ok((0, 0))));
        let stat = guest.get(OUT, 144);
        [32, 40, 48, 56, 64, 72].map(|at| long(&stat, at))
    };
    guest.host = at(1, 3_999_900);
    assert_eq!(times(&mut guest), [1, 3_999_900, 1, 3_999_900, 1, 3_999_900]);
    guest.host = at(6, 8_000_100);
    assert_eq!(guest.call(4, &[2, DATA, 1]), Ok(Ok((1, 0))));
    guest.host = at(9, 0);
    assert_eq!(times(&mut guest), [1, 3_999_900, 6, 8_000_100, 6, 8_000_100]);
}
