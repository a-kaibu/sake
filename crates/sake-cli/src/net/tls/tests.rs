use std::io::{Read as _, Write as _};
use std::net::{TcpListener, TcpStream};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use rustls::pki_types::{PrivateKeyDer, PrivatePkcs8KeyDer};
use rustls::{ServerConfig, ServerConnection};
use sake_files::Outbound as _;
use sake_net_core::inet::Endpoint;
use sake_net_core::winsock::Machine;
use sake_net_core::winsock::stream::{Connected, Dial};

use super::super::{Alias, CONNECTING};
use super::*;

const NAME: &str = "peer.example.test";
const SERVER: Endpoint = Endpoint { address: [203, 0, 113, 7], port: 443 };

/// `name` の自分で署名した証明書の相手。受けた内容を大文字にして返し、相手が閉じるまで読む。
fn server(name: &str) -> (SocketAddr, rustls::pki_types::CertificateDer<'static>, JoinHandle<Vec<u8>>) {
    let certified = rcgen::generate_simple_self_signed(vec![name.to_owned()]).unwrap();
    let certificate = certified.cert.der().clone();
    let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(certified.signing_key.serialize_der()));
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let config = ServerConfig::builder_with_provider(provider).with_safe_default_protocol_versions().unwrap().with_no_client_auth().with_single_cert(vec![certificate.clone()], key).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let serving = std::thread::spawn(move || {
        let (mut socket, _) = listener.accept().unwrap();
        let mut connection = ServerConnection::new(Arc::new(config)).unwrap();
        let mut stream = rustls::Stream::new(&mut connection, &mut socket);
        let mut heard = Vec::new();
        let mut piece = [0; 64];
        // (相手が信じずに閉じれば、握手の途中で失敗する)
        while let Ok(count) = stream.read(&mut piece) {
            if count == 0 {
                break;
            }
            let said = &piece[..count];
            heard.extend_from_slice(said);
            stream.write_all(&said.to_ascii_uppercase()).unwrap();
        }
        heard
    });
    (address, certificate, serving)
}

/// 機械の接続 1 を `roots` を信じて運び、`done` が真になるまで回す。
fn carry(machine: &mut Machine<u8>, to: SocketAddr, roots: RootCertStore, mut done: impl FnMut(&mut Machine<u8>) -> bool) {
    let config = trusting(roots).unwrap();
    let mut network: Network<_, u64, u64, u64> = Network::new(move |_: SocketAddr| TcpStream::connect(to), Alias::default());
    let since = Instant::now();
    while !done(machine) {
        network.secure(machine, &config).unwrap();
        network.pump(machine).unwrap();
        assert!(since.elapsed() < CONNECTING, "運び終わらない");
        std::thread::sleep(Duration::from_millis(1));
    }
}

fn dialling() -> Machine<u8> {
    let mut machine = Machine::default();
    machine.open_network([192, 168, 0, 2]);
    assert_eq!(machine.connect_secure(1, Dial { to: SERVER, now: 0 }, NAME.to_owned()), Ok(Connected::Dialing));
    assert!(machine.dials().is_empty());
    machine
}

#[test]
fn a_trusted_server_is_talked_to_in_plain_bytes() {
    let (address, certificate, serving) = server(NAME);
    let mut roots = RootCertStore::empty();
    roots.add(certificate).unwrap();
    let mut machine = dialling();
    let mut said = false;
    let mut heard = Vec::new();
    carry(&mut machine, address, roots, |machine| {
        if !said && !machine.dialing(1) {
            assert_eq!(machine.send(1, b"hello"), Ok(5));
            said = true;
        }
        let mut piece = [0; 64];
        if let Ok(count) = machine.receive(1, &mut piece, false) {
            heard.extend_from_slice(&piece[..count]);
        }
        heard.len() == 5
    });
    assert_eq!(heard, b"HELLO");
    assert_eq!(machine.distrust_of(1), None);
    machine.close(1);
    carry(&mut machine, address, RootCertStore::empty(), |machine| !machine.networking() || serving.is_finished());
    assert_eq!(serving.join().unwrap(), b"hello");
}

#[test]
fn an_unknown_issuer_or_another_name_is_distrusted() {
    for (name, trust, why) in [(NAME, false, Distrust::Issuer), ("other.example.test", true, Distrust::Name)] {
        let (address, certificate, serving) = server(name);
        let mut roots = RootCertStore::empty();
        if trust {
            roots.add(certificate).unwrap();
        }
        let mut machine = dialling();
        carry(&mut machine, address, roots, |machine| !machine.dialing(1));
        assert_eq!(machine.distrust_of(1), Some(why));
        assert!(serving.join().unwrap().is_empty());
    }
}

#[test]
fn a_server_that_answers_without_tls_is_garbled() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let serving = std::thread::spawn(move || {
        let (mut socket, _) = listener.accept().unwrap();
        socket.write_all(b"HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\n\r\n").unwrap();
        let mut piece = [0; 512];
        while socket.read(&mut piece).is_ok_and(|count| count > 0) {}
    });
    let mut machine = dialling();
    carry(&mut machine, address, RootCertStore::empty(), |machine| !machine.dialing(1));
    assert_eq!(machine.distrust_of(1), Some(Distrust::Garbled));
    serving.join().unwrap();
}
