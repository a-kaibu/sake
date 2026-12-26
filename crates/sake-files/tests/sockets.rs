//! 同じ機械の中のソケットを、でたらめな順の頼みで、名前と列だけを持つ模型と比べる。

#[cfg(test)]
mod sockets {
    use std::collections::{BTreeMap, VecDeque};

    use proptest::prelude::*;
    use proptest::test_runner::TestCaseError;
    use sake_files::store::InMemory;
    use sake_files::{Answer, Case, Datagram, Failure, Files, Identity, Path, Process, Reception, Refusal, Rules, Shut, SocketKind, SocketName, Start, Status, Time};
    use sake_net_core::local::CHUNK;

    /// 開いておく記述子の数の上限。
    const MOST_OPEN: usize = 16;
    /// 一番後に開いたもの。
    const LAST: usize = usize::MAX;
    /// その一つ前に開いたもの。
    const BEFORE: usize = usize::MAX - 1;
    /// 一つのソケットから送って読まれていない伝文の数の上限 (これより先は、答えを確かめていない)。
    const MOST_LETTERS: usize = 150;

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Name {
        /// ファイルの名前。
        File(&'static str),
        /// ファイルに出ない名前。五桁の 16 進数は、任せた名前と重なる。
        Hidden(&'static str),
        Any,
    }

    impl Name {
        const fn asked(self) -> SocketName<'static> {
            match self {
                Self::File(name) => SocketName::File(name.as_bytes()),
                Self::Hidden(name) => SocketName::Abstract(name.as_bytes()),
                Self::Any => SocketName::Any,
            }
        }
    }

    #[derive(Clone, Debug)]
    enum Step {
        Socket { stream: bool, waits: bool },
        Pair { stream: bool },
        Close(usize),
        Bind(usize, Name),
        Unlink(&'static str),
        Connect(usize, Name),
        Disconnect(usize),
        Listen(usize, u32),
        Accept(usize),
        Write(usize, Vec<u8>, usize),
        SendTo(usize, Name, Vec<u8>, usize),
        Read(usize, usize),
        Receive(usize, usize, Reception),
        Look(usize, usize),
        Shutdown(usize, Shut),
    }

    const FILES: [&str; 3] = ["a", "b", "c"];

    fn name() -> impl Strategy<Value = Name> {
        prop_oneof![
            4 => prop::sample::select(FILES.to_vec()).prop_map(Name::File),
            4 => prop::sample::select(vec!["x", "00000", "00001"]).prop_map(Name::Hidden),
            1 => Just(Name::Any),
        ]
    }

    fn data() -> impl Strategy<Value = Vec<u8>> {
        prop::collection::vec(any::<u8>(), 0..6)
    }

    fn times() -> impl Strategy<Value = usize> {
        prop_oneof![5 => Just(1_usize), 1 => 2..14_usize]
    }

    fn step() -> impl Strategy<Value = Step> {
        let at = || 0..MOST_OPEN;
        let shut = (any::<bool>(), any::<bool>()).prop_map(|(read, write)| Shut { read, write });
        let how = (any::<bool>(), any::<bool>()).prop_map(|(keep, dontwait)| Reception { keep, dontwait });
        prop_oneof![
            4 => (any::<bool>(), any::<bool>()).prop_map(|(stream, waits)| Step::Socket { stream, waits }),
            1 => any::<bool>().prop_map(|stream| Step::Pair { stream }),
            2 => at().prop_map(Step::Close),
            5 => (at(), name()).prop_map(|(at, name)| Step::Bind(at, name)),
            1 => prop::sample::select(FILES.to_vec()).prop_map(Step::Unlink),
            6 => (at(), name()).prop_map(|(at, name)| Step::Connect(at, name)),
            1 => at().prop_map(Step::Disconnect),
            4 => (at(), 0..3_u32).prop_map(|(at, backlog)| Step::Listen(at, backlog)),
            4 => at().prop_map(Step::Accept),
            5 => (at(), data(), times()).prop_map(|(at, data, times)| Step::Write(at, data, times)),
            3 => (at(), name(), data(), times()).prop_map(|(at, name, data, times)| Step::SendTo(at, name, data, times)),
            4 => (at(), 0..9_usize).prop_map(|(at, room)| Step::Read(at, room)),
            3 => (at(), 0..6_usize, how).prop_map(|(at, room, how)| Step::Receive(at, room, how)),
            2 => (at(), 0..6_usize).prop_map(|(at, room)| Step::Look(at, room)),
            2 => (at(), shut).prop_map(|(at, shut)| Step::Shutdown(at, shut)),
        ]
    }

    /// よくある組み合わせ。ばらばらの頼みだけでは、つながったソケットまでめったに届かない。
    fn idiom() -> impl Strategy<Value = Vec<Step>> {
        let shut = (any::<bool>(), any::<bool>()).prop_map(|(read, write)| Shut { read, write });
        prop_oneof![
            8 => step().prop_map(|step| vec![step]),
            1 => (name(), 0..3_u32).prop_map(|(name, backlog)| vec![Step::Socket { stream: true, waits: true }, Step::Bind(LAST, name), Step::Listen(LAST, backlog)]),
            2 => (name(), shut, data()).prop_map(|(name, shut, data)| vec![Step::Socket { stream: true, waits: false }, Step::Shutdown(LAST, shut), Step::Connect(LAST, name), Step::Write(LAST, data, 1)]),
            1 => (name(), name(), data()).prop_map(|(own, name, data)| vec![Step::Socket { stream: false, waits: true }, Step::Bind(LAST, own), Step::Connect(LAST, name), Step::Write(LAST, data, 1)]),
            1 => (data(), any::<bool>()).prop_map(|(data, unread)| vec![Step::Pair { stream: false }, Step::Write(if unread { BEFORE } else { LAST }, data, 1), Step::Disconnect(LAST), Step::Write(BEFORE, vec![2], 1)]),
            1 => (0..MOST_OPEN, any::<bool>()).prop_map(|(at, dontwait)| vec![Step::Shutdown(at, Shut { read: true, write: false }), Step::Receive(at, 4, Reception { keep: false, dontwait })]),
            1 => (name(), data(), 9..14_usize).prop_map(|(name, data, times)| vec![Step::SendTo(LAST, name, data, times)]),
        ]
    }

    /// 待ち受けとつないだ組と、名前のある伝文の組から始める。
    fn furnished(name: Name) -> Vec<Step> {
        vec![
            Step::Socket { stream: true, waits: true },
            Step::Bind(0, name),
            Step::Listen(0, 1),
            Step::Socket { stream: true, waits: true },
            Step::Connect(1, name),
            Step::Accept(0),
            Step::Socket { stream: false, waits: true },
            Step::Bind(3, Name::Hidden("x")),
            Step::Socket { stream: false, waits: false },
            Step::Bind(4, Name::File("b")),
            Step::Connect(4, Name::Hidden("x")),
        ]
    }

    fn run() -> impl Strategy<Value = Vec<Step>> {
        let start = prop_oneof![Just(Vec::new()), prop::sample::select(vec![Name::File("a"), Name::Hidden("00000")]).prop_map(furnished)];
        (start, prop::collection::vec(idiom(), 0..40)).prop_map(|(start, idioms)| [start, idioms.concat()].concat())
    }

    /// 名前の持ち方。
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Claim {
        /// 作られた順の番号を持つファイル。
        Node(usize),
        Hidden,
        /// 受け付けた側は、待ち受けの名前を写すだけで、引かれない。
        Copied,
    }

    #[derive(Clone, Debug)]
    struct Letter {
        from: usize,
        /// 送り手が閉じたときの名前。
        gone: Option<Vec<u8>>,
        data: Vec<u8>,
    }

    /// ソケット一つ。番号は使い回さない。
    #[derive(Clone, Debug, Default)]
    struct End {
        closed: bool,
        stream: bool,
        name: Option<(Vec<u8>, Option<Claim>)>,
        listener: Option<(u32, VecDeque<usize>)>,
        peer: Option<usize>,
        /// 閉じた相手の名前。
        gone: Vec<u8>,
        /// 流れの相手が閉じたか。
        hung: bool,
        reset: bool,
        shut: Shut,
        chunks: VecDeque<Vec<u8>>,
        letters: VecDeque<Letter>,
    }

    impl End {
        fn shown(&self) -> Vec<u8> {
            self.name.as_ref().map_or_else(Vec::new, |(shown, _)| shown.clone())
        }

        fn reset(&mut self) -> Result<(), Refusal> {
            if std::mem::take(&mut self.reset) { Err(Refusal::ConnectionReset) } else { Ok(()) }
        }
    }

    #[derive(Clone, Debug, Default)]
    struct Model {
        ends: Vec<End>,
        nodes: BTreeMap<&'static str, usize>,
        made: usize,
        named: u32,
    }

    impl Model {
        fn add(&mut self, end: End) -> usize {
            self.ends.push(end);
            self.ends.len().saturating_sub(1)
        }

        /// 名前の指すソケット。
        fn holder(&self, claim: Claim, shown: Option<&[u8]>, stream: bool) -> Option<usize> {
            self.ends.iter().position(|end| {
                !end.closed && end.name.as_ref().is_some_and(|(name, held)| *held == Some(claim) && shown.is_none_or(|shown| shown == name && end.stream == stream))
            })
        }

        fn found(&self, name: Name, stream: bool) -> Result<usize, Refusal> {
            let found = match name {
                Name::File(name) => self.holder(Claim::Node(*self.nodes.get(name).ok_or(Refusal::NoEntry)?), None, stream),
                Name::Hidden(name) => self.holder(Claim::Hidden, Some(&hidden(name)), stream),
                Name::Any => None,
            };
            let found = found.ok_or(Refusal::ConnectionRefused)?;
            if self.ends[found].stream == stream { Ok(found) } else { Err(Refusal::WrongType) }
        }

        fn bind(&mut self, id: usize, name: Name) -> Result<(), Refusal> {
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
        fn turn(&mut self, id: usize, to: Option<usize>) {
            let old = std::mem::replace(&mut self.ends[id].peer, to);
            let Some(old) = old.filter(|_| old != to && !self.ends[id].letters.is_empty()) else { return };
            self.ends[id].letters.clear();
            let other = &mut self.ends[old];
            other.reset |= !other.closed && other.peer == Some(id);
        }

        fn connect(&mut self, id: usize, name: Name) -> Result<(), Refusal> {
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

        fn listen(&mut self, id: usize, backlog: u32) -> Result<(), Refusal> {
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

        fn accept(&mut self, id: usize) -> Result<usize, Refusal> {
            let end = &mut self.ends[id];
            if !end.stream {
                return Err(Refusal::NotSupported);
            }
            end.listener.as_mut().ok_or(Refusal::Invalid)?.1.pop_front().ok_or(Refusal::WouldBlock)
        }

        fn unread(&self, from: usize) -> usize {
            self.ends.iter().flat_map(|end| &end.letters).filter(|letter| letter.from == from).count()
        }

        fn write(&mut self, id: usize, data: &[u8]) -> Result<(), Refusal> {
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

        fn send(&mut self, id: usize, to: Option<Name>, data: &[u8]) -> Result<(), Refusal> {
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
        fn take(&mut self, id: usize, room: usize) -> Result<Vec<u8>, Refusal> {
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

        fn receive(&mut self, id: usize, room: usize, keep: bool, waits: bool) -> Result<(Vec<u8>, usize, Vec<u8>), Refusal> {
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

        fn shutdown(&mut self, id: usize, shut: Shut) {
            self.ends[id].shut = self.ends[id].shut.and(shut);
            if let Some(peer) = self.ends[id].peer.filter(|_| self.ends[id].stream) {
                self.ends[peer].shut = self.ends[peer].shut.and(Shut { read: shut.write, write: shut.read });
            }
        }

        fn close(&mut self, id: usize) {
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

        fn peer_name(&self, id: usize) -> Result<Vec<u8>, Refusal> {
            let peer = self.ends[id].peer.ok_or(Refusal::NotConnected)?;
            Ok(if self.ends[peer].closed { self.ends[id].gone.clone() } else { self.ends[peer].shown() })
        }

        /// 相手がまだ読んでいないものがあるか。
        fn unsent(&self, id: usize) -> bool {
            let end = &self.ends[id];
            if end.stream { !end.hung && end.peer.is_some_and(|peer| !self.ends[peer].chunks.is_empty()) } else { self.unread(id) != 0 }
        }
    }

    fn hidden(name: &str) -> Vec<u8> {
        format!("\0{name}").into_bytes()
    }

    fn files() -> Files<InMemory> {
        let identity = Identity { user: 1000, group: 1000 };
        let start = Start { process: Process(2), identity, root: identity, mode: 0o700, mask: 0o022, descriptors: 64, now: Time::default() };
        Files::new(Rules::LINUX, start, InMemory::new(1 << 16))
    }

    const fn kind(stream: bool) -> SocketKind {
        if stream { SocketKind::Stream } else { SocketKind::Datagram }
    }

    /// 開いている一つ。
    #[derive(Clone, Copy, Debug)]
    struct Opened {
        fd: i32,
        id: usize,
        waits: bool,
    }

    fn told<T>(answer: Result<T, Refusal>) -> Answer<T> {
        answer.map_err(Failure::Refused)
    }

    /// 本物と模型へ同じ頼みを一つ出し、答えを比べる。
    fn turn(files: &mut Files<InMemory>, model: &mut Model, opened: &mut Vec<Opened>, step: Step) -> Result<(), TestCaseError> {
        let place = |at: usize| if at >= BEFORE { opened.len().checked_sub(if at == LAST { 1 } else { 2 }) } else { at.checked_rem(opened.len()) };
        let one = |at: usize| opened.get(place(at)?).copied();
        match step {
            Step::Socket { stream, waits } if opened.len() < MOST_OPEN => {
                let status = if waits { Status::NONE } else { Status::NONBLOCK };
                let fd = files.socket(kind(stream), status, false);
                let Ok(fd) = fd else { return Err(TestCaseError::fail(format!("{fd:?}"))) };
                opened.push(Opened { fd, id: model.add(End { stream, ..End::default() }), waits });
            }
            Step::Pair { stream } if opened.len().saturating_add(1) < MOST_OPEN => {
                let pair = files.socket_pair(kind(stream), Status::NONE, false);
                let Ok((first, second)) = pair else { return Err(TestCaseError::fail(format!("{pair:?}"))) };
                let one = model.add(End { stream, ..End::default() });
                let other = model.add(End { stream, peer: Some(one), ..End::default() });
                model.ends[one].peer = Some(other);
                opened.extend([Opened { fd: first, id: one, waits: true }, Opened { fd: second, id: other, waits: true }]);
            }
            Step::Close(at) if let Some(at) = place(at) => {
                let Opened { fd, id, .. } = opened.remove(at);
                prop_assert_eq!(files.close(fd), Ok(()));
                model.close(id);
            }
            Step::Bind(at, name) if let Some(Opened { fd, id, .. }) = one(at) => prop_assert_eq!(files.bind(fd, name.asked()), told(model.bind(id, name))),
            Step::Unlink(name) => prop_assert_eq!(files.unlink(Path::here(name.as_bytes())), told(model.nodes.remove(name).map(|_| ()).ok_or(Refusal::NoEntry))),
            Step::Connect(at, name) if let Some(Opened { fd, id, .. }) = one(at) => prop_assert_eq!(files.connect(fd, name.asked()), told(model.connect(id, name))),
            Step::Disconnect(at) if let Some(Opened { fd, id, .. }) = one(at) && !model.ends[id].stream => {
                prop_assert_eq!(files.disconnect(fd), Ok(()));
                model.turn(id, None);
            }
            Step::Listen(at, backlog) if let Some(Opened { fd, id, .. }) = one(at) => prop_assert_eq!(files.listen(fd, backlog), told(model.listen(id, backlog))),
            Step::Accept(at) if opened.len() < MOST_OPEN && let Some(Opened { fd, id, .. }) = one(at) => {
                let got = files.accept(fd, Status::NONE, false);
                let expected = model.accept(id);
                prop_assert_eq!(got.map(|_| ()), told(expected.map(|_| ())));
                if let (Ok(fd), Ok(id)) = (got, expected) {
                    opened.push(Opened { fd, id, waits: true });
                }
            }
            Step::Write(at, data, times) if let Some(Opened { fd, id, .. }) = one(at) => {
                for _ in 0..times {
                    if model.unread(id) < MOST_LETTERS {
                        prop_assert_eq!(files.write_part(fd, &data, data.len()), told(model.write(id, &data)));
                    }
                }
            }
            Step::SendTo(at, name, data, times) if let Some(Opened { fd, id, .. }) = one(at) && !model.ends[id].stream => {
                for _ in 0..times {
                    if model.unread(id) < MOST_LETTERS {
                        prop_assert_eq!(files.send_message(fd, Some(name.asked()), &data), told(model.send(id, Some(name), &data)));
                    }
                }
            }
            Step::Read(at, room) if let Some(Opened { fd, id, waits }) = one(at) => {
                let mut out = vec![0; room];
                let got = files.read(fd, &mut out).map(|count| out[..count].to_vec());
                let expected = if model.ends[id].stream || room == 0 { model.take(id, room) } else { model.receive(id, room, false, waits).map(|(data, _, _)| data) };
                prop_assert_eq!(got, told(expected));
            }
            Step::Receive(at, room, how) if let Some(Opened { fd, id, waits }) = one(at) && !model.ends[id].stream => {
                let mut out = vec![0; room];
                let got = files.receive(fd, &mut out, how).map(|Datagram { copied, full, from }| (out[..copied].to_vec(), full, from));
                prop_assert_eq!(got, told(model.receive(id, room, how.keep, waits && !how.dontwait)));
            }
            Step::Look(at, room) if let Some(Opened { fd, id, .. }) = one(at) => {
                let mut out = vec![0; room];
                let got = files.look(fd, &mut out).map(|count| out[..count].to_vec());
                let mut seen = model.clone();
                // 見るのは先頭の塊だけ。
                seen.ends[id].chunks.truncate(1);
                let expected = if model.ends[id].stream && model.ends[id].peer.is_some() { seen.take(id, room) } else { Err(Refusal::BadDescriptor) };
                prop_assert_eq!(got, told(expected));
            }
            Step::Shutdown(at, shut) if let Some(Opened { fd, id, .. }) = one(at) => {
                let listening = model.ends[id].listener.is_some();
                prop_assert_eq!(files.shutdown(fd, shut), if listening { Err(Failure::Unmeasured(Case::Outside)) } else { Ok(()) });
                if !listening {
                    model.shutdown(id, shut);
                }
            }
            Step::Socket { .. } | Step::Pair { .. } | Step::Close(_) | Step::Bind(..) | Step::Connect(..) | Step::Disconnect(_) | Step::Listen(..) | Step::Accept(_)
            | Step::Write(..) | Step::SendTo(..) | Step::Read(..) | Step::Receive(..) | Step::Look(..) | Step::Shutdown(..) => {}
        }
        Ok(())
    }

    /// 開いているもの全ての、変えない問い合わせを比べる。
    fn compare(files: &Files<InMemory>, model: &Model, opened: &[Opened]) -> Result<(), TestCaseError> {
        prop_assert_eq!(files.audit(), Ok(()));
        for Opened { fd, id, .. } in opened {
            let end = &model.ends[*id];
            let paired = end.stream && end.peer.is_some();
            prop_assert_eq!(files.listening(*fd), end.listener.is_some());
            prop_assert_eq!(files.socket_name(*fd), Ok(end.shown()));
            prop_assert_eq!(files.peer_name(*fd), told(model.peer_name(*id)));
            prop_assert_eq!(files.socket_piece(*fd), paired.then_some(CHUNK));
            prop_assert_eq!(files.unsent(*fd), if model.unsent(*id) { Err(Failure::Unmeasured(Case::FullSocket)) } else { Ok(0) });
        }
        Ok(())
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(600))]

        #[test]
        fn local_sockets_match_a_model(steps in run(), closing in prop::collection::vec(0..MOST_OPEN, MOST_OPEN)) {
            let (mut files, mut model, mut opened) = (files(), Model::default(), Vec::new());
            for step in steps {
                turn(&mut files, &mut model, &mut opened, step)?;
                compare(&files, &model, &opened)?;
            }
            // 一つずつ閉じ、残りの全てを読み、空いた名前を付け直して、溜まっていた知らせを出し切る。
            for next in closing {
                turn(&mut files, &mut model, &mut opened, Step::Close(next))?;
                for at in 0..opened.len() {
                    for step in [Step::Receive(at, 64, Reception::default()), Step::Read(at, 64), Step::Write(at, vec![1], 1)] {
                        turn(&mut files, &mut model, &mut opened, step)?;
                    }
                }
                compare(&files, &model, &opened)?;
                for step in [Step::Socket { stream: true, waits: true }, Step::Bind(LAST, Name::Hidden("00000")), Step::Close(LAST)] {
                    turn(&mut files, &mut model, &mut opened, step)?;
                }
            }
            prop_assert!(opened.is_empty() && files.sockets().is_empty());
        }
    }
}
