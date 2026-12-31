//! 通信しない返事と、読み切ったら覚える返事。

use sake_save::Save;

use super::flight::Stage;
use super::{Destination, Flight};
use crate::http::Timeouts;
use crate::http::cache::Stored;
use crate::http::response::Response;

/// 本文を読み切ったら覚える返事。
#[derive(Debug, Save)]
pub struct Keeping {
    /// 覚える URL。
    pub url: Vec<u8>,
    /// 本文の無い覚え。
    pub entry: Stored,
    /// 読み出した本文。
    pub body: Vec<u8>,
}

impl Flight {
    /// 通信しない返事。
    pub(super) const fn replayed(session: u32, target: Destination, response: Response, timeouts: Timeouts) -> Self {
        Self {
            socket: 0, session, target, addresses: Vec::new(), request: Vec::new(), written: 0, stage: Stage::Released, response, headless: false,
            reused: false, held: false, retried: false, deadline: None, timeouts, asked: false, keeping: None, events: Vec::new(), announcing: false,
        }
    }

    /// 本文を `room` バイトまで読み出す。
    pub fn take(&mut self, room: usize) -> Vec<u8> {
        let bytes = self.response.take(room);
        if let Some(keeping) = &mut self.keeping {
            keeping.body.extend_from_slice(&bytes);
        }
        bytes
    }

    /// この返事の本文を読み切ったら `url` に覚える。
    pub fn keep(&mut self, url: Vec<u8>, entry: Stored) {
        self.keeping = Some(Box::new(Keeping { url, entry, body: Vec::new() }));
    }

    /// 本文の終わりまで読み出していれば、覚える返事を一度だけ渡す。
    pub fn kept(&mut self) -> Option<Keeping> {
        if !self.response.drained() {
            return None;
        }
        self.keeping.take().map(|keeping| *keeping)
    }
}
