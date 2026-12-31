use std::io::{Read as _, Write as _};
use std::net::TcpListener;

use sake::host::WallClock;
use sake::run::Reference;
use sake_host_fake::{Behavior, FakeHost};
use sake_linux::disk::{Executable, home};
use sake_linux::end::End;
use sake_linux::input::Whole;
use sake_linux::machine::I386;
use sake_linux::run::{Options, run_between};
use sake_linux::stack::{Contents, Identity};
use sake_testkit::linux;

use super::*;

#[test]
fn a_guest_talks_to_a_server_outside() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let server = listener.local_addr().unwrap();
    let serving = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut request = Vec::new();
        stream.read_to_end(&mut request).unwrap();
        stream.write_all(b"pong").unwrap();
        request
    });
    // (ゲストの番地を手元の相手に置き換える。9 番には相手が居ない)
    let connect = move |to: SocketAddr| if to.port() == 7 { TcpStream::connect(server) } else { Err(io::ErrorKind::ConnectionRefused.into()) };
    let identity = Identity { user: 1000, group: 1000, process: 2, parent: 1, process_group: 1, session: 1 };
    let contents = Contents { path: c"guest", arguments: &[c"guest", c"outbound"], environment: &[], identity };
    let mut host = FakeHost::new(Behavior::default());
    let mut disk = home(identity, WallClock::FIXED, Executable { name: c"guest", contents: linux::PROCESS }).unwrap();
    disk.wire().open([10, 0, 0, 2]);
    let mut network = Network::new(connect, Alias::default());
    let options = Options { yields: true, ..Options::default() };
    let outcome = run_between(&mut host, &mut Whole(b""), &mut disk, I386::new(&mut Reference), contents, options, |_, input, disk, progress| network.turn(input, &mut disk.wire(), match progress {
        sake_linux::run::Progress::Ran | sake_linux::run::Progress::Dozing(_) => Guest::Ran,
        sake_linux::run::Progress::Waiting => Guest::Waiting,
        sake_linux::run::Progress::Over(_) => Guest::Over,
    }));
    assert_eq!(outcome.end, End::Exited(0));
    assert_eq!(serving.join().unwrap(), b"ping");
    let out = String::from_utf8_lossy(host.stdout()).into_owned();
    assert!(out.starts_with("connect 0\n") && out.ends_with("send 4\nshut 0\npong\nend 0\nrefused -111\n"), "{out}");
}
