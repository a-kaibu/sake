//! 知らない呼び出しの止まり方と、答えの届き先と、長い受け渡し。

use sake_cpu::Flags;
use sake_mac::calls::{Pending, Service};
use sake_mac::end::{Case, End, Unsupported};
use sake_x64::{Cpu, Reg};

use crate::guest::{DATA, Guest, OUT, SIZE, TIOCGETA};

#[test]
fn unknown_calls_stop_with_their_number() {
    let mut guest = Guest::new();
    assert_eq!(guest.call(999, &[]), Err(End::Unsupported(Unsupported::Call(0x200_03E7))));
    assert_eq!(guest.call(1 << 24, &[]), Err(End::Unsupported(Unsupported::Call(3 << 24))));
    // 引数で番号を渡す形でも同じ番号
    assert_eq!(guest.call(0, &[999]), Err(End::Unsupported(Unsupported::Call(0x200_03E7))));
    assert_eq!(guest.call(0, &[60, 0o77]), Ok(Ok((0o22, 0))));
    assert_eq!(guest.call(5, &[DATA, 0x10]), Err(End::Unsupported(Unsupported::Use(5, Case::Flags))));
    // 端末の設定を聞く命令の他は確かめていない。無い記述子は先に断る
    assert_eq!(guest.call(54, &[0, 0x4008_7468, OUT]), Err(End::Unsupported(Unsupported::Use(54, Case::Command))));
    assert_eq!(guest.call(54, &[9, 0x4008_7468, OUT]), Ok(Err(9)));
    // 出力の先も端末ではない
    assert_eq!(guest.call(54, &[1, TIOCGETA, OUT]), Ok(Err(25)));
    assert_eq!(guest.call(12, &[0]), Err(End::Unsupported(Unsupported::Use(12, Case::Address))));
    // 種類の違う呼び出し (Mach)
    let mut cpu = Cpu::new(0);
    cpu.set_reg(Reg::Rax, 0x100_001A);
    let end = Service { memory: guest.memory.view(), files: &mut guest.files, host: &mut guest.host, input: &mut guest.input, pipe: &mut guest.pipe, libc: &mut guest.libc, pending: &mut Pending::default(), signals: &mut sake_mac::calls::Signals::default() }.call(&mut cpu);
    assert_eq!(end, Err(End::Unsupported(Unsupported::Call(0x100_001A))));
}

#[test]
fn answers_reach_the_right_registers_and_outlets() {
    let mut guest = Guest::new();
    guest.put(DATA, b".\0abc");
    // ディレクトリを開き、その記述子で入る (O_DIRECTORY)
    assert_eq!(guest.call(5, &[DATA, 0x10_0000]), Ok(Ok((3, 0))));
    assert_eq!(guest.call(13, &[3]), Ok(Ok((0, 0))));
    assert_eq!(guest.call(13, &[4]), Ok(Err(9)));
    // 向きの合わない標準の記述子
    assert_eq!(guest.call(4, &[0, DATA, 5]), Ok(Err(9)));
    assert_eq!(guest.call(3, &[1, OUT, 5]), Ok(Err(9)));
    assert_eq!(guest.call(4, &[1, DATA, 1]), Ok(Ok((1, 0))));
    assert_eq!(guest.call(4, &[2, DATA + 2, 3]), Ok(Ok((3, 0))));
    assert_eq!((guest.host.stdout(), guest.host.stderr()), (b".".as_slice(), b"abc".as_slice()));
    // どの版にも無い命令 (201 から) は断り、他の知らない命令は止まる
    for (fd, error) in [(3, 25), (5, 9)] {
        assert_eq!(guest.call(92, &[fd, 201, 0]), Ok(Err(error)));
        assert_eq!(guest.call(92, &[fd, 200, 0]), Err(End::Unsupported(Unsupported::Use(92, Case::Command))));
        let pipe = guest.call(42, &[]);
        assert!(pipe == Ok(Ok((4, 5))) || fd == 5, "{pipe:?}");
    }
    // 答えは CF だけを変える
    for (number, carry) in [(0x200_0006, Flags::CF), (0x200_003C, 0)] {
        let mut cpu = Cpu::new(0);
        cpu.set_reg(Reg::Rax, number);
        cpu.set_reg(Reg::Rdi, 60);
        cpu.flags = Flags::from_bits(Flags::DF | Flags::ZF | Flags::CF);
        Service { memory: guest.memory.view(), files: &mut guest.files, host: &mut guest.host, input: &mut guest.input, pipe: &mut guest.pipe, libc: &mut guest.libc, pending: &mut Pending::default(), signals: &mut sake_mac::calls::Signals::default() }.call(&mut cpu).unwrap();
        assert_eq!(cpu.flags, Flags::from_bits(Flags::DF | Flags::ZF | carry));
    }
}

#[test]
fn a_transfer_takes_only_what_is_there() {
    let mut guest = Guest::new();
    let data: Vec<u8> = (0..=250).cycle().take(0x7000 * 2 + 5).collect();
    let length = u64::try_from(data.len()).unwrap();
    guest.put(DATA + 0x10, &data);
    guest.put(DATA, b"f\0");
    assert_eq!(guest.call(5, &[DATA, 0x202, 0o600]), Ok(Ok((3, 0))));
    // 長さの上限。無い番地へ届く長さは、ある所までしか用意せずに断る
    assert_eq!(guest.call(4, &[1, DATA, 0x8000_0000]), Ok(Err(22)));
    assert_eq!(guest.call(4, &[1, DATA, 0x7FFF_FFFF]), Ok(Err(14)));
    assert_eq!(guest.call(4, &[3, DATA + 0x10, length]), Ok(Ok((length, 0))));
    assert_eq!(guest.call(3, &[3, DATA, 0x8000_0000]), Ok(Err(22)));
    guest.put(DATA + 0x10, &vec![0; data.len()]);
    assert_eq!(guest.call(153, &[3, DATA + 0x10, 0x7FFF_FFFF, 0]), Ok(Ok((length, 0))));
    assert_eq!(guest.get(DATA + 0x10, data.len()), data);
    // 書けない番地へ読むと何が残るかは、本物で確かめていない
    assert_eq!(guest.call(199, &[3, 0, 0]), Ok(Ok((0, 0))));
    assert_eq!(guest.call(3, &[3, DATA + SIZE, 1]), Err(End::Unsupported(Unsupported::Use(3, Case::Address))));
    // 終わりでは 0
    assert_eq!(guest.call(199, &[3, 0, 2]), Ok(Ok((length, 0))));
    assert_eq!(guest.call(3, &[3, DATA, 0x7FFF_FFFF]), Ok(Ok((0, 0))));
    // 一切れ (64 KiB) より長い書き込み
    assert_eq!(guest.call(197, &[DATA + SIZE, 2 * SIZE, 3, 0x1012, u64::MAX, 0]), Ok(Ok((DATA + SIZE, 0))));
    guest.put(DATA + SIZE, &[9; 100]);
    assert_eq!(guest.call(4, &[1, DATA, 2 * SIZE + 3]), Ok(Ok((2 * SIZE + 3, 0))));
    let written = guest.host.stdout();
    assert_eq!((written.len(), &written[0x10..][..data.len()], &written[0x1_0000..][..101]), (0x2_0003, data.as_slice(), [&[9; 100][..], &[0]].concat().as_slice()));
}
