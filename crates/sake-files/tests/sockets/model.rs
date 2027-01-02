//! ソケットの名前と列だけを持つ模型。

use super::*;

#[derive(Clone, Debug, Default)]
pub(super) struct Model {
    pub(super) ends: Vec<End>,
    pub(super) nodes: BTreeMap<&'static str, usize>,
    pub(super) made: usize,
    pub(super) named: u32,
}

impl Model {
    pub(super) fn add(&mut self, end: End) -> usize {
        self.ends.push(end);
        self.ends.len().saturating_sub(1)
    }

    /// 名前の指すソケット。
    pub(super) fn holder(&self, claim: Claim, shown: Option<&[u8]>, stream: bool) -> Option<usize> {
        self.ends.iter().position(|end| {
            !end.closed && end.name.as_ref().is_some_and(|(name, held)| *held == Some(claim) && shown.is_none_or(|shown| shown == name && end.stream == stream))
        })
    }

    pub(super) fn found(&self, name: Name, stream: bool) -> Result<usize, Refusal> {
        let found = match name {
            Name::File(name) => self.holder(Claim::Node(*self.nodes.get(name).ok_or(Refusal::NoEntry)?), None, stream),
            Name::Hidden(name) => self.holder(Claim::Hidden, Some(&hidden(name)), stream),
            Name::Any => None,
        };
        let found = found.ok_or(Refusal::ConnectionRefused)?;
        if self.ends[found].stream == stream { Ok(found) } else { Err(Refusal::WrongType) }
    }

    pub(super) fn bind(&mut self, id: usize, name: Name) -> Result<(), Refusal> {
        let (taken, stream) = (self.ends[id].name.is_some(), self.ends[id].stream);
        let named = match name {
            Name::File(name) => {
                if self.nodes.contains_key(name) {
                    return Err(Refusal::AddressInUse);
                }
                if taken {
                    return Err(Refusal::Invalid);
                }
                self.made = self.made.saturating_add(1);
                self.nodes.insert(name, self.made);
                (format!("{name}\0").into_bytes(), Some(Claim::Node(self.made)))
            }
            Name::Hidden(_) if taken => return Err(Refusal::Invalid),
            Name::Hidden(name) => {
                if self.holder(Claim::Hidden, Some(&hidden(name)), stream).is_some() {
                    return Err(Refusal::AddressInUse);
                }
                (hidden(name), Some(Claim::Hidden))
            }
            Name::Any if taken => return Ok(()),
            Name::Any => loop {
                let shown = hidden(&format!("{:05x}", self.named));
                self.named = self.named.saturating_add(1);
                if self.holder(Claim::Hidden, Some(&shown), stream).is_none() {
                    break (shown, Some(Claim::Hidden));
                }
            },
        };
        self.ends[id].name = Some(named);
        Ok(())
    }

    /// 伝文の相手を替える。替える前の相手から届いていたものは捨て、互いに相手だったなら知らせる。
    pub(super) fn turn(&mut self, id: usize, to: Option<usize>) {
        let old = std::mem::replace(&mut self.ends[id].peer, to);
        let Some(old) = old.filter(|_| old != to && !self.ends[id].letters.is_empty()) else { return };
        self.ends[id].letters.clear();
        let other = &mut self.ends[old];
        other.reset |= !other.closed && other.peer == Some(id);
    }

    pub(super) fn connect(&mut self, id: usize, name: Name) -> Result<(), Refusal> {
        let stream = self.ends[id].stream;
        let to = self.found(name, stream)?;
        if !stream {
            if self.ends[to].peer.is_some_and(|peer| peer != id) {
                return Err(Refusal::NotPermitted);
            }
            self.turn(id, Some(to));
            return Ok(());
        }
        let (backlog, waiting) = self.ends[to].listener.as_ref().map(|(backlog, pending)| (*backlog, pending.len())).ok_or(Refusal::ConnectionRefused)?;
        if self.ends[id].peer.is_some() {
            return Err(Refusal::AlreadyConnected);
        }
        if self.ends[id].listener.is_some() {
            return Err(Refusal::Invalid);
        }
        if u32::try_from(waiting).is_ok_and(|waiting| waiting > backlog) {
            return Err(Refusal::WouldBlock);
        }
        let end = self.add(End { stream, name: Some((self.ends[to].shown(), Some(Claim::Copied))), peer: Some(id), ..End::default() });
        self.ends[id].peer = Some(end);
        if let Some((_, pending)) = &mut self.ends[to].listener {
            pending.push_back(end);
        }
        Ok(())
    }

    pub(super) fn listen(&mut self, id: usize, backlog: u32) -> Result<(), Refusal> {
        let end = &mut self.ends[id];
        if !end.stream {
            return Err(Refusal::NotSupported);
        }
        if end.name.is_none() || end.peer.is_some() {
            return Err(Refusal::Invalid);
        }
        end.listener.get_or_insert_default().0 = backlog;
        Ok(())
    }

    pub(super) fn accept(&mut self, id: usize) -> Result<usize, Refusal> {
        let end = &mut self.ends[id];
        if !end.stream {
            return Err(Refusal::NotSupported);
        }
        end.listener.as_mut().ok_or(Refusal::Invalid)?.1.pop_front().ok_or(Refusal::WouldBlock)
    }

    pub(super) fn unread(&self, from: usize) -> usize {
        self.ends.iter().flat_map(|end| &end.letters).filter(|letter| letter.from == from).count()
    }

