//! ソケットの引数と、シグナルの設定の判断の証明。番号や番地はゲストが決めるので、どの値でも成り立つことを確かめる。

mod signals;
use crate::errno::Errno;
use crate::ioctl::for_a_device;
use crate::privileged::{drops_undo, Unshared, swap_flags, unmount_follows, unshared};
use crate::signal::Signal;
use crate::signals::{Action, AltStack, Cause, Change, Fate, ProcessSignals, Queue, Signals, Standing};
use crate::socket::{Asked, Kind, Name, Peer, accepting, binding, known_flags, made, message, peer};

/// SOCK_NONBLOCK と SOCK_CLOEXEC。
const FLAGS: u32 = 0o4000 | 0o2_000_000;

/// 名前の番地として試す長さ。種類の 2 バイトと、名前の 6 バイト。
const ADDRESS: usize = 8;

/// 任意の長さと内容の番地。
fn address(bytes: &[u8; ADDRESS]) -> &[u8] {
    let length: usize = kani::any();
    kani::assume(length <= ADDRESS);
    bytes.split_at(length).0
}

/// 種類の引数の旗は、下の 4 ビットと二つの旗の他が無いときだけ知っていること。
#[kani::proof]
fn socket_type_flags() {
    let kind: u32 = kani::any();
    assert_eq!(known_flags(kind), kind | FLAGS | 0xF == FLAGS | 0xF);
}

/// どの `socket` の引数でも、作るのは AF_UNIX の流れ・伝文・区切りのある流れだけで、旗は引数のとおりで、断る理由は Linux の順であること。
#[kani::proof]
fn unix_socket_arguments() {
    let asked = Asked { domain: kani::any(), kind: kani::any(), protocol: kani::any() };
    let (low, strange) = (asked.kind & 0xF, asked.kind & !(FLAGS | 0xF) != 0);
    match made(asked) {
        Ok(Some(socket)) => {
            assert!(asked.domain == 1 && !strange && (asked.protocol == 0 || asked.protocol == 1));
            assert_eq!(socket.kind, match low {
                1 => Kind::Stream,
                2 | 3 => Kind::Datagram,
                _ => Kind::Packet,
            });
            assert!(matches!(low, 1 | 2 | 3 | 5));
            assert_eq!(socket.close_on_exec, asked.kind & 0o2_000_000 != 0);
            assert_eq!(socket.nonblocking, asked.kind & 0o4000 != 0);
        }
        Ok(None) => assert!(!strange && low < 11 && asked.domain < 46 && asked.domain != 1 && asked.domain != 10),
        Err(Errno::Invalid) => assert!(strange || (asked.domain < 46 && low >= 11)),
        Err(Errno::FamilyNotSupported) => assert!(!strange && (asked.domain >= 46 || (asked.domain == 10 && low < 11))),
        Err(Errno::ProtocolNotSupported) => assert!(!strange && asked.domain == 1 && low < 11 && asked.protocol > 1),
        Err(Errno::KindNotSupported) => assert!(!strange && asked.domain == 1 && low < 11 && !matches!(low, 1 | 2 | 3 | 5)),
        Err(_) => unreachable!(),
    }
}

/// `accept4` はどの旗の値でも、二つの旗の他があれば断り、無ければ旗のとおりに読むこと。
#[kani::proof]
fn accept_flags() {
    let flags: u32 = kani::any();
    match accepting(flags) {
        None => assert!(flags & !FLAGS != 0),
        Some(read) => {
            assert_eq!(flags & !FLAGS, 0);
            assert_eq!(read.close_on_exec, flags & 0o2_000_000 != 0);
            assert_eq!(read.nonblocking, flags & 0o4000 != 0);
        }
    }
}

/// `send`・`recv` はどの旗の値でも、知っている 6 つの他があれば断り、無ければ旗のとおりに読むこと。
#[kani::proof]
fn message_flags() {
    let flags: u32 = kani::any();
    match message(flags) {
        None => assert!(flags & !0xC162 != 0),
        Some(read) => {
            assert_eq!(flags & !0xC162, 0);
            assert_eq!([read.peek, read.whole, read.nonblocking, read.quiet], [flags & 2 != 0, flags & 0x20 != 0, flags & 0x40 != 0, flags & 0x4000 != 0]);
            assert_eq!(read.wait_all, flags & 0x100 != 0);
        }
    }
}

