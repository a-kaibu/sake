use super::*;
use crate::Status;
use crate::store::InMemory;
use crate::tests::files;

/// ホストが `/host` で待ち受けて、ゲストがつないだ所。
fn connected() -> (Files<InMemory>, HostListener, i32) {
    let mut files = files();
    let listener = files.host_listen(SocketName::File(b"/host")).unwrap();
    assert!(files.hosting());
    let fd = files.socket(SocketKind::Stream, Status::NONE, false).unwrap();
    assert_eq!(files.connect(fd, SocketName::File(b"/host")), Ok(()));
    (files, listener, fd)
}

#[test]
fn a_host_answers_a_guest() {
    let (mut files, listener, fd) = connected();
    let socket = files.host_accept(&listener).unwrap().unwrap();
    assert!(files.host_accept(&listener).unwrap().is_none());
    let mut out = [0; 8];
    assert_eq!(files.host_receive(&socket, &mut out), Err(Refusal::WouldBlock.into()));
    assert_eq!(files.write(fd, b"ping"), Ok(()));
    assert_eq!(files.host_receive(&socket, &mut out), Ok(4));
    assert_eq!(&out[..4], b"ping");
    assert_eq!(files.host_send(&socket, b"pong"), Ok(()));
    assert_eq!(files.host_close(socket), Ok(()));
    assert_eq!(files.read(fd, &mut out), Ok(4));
    assert_eq!(&out[..4], b"pong");
    assert_eq!(files.read(fd, &mut out), Ok(0));
    assert_eq!(files.host_unlisten(listener), Ok(()));
    assert!(!files.hosting());
    let other = files.socket(SocketKind::Stream, Status::NONE, false).unwrap();
    assert_eq!(files.connect(other, SocketName::File(b"/host")), Err(Refusal::ConnectionRefused.into()));
}

/// ホストが相手なら、送り側の持てる量より大きい一度の書き込みも、全部届く。
#[test]
fn a_guest_sends_a_host_more_than_the_budget() {
    let (mut files, listener, fd) = connected();
    let socket = files.host_accept(&listener).unwrap().unwrap();
    let sent: Vec<u8> = (0..1_000_000_u32).map(|at| at.to_le_bytes()[0]).collect();
    assert_eq!(files.write(fd, &sent), Ok(()));
    let mut got = Vec::new();
    let mut part = [0; 4096];
    while let Ok(count) = files.host_receive(&socket, &mut part) {
        got.extend_from_slice(&part[..count]);
    }
    assert!(got == sent);
}

proptest::proptest! {
    #![proptest_config(proptest::test_runner::Config::with_cases(32))]

    // `O_ASYNC` のソケットの持ち主には、ホストの送った内容があるときだけ、読める知らせが届く。読んで待つ間に止める
    // ソケットは流れのソケットで、知らせを送れるのはソケットだけ。
    #[test]
    fn a_host_sending_alerts_the_owner(data in proptest::collection::vec(proptest::prelude::any::<u8>(), 0..64)) {
        let (mut files, listener, fd) = connected();
        let socket = files.host_accept(&listener).unwrap().unwrap();
        files.set_status(fd, Status::ASYNC).unwrap();
        files.set_owner_of_signals(fd, crate::Aim::Process(2), 0).unwrap();
        let (read, _) = files.pipe().unwrap();
        proptest::prop_assert!(files.signals_socket(fd) && !files.signals_socket(read));
        proptest::prop_assert!(files.hushing_reader(fd).is_some() && files.hushing_reader(read).is_none());
        files.host_send(&socket, &data).unwrap();
        let alerted = files.take_raised().iter().any(|raised| matches!(raised.signal, crate::Raise::Ready { ready: crate::Waking::Input, .. }));
        proptest::prop_assert_eq!(alerted, !data.is_empty());
    }
}
