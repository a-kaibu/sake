//! epoll で標準入力を見張る。

use sake_linux::end::End;

use super::{IDENTITY, fed_by};

/// epoll は、後から届く標準入力と終わりを知らせる。出力は実際の Linux のもの。
#[test]
fn epoll_watches_the_input() {
    let (end, out) = fed_by(&[c"guest", c"watched_input"], IDENTITY, &[b"", b"", b"", b"abc", b"", b"de"]);
    assert_eq!((end, out.as_str()), (End::Exited(0), WATCHED));
}

const WATCHED: &str = "add 0\nearly 0\narrived 1\n data 60\n events 1\nstill 1\n data 60\n events 1\nread 3\ndrained 0\nedge 1\n data 61\n events 1\nedge told 0\nread 2\nclosed 1\n data 61\n events 16\noutput 0\nwritable 1\n data 62\n events 4\n";
