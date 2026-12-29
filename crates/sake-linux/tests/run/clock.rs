//! i386 の 64 ビットの時計。時刻と刻みをゲストのメモリを通して読む。

use core::time::Duration;
use kome::Instant;
use sake_core::host::Clock as _;
use super::{Behavior, Contents, End, Executable, FakeHost, I386, IDENTITY, Options, Reference, WallClock, Whole, home, image, run};

/// clock_gettime64 と clock_getres_time64 の結果を順に標準出力へ書く。
fn readings(wall: WallClock) -> Vec<u8> {
    // sub esp, 16; mov ecx, esp
    let mut code = vec![0x83, 0xEC, 16, 0x89, 0xE1];
    for (call, clock) in [(403_u32, 0), (403, 5), (403, 1), (403, 6), (406, 5), (406, 6)] {
        // mov eax, call; mov ebx, clock; int 0x80
        code.push(0xB8);
        code.extend(call.to_le_bytes());
        code.extend([0xBB, clock, 0, 0, 0, 0xCD, 0x80]);
        // write(1, esp, 16)
        code.extend([0xB8, 4, 0, 0, 0, 0xBB, 1, 0, 0, 0, 0xBA, 16, 0, 0, 0, 0xCD, 0x80]);
    }
    // exit(0)
    code.extend([0xB8, 1, 0, 0, 0, 0x31, 0xDB, 0xCD, 0x80]);
    let mut host = FakeHost::new(Behavior { wall, ..Behavior::default() });
    host.sleep_until(Instant::from_nanos(1_007_999_999));
    let contents = Contents { path: c"guest", arguments: &[c"guest"], environment: &[], identity: IDENTITY };
    let mut disk = home(IDENTITY, host.wall(), Executable { name: c"guest", contents: &image(&code) }).unwrap();
    let outcome = run(&mut host, &mut Whole(b""), &mut disk, I386::new(&mut Reference), contents, Options::default());
    assert_eq!(outcome.end, End::Exited(0));
    host.stdout().to_vec()
}

/// 壁時計は秒の上位 32 ビットも保ち、1970 年より前は 0。どちらでも単調な時計は同じ。
#[test]
fn wide_clocks_keep_their_epoch_and_precision() {
    let late = WallClock::from_unix_time(Duration::new(1 << 32, 1_000_200), -540);
    let early = WallClock { utc: 0, bias: 60 };
    for (wall, realtime) in [(late, [4_294_967_297_u64, 9_000_100, 4_294_967_297, 8_000_000]), (early, [0; 4])] {
        let steady = [1, 7_999_999, 1, 4_000_000];
        let resolution = [0, 4_000_000, 0, 4_000_000];
        let wanted: Vec<u8> = [realtime, steady, resolution].into_iter().flatten().flat_map(u64::to_le_bytes).collect();
        assert_eq!(readings(wall), wanted);
    }
}
