use super::*;
use crate::store::InMemory;
use crate::{Identity, Process, Rules, Start, Status, Time};

fn files() -> Files<InMemory> {
    let identity = Identity { user: 1000, group: 1000 };
    Files::new(Rules::LINUX, Start { process: Process(2), identity, root: identity, mode: 0o755, mask: 0, descriptors: 16, now: Time::default() }, InMemory::new(1 << 16))
}

#[test]
fn a_host_answers_a_guest() {
    let mut files = files();
    let listener = files.host_listen(SocketName::File(b"/host")).unwrap();
    assert!(files.hosting());
    let fd = files.socket(SocketKind::Stream, Status::NONE, false).unwrap();
    assert_eq!(files.connect(fd, SocketName::File(b"/host")), Ok(()));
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
