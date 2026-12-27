//! 外の相手との一本の接続。平文の TCP か、その上の TLS。

use std::io::{self, Read, Write};
use std::net::{Shutdown, TcpStream};

use rustls::{ClientConnection, StreamOwned};

/// 外の相手との接続。
pub(super) enum Link {
    Plain(TcpStream),
    Secure(Secured),
}

/// TLS の接続。
pub(super) struct Secured {
    stream: Box<StreamOwned<ClientConnection, TcpStream>>,
    /// 終わりの知らせ (close_notify) を積んだ。
    closing: bool,
}

impl Secured {
    pub(super) fn new(stream: StreamOwned<ClientConnection, TcpStream>) -> Secured {
        Secured { stream: Box::new(stream), closing: false }
    }
}

impl Link {
    pub(super) fn socket(&self) -> &TcpStream {
        match self {
            Self::Plain(stream) => stream,
            Self::Secure(secured) => secured.stream.get_ref(),
        }
    }

    /// 送りを終えることを相手に伝える。TLS は close_notify を書き切ってから FIN を送る。
    ///
    /// # Errors
    ///
    /// 今は書けなければ [`io::ErrorKind::WouldBlock`]。もう一度呼ぶ。
    pub(super) fn close_writing(&mut self) -> io::Result<()> {
        if let Self::Secure(secured) = self {
            if !secured.closing {
                secured.stream.conn.send_close_notify();
                secured.closing = true;
            }
            self.flush()?;
        }
        self.socket().shutdown(Shutdown::Write)
    }
}

impl Read for Link {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        match self {
            Self::Plain(stream) => stream.read(out),
            // (close_notify を送らずに閉じる相手は、平文と同じ終わりにする)
            Self::Secure(secured) => match secured.stream.read(out) {
                Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => Ok(0),
                result @ (Ok(_) | Err(_)) => result,
            },
        }
    }
}

impl Write for Link {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        match self {
            Self::Plain(stream) => stream.write(data),
            Self::Secure(secured) => secured.stream.write(data),
        }
    }

    /// TLS が抱えている暗号文を書き切る。
    fn flush(&mut self) -> io::Result<()> {
        match self {
            Self::Plain(stream) => stream.flush(),
            Self::Secure(secured) => secured.stream.flush(),
        }
    }
}