/// 名前が番地の中の、種類の後のバイトであること。
fn names(name: Name<'_>, address: &[u8]) {
    assert!(address.len() >= 3 && address[0] == 1 && address[1] == 0);
    match name {
        Name::Abstract(bytes) => assert!(address[2] == 0 && bytes.len() == address.len() - 3),
        Name::Path(bytes) => {
            assert!(address[2] != 0 && bytes.len() <= address.len() - 2);
            assert!(bytes.iter().all(|byte| *byte != 0));
            assert!(bytes.len() == address.len() - 2 || address[2 + bytes.len()] == 0);
        }
    }
}

/// どの番地でも、`bind` は種類だけなら名前を選ばせ、名前を読むなら番地の中だけを読むこと。
#[kani::proof]
#[kani::unwind(9)]
fn unix_binding() {
    let bytes: [u8; ADDRESS] = kani::any();
    let given = address(&bytes);
    match binding(given) {
        Ok(None) => assert_eq!(given, [1, 0]),
        Ok(Some(name)) => names(name, given),
        Err(error) => assert!(error == Errno::Invalid && (given.len() < 3 || given[0] != 1 || given[1] != 0)),
    }
}

/// どの番地と種類でも、`connect` が相手を外すのは伝文のソケットの `AF_UNSPEC` だけで、他は名前を番地の中から読むこと。
#[kani::proof]
#[kani::unwind(9)]
fn unix_peer() {
    let kind = match kani::any::<u8>() % 3 {
        0 => Kind::Stream,
        1 => Kind::Datagram,
        _ => Kind::Packet,
    };
    let bytes: [u8; ADDRESS] = kani::any();
    let given = address(&bytes);
    let forgetting = kind == Kind::Datagram && given.len() >= 2 && given[0] == 0 && given[1] == 0;
    match peer(kind, given) {
        Ok(Peer::Nobody) => assert!(forgetting),
        Ok(Peer::Named(name)) => {
            assert!(!forgetting);
            names(name, given);
        }
        Err(error) => assert!(error == Errno::Invalid && !forgetting),
    }
}

/// 特権の要る呼び出しの旗は、どの値でも知らないビットがあれば断り、`umount2` は `UMOUNT_NOFOLLOW` だけでリンクをたどらないこと。
#[kani::proof]
fn privileged_flags() {
    let flags: u32 = kani::any();
    assert_eq!(unmount_follows(flags), if flags >= 16 { Err(Errno::Invalid) } else { Ok(flags & 8 == 0) });
    assert_eq!(swap_flags(flags), if flags >= 0x8_0000 { Err(Errno::Invalid) } else { Ok(()) });
}

/// どの `unshare` の旗でも、成功するのは名前空間を作らない旗だけのときであること。
#[kani::proof]
fn unsharing() {
    let flags: u32 = kani::any();
    let known: u32 = 0x7E02_0000 | 0x80 | 0xF00 | 0x5_0000;
    match unshared(flags) {
        Unshared::Done => assert_eq!(flags & !(0xF00 | 0x5_0000), 0),
        Unshared::New(new) => {
            assert!(flags & !known == 0 && flags & 0x3E02_0080 != 0);
            assert!(new.user == (flags & 0x1000_0000 != 0) && new.uts == (flags & 0x0400_0000 != 0) && new.ipc == (flags & 0x0800_0000 != 0) && new.time == (flags & 0x80 != 0) && new.cgroup == (flags & 0x0200_0000 != 0) && new.pid == (flags & 0x2000_0000 != 0) && new.mount == (flags & 0x0002_0000 != 0) && new.alone == (flags & 0x4000_0000 == 0));
        }
        Unshared::Refused(Errno::NotPermitted) => assert!(flags & !known == 0 && flags & 0x3E00_0080 == 0 && flags & 0x4002_0000 != 0),
        Unshared::Refused(error) => assert!(error == Errno::Invalid && flags & !known != 0),
    }
}

/// どの旗でも、取り消しの並びを手放すのは CLONE_SYSVSEM か CLONE_NEWIPC があるときだけであること。
#[kani::proof]
fn undo_dropping() {
    let flags: u32 = kani::any();
    assert_eq!(drops_undo(flags), flags & 0x0804_0000 != 0);
}

/// どの命令の番号でも、装置の命令かは 2 バイト目の組だけで決まり、端末の命令 (0x54) とソケットの命令 (0x89) は含まないこと。
#[kani::proof]
fn device_commands() {
    let command: u32 = kani::any();
    let told = for_a_device(command);
    assert_eq!(told, for_a_device(command & 0xFF00));
    assert!(!told || !matches!(command >> 8 & 0xFF, 0x54 | 0x89));
}