    pub(super) fn write(&mut self, id: usize, data: &[u8]) -> Result<(), Refusal> {
        if !self.ends[id].stream {
            return self.send(id, None, data);
        }
        let peer = self.ends[id].peer.ok_or(Refusal::NotConnected)?;
        if self.ends[id].hung || self.ends[id].shut.write || self.ends[peer].shut.read {
            return Err(Refusal::NoReader);
        }
        if !data.is_empty() {
            self.ends[peer].chunks.push_back(data.to_vec());
        }
        Ok(())
    }

    pub(super) fn send(&mut self, id: usize, to: Option<Name>, data: &[u8]) -> Result<(), Refusal> {
        let to = to.map(|name| self.found(name, false)).transpose()?;
        let to = to.or(self.ends[id].peer).ok_or(Refusal::NotConnected)?;
        self.ends[id].reset()?;
        if self.ends[id].shut.write {
            return Err(Refusal::NoReader);
        }
        if self.ends[to].closed {
            self.turn(id, None);
            return Err(Refusal::ConnectionRefused);
        }
        let other = &mut self.ends[to];
        if other.peer.is_some_and(|peer| peer != id) {
            return Err(Refusal::NotPermitted);
        }
        if other.shut.read {
            return Err(Refusal::NoReader);
        }
        if to != id && other.peer.is_none() && other.letters.len() > 10 {
            return Err(Refusal::WouldBlock);
        }
        other.letters.push_back(Letter { from: id, gone: None, data: data.to_vec() });
        Ok(())
    }

    /// 流れから、列の塊を `most` 個まで続けて読む。
    pub(super) fn take(&mut self, id: usize, room: usize) -> Result<Vec<u8>, Refusal> {
        let end = &mut self.ends[id];
        if room == 0 {
            return Ok(Vec::new());
        }
        if end.peer.is_none() {
            return Err(Refusal::Invalid);
        }
        if end.chunks.is_empty() {
            end.reset()?;
            return if end.hung || end.shut.read { Ok(Vec::new()) } else { Err(Refusal::WouldBlock) };
        }
        let mut out = Vec::new();
        while let Some(mut chunk) = end.chunks.pop_front() {
            let rest = chunk.split_off(chunk.len().min(room.saturating_sub(out.len())));
            out.extend(chunk);
            if !rest.is_empty() {
                end.chunks.push_front(rest);
                break;
            }
        }
        Ok(out)
    }

    pub(super) fn receive(&mut self, id: usize, room: usize, keep: bool, waits: bool) -> Result<(Vec<u8>, usize, Vec<u8>), Refusal> {
        self.ends[id].reset()?;
        let end = &mut self.ends[id];
        let Some(letter) = end.letters.front().cloned() else {
            return if end.shut.read && waits { Ok((Vec::new(), 0, Vec::new())) } else { Err(Refusal::WouldBlock) };
        };
        if !keep {
            end.letters.pop_front();
        }
        let from = letter.gone.unwrap_or_else(|| self.ends[letter.from].shown());
        Ok((letter.data.iter().take(room).copied().collect(), letter.data.len(), from))
    }

    pub(super) fn shutdown(&mut self, id: usize, shut: Shut) {
        self.ends[id].shut = self.ends[id].shut.and(shut);
        if let Some(peer) = self.ends[id].peer.filter(|_| self.ends[id].stream) {
            self.ends[peer].shut = self.ends[peer].shut.and(Shut { read: shut.write, write: shut.read });
        }
    }

    pub(super) fn close(&mut self, id: usize) {
        self.ends[id].closed = true;
        let shown = self.ends[id].shown();
        if self.ends[id].stream {
            if let Some(peer) = self.ends[id].peer {
                let unread = !self.ends[id].chunks.is_empty();
                let other = &mut self.ends[peer];
                (other.hung, other.reset, other.gone) = (true, other.reset || unread, shown);
            }
            let (_, pending) = self.ends[id].listener.take().unwrap_or_default();
            for waiting in pending {
                self.close(waiting);
                if let Some(peer) = self.ends[waiting].peer {
                    self.ends[peer].reset = true;
                }
            }
            return;
        }
        for end in self.ends.iter_mut().filter(|end| !end.closed && !end.stream) {
            if end.peer == Some(id) {
                end.gone.clone_from(&shown);
            }
            for letter in end.letters.iter_mut().filter(|letter| letter.from == id) {
                letter.gone = Some(shown.clone());
            }
        }
        self.ends[id].letters.clear();
    }

    pub(super) fn peer_name(&self, id: usize) -> Result<Vec<u8>, Refusal> {
        let peer = self.ends[id].peer.ok_or(Refusal::NotConnected)?;
        Ok(if self.ends[peer].closed { self.ends[id].gone.clone() } else { self.ends[peer].shown() })
    }

    /// `TIOCOUTQ` の答え。流れは、相手の読み終えていない塊一つに 768 (本物の Linux の、192 バイトまでの塊の大きさ)。
    /// 伝文は、読まれていないものがあれば測っていない (`None`)。
    pub(super) fn unsent(&self, id: usize) -> Option<usize> {
        let end = &self.ends[id];
        if !end.stream {
            return (self.unread(id) == 0).then_some(0);
        }
        let chunks = end.peer.filter(|_| !end.hung).map_or(0, |peer| self.ends[peer].chunks.len());
        Some(chunks.saturating_mul(768))
    }
}
