//! ソケットの引数と、シグナルの設定の判断の証明。番号や番地はゲストが決めるので、どの値でも成り立つことを確かめる。

use crate::errno::Errno;
use crate::ioctl::for_a_device;
use crate::privileged::{Unshared, swap_flags, unmount_follows, unshared};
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
        Ok(None) => assert!(!strange && low < 11 && asked.domain < 46 && asked.domain != 1),
        Err(Errno::Invalid) => assert!(strange || (asked.domain < 46 && low >= 11)),
        Err(Errno::FamilyNotSupported) => assert!(!strange && asked.domain >= 46),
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

/// `send`・`recv` はどの旗の値でも、知っている 5 つの他があれば断り、無ければ旗のとおりに読むこと。
#[kani::proof]
fn message_flags() {
    let flags: u32 = kani::any();
    match message(flags) {
        None => assert!(flags & !0xC062 != 0),
        Some(read) => {
            assert_eq!(flags & !0xC062, 0);
            assert_eq!([read.peek, read.whole, read.nonblocking, read.quiet], [flags & 2 != 0, flags & 0x20 != 0, flags & 0x40 != 0, flags & 0x4000 != 0]);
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

/// 終わらせることも止めることもできる番号の、任意のシグナル。
fn signal() -> (u32, Signal) {
    let number: u32 = kani::any();
    let Some(signal) = Signal::numbered(number) else {
        kani::assume(false);
        unreachable!()
    };
    (number, signal)
}

/// 任意の動作。
fn action() -> Action {
    Action { handler: kani::any(), flags: kani::any(), restorer: kani::any(), mask: kani::any() }
}

/// 任意のシグナルに任意の動作を頼み、任意の並びを止めた設定。
struct Installed {
    number: u32,
    signal: Signal,
    new: Action,
    /// 動作を替えられたか。
    accepted: bool,
    handlers: ProcessSignals,
    signals: Signals,
}

fn installed() -> Installed {
    let (number, signal) = signal();
    let (mut handlers, mut signals) = (ProcessSignals::default(), Signals::default());
    let (new, blocked): (Action, u64) = (action(), kani::any());
    let accepted = handlers.action(number, Some(new)).is_ok();
    signals.block(Change::Replace, blocked);
    Installed { number, signal, new, accepted, handlers, signals }
}

/// 任意の別のスタック。
fn stack() -> AltStack {
    AltStack { start: kani::any(), flags: kani::any(), size: kani::any() }
}

/// どの別のスタックと番地でも、使うのは大きさがあるときで、その上にいるのは配るときに外す旗が無く、先頭より上で大きさ以内のときだけであること。
#[kani::proof]
fn alternate_stack_bounds() {
    let (stack, pointer) = (stack(), kani::any::<u64>());
    assert_eq!(stack.enabled(), stack.size != 0);
    let above = pointer > stack.start && pointer - stack.start <= stack.size;
    assert_eq!(stack.holds(pointer), stack.flags >> 31 == 0 && above);
}

/// どの替え方でも、別のスタックの上では EPERM、知らない旗は EINVAL、小さ過ぎれば ENOMEM で、断ったときは何も変わらないこと。
#[kani::proof]
fn alternate_stack_changes() {
    let mut signals = Signals::default();
    let (first, second) = (stack(), stack());
    let (pointer, smallest, seen): (u64, u64, u64) = (kani::any(), kani::any(), kani::any());
    let installed = signals.set_stack(first, Standing { pointer: 0, smallest: 0 }).is_ok();
    let running = installed && signals.stack(pointer).flags & 1 != 0;
    let before = signals.stack(seen);
    let mode = second.flags & 0x7FFF_FFFF;
    match signals.set_stack(second, Standing { pointer, smallest }) {
        Ok(()) => assert!(!running && matches!(mode, 0..=2)),
        Err(error) => {
            assert_eq!(signals.stack(seen), before);
            match error {
                Errno::NotPermitted => assert!(running),
                Errno::Invalid => assert!(!running && !matches!(mode, 0..=2)),
                Errno::NoMemory => assert!(!running && mode != 2 && second.size < smallest),
                _ => unreachable!(),
            }
        }
    }
}

/// どのシグナルと動作でも、命令の失敗をゲストの関数が処理するのは、関数があって止めていないときだけで、配ると渡す欄と旗が動作のとおりで、
/// 一度だけの動作は既定に戻り、枠を置くと動作の並びと (止めない旗が無ければ) 自身を止めること。
#[kani::proof]
#[kani::unwind(2)]
fn delivering_a_signal() {
    let Installed { number, signal, accepted, mut handlers, mut signals, .. } = installed();
    assert_eq!(accepted, number != 9 && number != 19);
    let kept = handlers.action(number, None).unwrap().old;
    let handled = kept.handler > 1 && signals.blocked() & signal.bit() == 0;
    assert_eq!(signals.fate(&handlers, signal) == Fate::Handled, handled);
    let Some(caught) = signals.catch(&mut handlers, signal) else {
        assert!(!handled);
        return;
    };
    assert!(handled && u32::from(caught.number) == number && caught.handler == kept.handler);
    assert_eq!(caught.blocked, signals.blocked());
    assert_eq!(caught.restorer, (kept.flags & 0x0400_0000 != 0).then_some(kept.restorer));
    assert_eq!(caught.detailed, kept.flags & 4 != 0);
    assert_eq!(caught.alternate, kept.flags & 0x0800_0000 != 0);
    let after = handlers.action(number, None).unwrap().old.handler;
    assert_eq!(after, if kept.flags & 0x8000_0000 != 0 { 0 } else { kept.handler });
    let before = signals.blocked();
    signals.entered(&caught);
    let own = if kept.flags & 0x4000_0000 == 0 { signal.bit() } else { 0 };
    assert_eq!(signals.blocked(), before | (kept.mask | own) & !(1 << 8 | 1 << 18));
}

/// 枠を置けなかったシグナルは、どの番号でも既定の動作に戻ること。
#[kani::proof]
#[kani::unwind(2)]
fn surrendering_a_signal() {
    let (number, signal) = signal();
    let (mut handlers, signals) = (ProcessSignals::default(), Signals::default());
    let installed = handlers.action(number, Some(action())).is_ok();
    handlers.surrender(signal);
    assert_eq!(handlers.action(number, None).map(|replaced| replaced.old.handler), Ok(0));
    assert!(installed || number == 9 || number == 19);
    assert_eq!(signals.fate(&handlers, signal), Fate::Ends);
}

/// SIGCHLD のどの動作でも、止まった知らせと終わった子を残すかが、動作の旗のとおりであること。
#[kani::proof]
#[kani::unwind(2)]
fn child_notices() {
    let mut handlers = ProcessSignals::default();
    let new = action();
    assert!(handlers.action(17, Some(new)).is_ok());
    assert_eq!(handlers.hears_stops(), new.handler != 1 && new.flags & 1 == 0);
    assert_eq!(handlers.keeps_children(), new.handler != 1 && new.flags & 2 == 0);
}

/// 実行するファイルが入れ替わると、どの番号の動作も無視は無視のまま他は既定になり、止めているシグナルは変わらないこと。
#[kani::proof]
#[kani::unwind(65)]
fn executing_clears_handlers() {
    let Installed { number, new, accepted, mut handlers, mut signals, .. } = installed();
    let kept = signals.blocked();
    handlers.execute();
    signals.execute();
    let handler = if accepted && new.handler == 1 { 1 } else { 0 };
    assert_eq!(handlers.action(number, None).map(|replaced| replaced.old), Ok(Action { handler, ..Action::default() }));
    assert_eq!(signals.blocked(), kept);
}

/// 残ったシグナル一つを先に取り出すのは、止めておらず、既定の動作が止めるもののときだけであること。
#[kani::proof]
#[kani::unwind(3)]
fn taking_a_stop() {
    let (number, signal) = signal();
    let (mut handlers, mut signals) = (ProcessSignals::default(), Signals::default());
    let blocked: u64 = kani::any();
    signals.block(Change::Replace, blocked);
    let handled: bool = kani::any();
    let handler = if handled { 2 } else { 0 };
    let installed = handlers.action(number, Some(Action { handler, ..Action::default() })).is_ok();
    signals.post(&mut handlers, signal, Cause::Kernel, Queue::Process);
    let waits = signals.blocked() & signal.bit() != 0;
    let stops = matches!(number, 19..=22) && (!handled || !installed) && !waits;
    assert_eq!(signals.take_stop(&mut handlers), stops.then_some(signal));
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
        Unshared::UserNamespace => assert!(flags & !known == 0 && flags & 0x1000_0000 != 0),
        Unshared::Refused(Errno::NotPermitted) => assert!(flags & !known == 0 && flags & 0x1000_0000 == 0 && flags & 0x6E02_0080 != 0),
        Unshared::Refused(error) => assert!(error == Errno::Invalid && flags & !known != 0),
    }
}

/// どの命令の番号でも、装置の命令かは 2 バイト目の組だけで決まり、端末の命令 (0x54) とソケットの命令 (0x89) は含まないこと。
#[kani::proof]
fn device_commands() {
    let command: u32 = kani::any();
    let told = for_a_device(command);
    assert_eq!(told, for_a_device(command & 0xFF00));
    assert!(!told || !matches!(command >> 8 & 0xFF, 0x54 | 0x89));
}
