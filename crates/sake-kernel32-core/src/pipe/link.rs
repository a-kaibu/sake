//! 一つのパイプの中身: 二つの向きの読まれていないバイトとメッセージの区切り、つながりの段階、済んでいない呼び出し。
//!
//! 呼び出しは [`Link::submit`] で頼み、済んだものを [`Link::settle`] が頼んだ印 ([`Ticket`]) と一緒に返す。すぐ済んだ答えも待ってから
//! 済んだ答えも、同じ規則と同じ道で決まる。同期の端の呼び出しは、前のものが済むまで並んで待つ。
//!
//! 規則は Windows 実機 (guest/npstate.golden・guest/npmessage.golden・guest/pipe.golden)。

use sake_save::Save;
use std::collections::VecDeque;

use crate::status::Status;

/// 頼んだ呼び出しの印。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Save)]
#[save(transparent)]
pub struct Ticket(pub u64);

/// パイプの二つの端。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Side {
    /// 作った側 (名前の無いパイプでは読む端)。
    #[save(1)]
    Server,
    /// 開いた側 (名前の無いパイプでは書く端)。
    #[save(2)]
    Client,
}

/// 端の読み方と待ち方。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Mode {
    /// メッセージを一つずつ読む。
    #[save(1)]
    pub message: bool,
    /// 進めなければ待たずに答える。
    #[save(2)]
    pub nowait: bool,
}

/// 端への呼び出し。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Work {
    /// 相手のつながるのを待つ。
    #[save(1)]
    Connect,
    /// 相手との間を切る。
    #[save(2)]
    Disconnect,
    /// 多くともこの数を読む。
    #[save(3)]
    Read(#[save(1)] usize),
    /// 書く。
    #[save(4)]
    Write(#[save(1)] Vec<u8>),
    /// 書いてから、返事を多くともこの数だけ読む。
    #[save(5)]
    Trade(#[save(1)] Vec<u8>, #[save(2)] usize),
    /// 取り出さずに、多くともこの数を見る。
    #[save(6)]
    Peek(#[save(1)] usize),
    /// 書いたものが全て読まれるのを待つ。
    #[save(7)]
    Flush,
    /// 読み方と待ち方を変える。
    #[save(8)]
    Reshape(#[save(1)] Mode),
    /// 端の今の様子を聞く。
    #[save(9)]
    Look,
}

/// 済んだ呼び出しの答え。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Done {
    /// 済んだ (返すものは無い)。
    #[save(1)]
    Fine,
    /// 読んだバイトと、メッセージに読み残しがあるか。
    #[save(2)]
    Read(#[save(1)] Vec<u8>, #[save(2)] bool),
    /// 書いたバイトの数。
    #[save(3)]
    Wrote(#[save(1)] usize),
    /// 見たもの。
    #[save(4)]
    Peeked {
        /// 見たバイト。
        #[save(1)]
        bytes: Vec<u8>,
        /// 置いてある全てのバイトの数。
        #[save(2)]
        held: usize,
        /// 見たメッセージの残り。バイトのパイプには区切りが無い (`None`)。
        #[save(3)]
        left: Option<usize>,
    },
    /// 端の今の読み方と待ち方。
    #[save(5)]
    Looked(#[save(1)] Mode),
    /// 断られた。
    #[save(6)]
    Refused(#[save(1)] Status),
    /// 受け付けた後で断られた ([`Work::Trade`] だけ)。非同期の端では、待った呼び出しの結果として届く。
    #[save(7)]
    Failed(#[save(1)] Status),
}

/// つながりの段階。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Stage {
    /// 相手を待っている。
    #[save(1)]
    Listening,
    /// つながっている。
    #[save(2)]
    Connected,
    /// 片方の端が閉じた。
    #[save(3)]
    Closing,
    /// サーバーが切った。
    #[save(4)]
    Disconnected,
}

/// 書かれた一まとまり。
#[derive(Debug, Save)]
struct Piece {
    /// 読まれていないバイト。
    #[save(1)]
    bytes: VecDeque<u8>,
    /// 置く場所が空くのを待つ呼び出しと、答えるバイトの数。
    #[save(2)]
    asker: Option<(Ticket, usize)>,
}

/// 一つの向きの流れ。
#[derive(Debug, Save)]
struct Conduit {
    /// 待たずに置けるバイトの数。
    #[save(1)]
    room: usize,
    /// 読まれていないもの (書かれた順)。
    #[save(2)]
    pieces: VecDeque<Piece>,
    /// 書かれるのを待つ読みと、多くとも読む数。あれば `pieces` は空。
    #[save(3)]
    readers: VecDeque<(Ticket, usize)>,
    /// 全て読まれるのを待つ呼び出し。
    #[save(4)]
    flushes: Vec<Ticket>,
}

/// 一つの端の呼び出しの並び。
#[derive(Debug, Default, Save)]
struct Post {
    /// 呼び出しを一つずつ済ませる同期の端か。
    #[save(1)]
    serial: bool,
    /// 読み方と待ち方。
    #[save(2)]
    mode: Mode,
    /// 前の呼び出しの済むのを待つもの。
    #[save(3)]
    line: VecDeque<(Ticket, Work)>,
    /// 済んでいない呼び出し (同期の端だけが覚える)。
    #[save(4)]
    running: Option<Ticket>,
}

/// 一つのパイプ。
#[derive(Debug, Save)]
pub struct Link {
    /// 書いた区切りを残すパイプか。
    #[save(1)]
    message: bool,
    #[save(2)]
    stage: Stage,
    /// クライアントからサーバーへの流れ。
    #[save(3)]
    inward: Conduit,
    /// サーバーからクライアントへの流れ。
    #[save(4)]
    outward: Conduit,
    #[save(5)]
    server: Post,
    #[save(6)]
    client: Post,
    /// つながるのを待つ呼び出し。
    #[save(7)]
    listeners: Vec<Ticket>,
    /// 済んで、まだ渡していない答え。
    #[save(8)]
    done: Vec<(Ticket, Done)>,
}

/// 読まれていないバイトが `held` ある、`room` バイトまで置ける流れに、残り `len` バイトを待たずに置けるか。
///
/// # 契約
/// - 後: 残りが無いか、足しても置ける量を超えないか @kani(pipe_placement) @test(sake::guests npstate::the_default_host_matches_windows)
///
/// 篩型で絞らない: 量はどの値でも (桁あふれは超えたことになる)
const fn fits(held: usize, len: usize, room: usize) -> bool {
    match held.checked_add(len) {
        Some(all) => len == 0 || all <= room,
        None => false,
    }
}

impl Conduit {
    /// 置ける量 `room` の空の流れ。
    ///
    /// # 契約
    /// - 後: 何も置いてなく、待つ呼び出しも無い @test(a_model_agrees)
    ///
    /// 篩型で絞らない: 置ける量はどの値でも (覚えるだけ)
    const fn new(room: usize) -> Self {
        Self { room, pieces: VecDeque::new(), readers: VecDeque::new(), flushes: Vec::new() }
    }

    /// 読まれていないバイトの数。
    ///
    /// # 契約
    /// - 後: 置いてあるまとまりの長さの和 @test(a_model_agrees)
    ///
    /// 篩型で絞らない: 大きさと数はどの値でも (数えるだけ)
    fn held(&self) -> usize {
        self.pieces.iter().map(|piece| piece.bytes.len()).sum()
    }

    /// 何も置いてなく、読みも待っていないか。
    ///
    /// # 契約
    /// - 後: まとまりも待つ読みも無いか @test(sake::guests npstate::the_default_host_matches_windows)
    fn idle(&self) -> bool {
        self.pieces.is_empty() && self.readers.is_empty()
    }

    /// 置いてあるものから、多くとも `most` バイトを読む。
    ///
    /// # 契約
    /// - 拒む: 何も置いてなければ `None`
    /// - 後: `whole` ならまとまりを一つまで (読み残せば真を添える)、そうでなければ区切りを越えて読む。置ける所へ収まった書き込みと、流しきった呼び出しの答えを `done` に足す @test(a_model_agrees)
    /// - 変える: self, done
    ///
    /// 篩型で絞らない: 大きさと数はどの値でも (数えるだけ)
    #[flux_rs::spec(fn(&mut Conduit, usize, bool, &mut Vec<(Ticket, Done)>) -> Option<(Vec<u8>, bool)>)]
    fn take(&mut self, most: usize, whole: bool, done: &mut Vec<(Ticket, Done)>) -> Option<(Vec<u8>, bool)> {
        let mut bytes = Vec::new();
        let mut first = true;
        let mut more = false;
        while first || (!whole && bytes.len() < most) {
            let Some(piece) = self.pieces.front_mut() else {
                if first {
                    return None;
                }
                break;
            };
            first = false;
            let count = most.saturating_sub(bytes.len()).min(piece.bytes.len());
            bytes.extend(piece.bytes.drain(..count));
            if !piece.bytes.is_empty() {
                more = whole;
                break;
            }
            // 読みきったまとまりの書き込みは済む。
            if let Some(Piece { asker: Some((ticket, len)), .. }) = self.pieces.pop_front() {
                done.push((ticket, Done::Wrote(len)));
            }
        }
        self.placed(done);
        Some((bytes, more))
    }

    /// 空いた所へ収まった書き込みと、流しきった呼び出しを済ませる。
    ///
    /// # 契約
    /// - 後: 先頭からの和が置ける量を超えない書き込みと、何も残っていなければ流しきるのを待つ呼び出しの答えを `done` に足す @test(a_model_agrees)
    /// - 変える: self, done
    fn placed(&mut self, done: &mut Vec<(Ticket, Done)>) {
        let mut held = 0usize;
        for piece in &mut self.pieces {
            held = held.saturating_add(piece.bytes.len());
            if held > self.room {
                break;
            }
            if let Some((ticket, len)) = piece.asker.take() {
                done.push((ticket, Done::Wrote(len)));
            }
        }
        if self.pieces.is_empty() {
            done.extend(self.flushes.drain(..).map(|ticket| (ticket, Done::Fine)));
        }
    }

    /// `bytes` を書く。待つ読みへ先に渡し、残りを置く。
    ///
    /// # 契約
    /// - 後: 待つ読みに順に渡し (`whole` の読みに入りきらない残りは次へ続く)、残りを置く。収まれば書いた数、収まらなければ `nowait` なら置かずに渡した数を答え、そうでなければ置いて待つ。`asker` が無ければ収まらなくても置くだけ @test(a_model_agrees)
    /// - 変える: self, done
    ///
    /// 篩型で絞らない: 書くバイトはどの長さでも (写すだけ)
    #[flux_rs::spec(fn(&mut Conduit, Option<Ticket>, &[u8], (bool, bool, bool), &mut Vec<(Ticket, Done)>))]
    fn put(&mut self, asker: Option<Ticket>, bytes: &[u8], (message, whole, nowait): (bool, bool, bool), done: &mut Vec<(Ticket, Done)>) {
        let mut rest = bytes;
        // 区切りの無いパイプの空の書き込みは、何も起こさない。
        let mut goes = message || !rest.is_empty();
        while goes && let Some((reader, most)) = self.readers.pop_front() {
            let (given, left) = rest.split_at(most.min(rest.len()));
            done.push((reader, Done::Read(given.to_vec(), whole && !left.is_empty())));
            rest = left;
            goes = !rest.is_empty();
        }
        let mut waits = false;
        if goes {
            let fit = fits(self.held(), rest.len(), self.room);
            waits = !fit && !nowait;
            if fit || waits || asker.is_none() {
                self.pieces.push_back(Piece { bytes: rest.iter().copied().collect(), asker: asker.filter(|_| waits).map(|ticket| (ticket, bytes.len())) });
                rest = &[];
            }
        }
        if let Some(ticket) = asker.filter(|_| !waits) {
            done.push((ticket, Done::Wrote(bytes.len().saturating_sub(rest.len()))));
        }
    }

    /// 置いたものを書かれた順に捨て、待つ呼び出しを `status` で断る。
    ///
    /// # 契約
    /// - 後: 流れは空になる。待っていた読みと流しきるのを待つ呼び出しは `status`。待っていた書き込みは、前のものを捨てて空いた所に収まれば成功、他は `status` @test(a_model_agrees) @test(sake::guests pipe::the_default_host_matches_windows) @test(sake::guests npstate::the_default_host_matches_windows)
    /// - 変える: self, done
    fn drop_all(&mut self, status: Status, done: &mut Vec<(Ticket, Done)>) {
        done.extend(self.readers.drain(..).map(|(ticket, _)| (ticket, Done::Refused(status))));
        while let Some(piece) = self.pieces.pop_front() {
            if let Some((ticket, _)) = piece.asker {
                done.push((ticket, Done::Refused(status)));
            }
            // 捨てて空いた所に収まった書き込みは、自分も捨てられる前に済む。
            if !self.pieces.is_empty() {
                self.placed(done);
            }
        }
        done.extend(self.flushes.drain(..).map(|ticket| (ticket, Done::Refused(status))));
    }

    /// 待つ呼び出し `ticket` を消す。書き込みなら、読まれていないバイトも捨てる。
    ///
    /// # 契約
    /// - 後: `ticket` を待たせていたか。その答えは出ない。空いた所へ収まった他の書き込みの答えを `done` に足す @test(sake::guests npstate::the_default_host_matches_windows)
    /// - 変える: self, done
    fn cancel(&mut self, ticket: Ticket, done: &mut Vec<(Ticket, Done)>) -> bool {
        let before = (self.readers.len(), self.pieces.len(), self.flushes.len());
        self.readers.retain(|(other, _)| *other != ticket);
        self.pieces.retain(|piece| piece.asker.is_none_or(|(other, _)| other != ticket));
        self.flushes.retain(|other| *other != ticket);
        let found = before != (self.readers.len(), self.pieces.len(), self.flushes.len());
        if found {
            self.placed(done);
        }
        found
    }
}

/// サーバーに切られて、つながりから外れたクライアントの端の答え。
///
/// # 契約
/// - 後: つなぐのは ERROR_INVALID_FUNCTION、他は ERROR_PIPE_NOT_CONNECTED @test(sake::guests npstate::the_default_host_matches_windows)
#[must_use]
pub const fn cut(work: &Work) -> Done {
    match work {
        Work::Connect => Done::Refused(Status::InvalidRequest),
        Work::Disconnect | Work::Read(_) | Work::Write(_) | Work::Trade(..) | Work::Peek(_) | Work::Flush | Work::Reshape(_) | Work::Look => Done::Refused(Status::PipeDisconnected),
    }
}

/// 新しいパイプの作り。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Built {
    /// メッセージのパイプか。
    pub message: bool,
    /// サーバーへの流れと、サーバーからの流れの置ける量。
    pub rooms: [usize; 2],
    /// サーバーの端の読み方と待ち方。
    pub mode: Mode,
    /// サーバーの端の読み書きを一つずつ済ませるか (FILE_FLAG_OVERLAPPED が無い)。
    pub serial: bool,
}

impl Link {
    /// 相手を待つ、作り `built` の新しいパイプ。
    ///
    /// # 契約
    /// - 後: サーバーの端だけがある @test(a_model_agrees)
    ///
    /// 篩型で絞らない: 置ける量はどの値でも (覚えるだけ)
    #[must_use]
    pub fn new(Built { message, rooms: [inward, outward], mode, serial }: Built) -> Self {
        Self {
            message,
            stage: Stage::Listening,
            inward: Conduit::new(inward),
            outward: Conduit::new(outward),
            server: Post { serial, mode, ..Post::default() },
            client: Post::default(),
            listeners: Vec::new(),
            done: Vec::new(),
        }
    }

    /// `bytes` を書き終えて書く側が閉じたパイプ (`sake run` の標準入力)。
    ///
    /// # 契約
    /// - 後: サーバーの端は `bytes` を読み終えると ERROR_BROKEN_PIPE @test(a_finished_input_ends)
    ///
    /// 篩型で絞らない: 読ませるバイトはどの長さでも (写すだけ)
    #[must_use]
    pub fn ended(bytes: &[u8]) -> Self {
        let mut link = Self::new(Built { message: false, rooms: [bytes.len(), 0], mode: Mode::default(), serial: true });
        link.inward.put(None, bytes, (false, false, false), &mut link.done);
        link.stage = Stage::Closing;
        link
    }

    /// 書く側が開いたままで、まだ何も書かれていないパイプ。書く側は OS の層の外 (`Session` の標準入力) にあり、
    /// [`Link::feed`] で書いて [`Link::close`] ([`Side::Client`]) で閉じる。
    ///
    /// # 契約
    /// - 後: つながった段階で、サーバーの端は書かれるまで読みを待つ @test(a_fed_input_waits_until_it_is_closed)
    #[must_use]
    pub fn opened() -> Self {
        let mut link = Self::new(Built { message: false, rooms: [0, 0], mode: Mode::default(), serial: true });
        link.stage = Stage::Connected;
        link
    }

    /// 外の書く側が `bytes` を書く。待つ読みへ渡し、残りは置ける量に依らず置く (量は書く側が [`Link::unread`] を見て抑える)。
    ///
    /// # 契約
    /// - 前: [`Link::opened`] のパイプで、書く側を閉じていない @caller
    /// - 後: 書いた順に読まれる @test(a_fed_input_waits_until_it_is_closed)
    /// - 変える: self
    pub fn feed(&mut self, bytes: &[u8]) {
        self.inward.put(None, bytes, (false, false, false), &mut self.done);
    }

    /// サーバーの端がまだ読んでいないバイトの数。
    ///
    /// # 契約
    /// - 後: 置いてある長さ @test(a_fed_input_waits_until_it_is_closed)
    #[must_use]
    pub fn unread(&self) -> usize {
        self.inward.held()
    }

    /// 今の段階。
    ///
    /// # 契約
    /// - 後: `stage` @test(a_model_agrees)
    #[must_use]
    pub const fn stage(&self) -> Stage {
        self.stage
    }

    /// `side` の端の読み方と待ち方。
    ///
    /// # 契約
    /// - 後: その端の `mode` @test(sake::guests npmessage::the_default_host_matches_windows)
    #[must_use]
    pub const fn mode(&self, side: Side) -> Mode {
        match side {
            Side::Server => self.server.mode,
            Side::Client => self.client.mode,
        }
    }

    /// `side` の端が読む流れ。
    ///
    /// # 契約
    /// - 後: サーバーなら `inward`、クライアントなら `outward` @test(a_model_agrees)
    const fn incoming(&self, side: Side) -> &Conduit {
        match side {
            Side::Server => &self.inward,
            Side::Client => &self.outward,
        }
    }

    /// `side` の端が読む流れと、書く流れと、答えの置き場。
    ///
    /// # 契約
    /// - 後: 読む流れ、書く流れ、`done` @test(a_model_agrees)
    /// - 変える: self
    const fn flows(&mut self, side: Side) -> (&mut Conduit, &mut Conduit, &mut Vec<(Ticket, Done)>) {
        match side {
            Side::Server => (&mut self.inward, &mut self.outward, &mut self.done),
            Side::Client => (&mut self.outward, &mut self.inward, &mut self.done),
        }
    }

    /// `side` の端の並び。
    ///
    /// # 契約
    /// - 後: その端の並び @test(a_model_agrees)
    /// - 変える: self
    const fn post(&mut self, side: Side) -> &mut Post {
        match side {
            Side::Server => &mut self.server,
            Side::Client => &mut self.client,
        }
    }

    /// `side` の端が読めるバイトの数。
    ///
    /// # 契約
    /// - 後: 読む流れに置いてあるバイトの数 @test(sake::guests npstate::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 大きさと数はどの値でも (数えるだけ)
    #[must_use]
    pub fn held(&self, side: Side) -> usize {
        self.incoming(side).held()
    }

    /// `side` の同期の端に、済んでいない呼び出しがあるか。
    ///
    /// # 契約
    /// - 後: 済んでいない呼び出しがあるか (非同期の端は偽) @test(a_model_agrees)
    #[must_use]
    pub const fn busy(&self, side: Side) -> bool {
        match side {
            Side::Server => self.server.running.is_some(),
            Side::Client => self.client.running.is_some(),
        }
    }

    /// クライアントの端がつながる。
    ///
    /// # 契約
    /// - 前: 段階は [`Stage::Listening`] @caller
    /// - 後: つながった段階になり、つながるのを待つ呼び出しが全て済む。クライアントの端はバイトを読み、待つ @test(sake::guests npstate::the_default_host_matches_windows) @test(sake::guests npstate::the_default_host_matches_windows)
    /// - 変える: self
    pub fn join(&mut self, serial: bool) {
        self.stage = Stage::Connected;
        self.client = Post { serial, ..Post::default() };
        self.done.extend(self.listeners.drain(..).map(|ticket| (ticket, Done::Fine)));
    }

    /// `side` の端に呼び出しを頼む。答えは [`Link::settle`] が返す。
    ///
    /// # 契約
    /// - 後: 非同期の端ならすぐに始め、同期の端なら並べる @test(a_model_agrees)
    /// - 変える: self
    pub fn submit(&mut self, side: Side, ticket: Ticket, work: Work) {
        if self.post(side).serial {
            self.post(side).line.push_back((ticket, work));
        } else {
            self.begin(side, ticket, work);
        }
    }

    /// 進められるだけ進めて、済んだ答えを済んだ順に取り出す。
    ///
    /// # 契約
    /// - 後: 残る呼び出しは、相手の端か先に並んだものが進むのを待つものだけ @test(a_model_agrees)
    /// - 変える: self
    pub fn settle(&mut self) -> Vec<(Ticket, Done)> {
        loop {
            let mut moved = false;
            for side in [Side::Server, Side::Client] {
                let done = &self.done;
                let post = match side {
                    Side::Server => &mut self.server,
                    Side::Client => &mut self.client,
                };
                if post.running.is_some_and(|running| done.iter().any(|(ticket, _)| *ticket == running)) {
                    post.running = None;
                }
                if post.running.is_none()
                    && let Some((ticket, work)) = post.line.pop_front()
                {
                    post.running = Some(ticket);
                    self.begin(side, ticket, work);
                    moved = true;
                }
            }
            if !moved {
                return core::mem::take(&mut self.done);
            }
        }
    }

    /// `side` の端の呼び出しを始める。すぐ済めば答えを `done` に足し、済まなければ待つ所に置く。
    ///
    /// # 契約
    /// - 後: 呼び出しは済んだか、待つ所にある @test(a_model_agrees) @test(sake::guests npstate::the_default_host_matches_windows)
    /// - 変える: self
    fn begin(&mut self, side: Side, ticket: Ticket, work: Work) {
        let done = match work {
            Work::Connect => self.connect(side, ticket),
            Work::Disconnect => Some(self.disconnect(side)),
            Work::Read(most) => self.read(side, ticket, most),
            Work::Write(bytes) => self.write(side, ticket, &bytes),
            Work::Trade(bytes, most) => self.trade(side, ticket, &bytes, most),
            Work::Peek(most) => Some(self.peek(side, most)),
            Work::Flush => self.flush(side, ticket),
            Work::Reshape(mode) => Some(self.reshape(side, mode)),
            Work::Look => Some(Done::Looked(self.mode(side))),
        };
        self.done.extend(done.map(|done| (ticket, done)));
    }

    /// 読み方と待ち方を変える。
    ///
    /// # 契約
    /// - 後: 待つ端を待たなくするときに、その端の待つ読みか、その端の書いた読まれていないものがあれば ERROR_PIPE_BUSY で変えない。他は `mode` になる @test(sake::guests npmessage::the_default_host_matches_windows)
    /// - 変える: self
    fn reshape(&mut self, side: Side, mode: Mode) -> Done {
        let (incoming, outgoing, _) = self.flows(side);
        let running = !incoming.readers.is_empty() || !outgoing.pieces.is_empty();
        let post = self.post(side);
        if mode.nowait && !post.mode.nowait && running {
            return Done::Refused(Status::PipeBusy);
        }
        post.mode = mode;
        Done::Fine
    }

    /// つながるのを待つ。
    ///
    /// # 契約
    /// - 拒む: 待ち始めたら `None`
    /// - 後: クライアントは ERROR_INVALID_FUNCTION、つながっていれば ERROR_PIPE_CONNECTED、相手が閉じていれば ERROR_NO_DATA。切った後なら待つ段階に戻る。待たない端は ERROR_PIPE_LISTENING @test(sake::guests npstate::the_default_host_matches_windows)
    /// - 変える: self
    fn connect(&mut self, side: Side, ticket: Ticket) -> Option<Done> {
        if side == Side::Client {
            return Some(Done::Refused(Status::InvalidRequest));
        }
        match self.stage {
            Stage::Connected => return Some(Done::Refused(Status::PipeConnected)),
            Stage::Closing => return Some(Done::Refused(Status::PipeClosing)),
            Stage::Listening | Stage::Disconnected => {}
        }
        self.stage = Stage::Listening;
        if self.server.mode.nowait {
            return Some(Done::Refused(Status::PipeListening));
        }
        self.listeners.push(ticket);
        None
    }

    /// 相手との間を切る。
    ///
    /// # 契約
    /// - 後: クライアントは ERROR_INVALID_FUNCTION、もう切れていれば ERROR_PIPE_NOT_CONNECTED。そうでなければ読まれていないものを捨て、両方の端の待つ呼び出しを ERROR_PIPE_NOT_CONNECTED で断る @test(sake::guests npstate::the_default_host_matches_windows) @test(sake::guests npstate::the_default_host_matches_windows)
    /// - 変える: self
    fn disconnect(&mut self, side: Side) -> Done {
        if side == Side::Client {
            return Done::Refused(Status::InvalidRequest);
        }
        if self.stage == Stage::Disconnected {
            return Done::Refused(Status::PipeDisconnected);
        }
        self.stage = Stage::Disconnected;
        self.done.extend(self.listeners.drain(..).map(|ticket| (ticket, Done::Refused(Status::PipeDisconnected))));
        self.inward.drop_all(Status::PipeDisconnected, &mut self.done);
        self.outward.drop_all(Status::PipeDisconnected, &mut self.done);
        self.done.extend(self.client.line.drain(..).map(|(ticket, work)| (ticket, cut(&work))));
        Done::Fine
    }

    /// 読み書きのできる段階でなければ、その断り。
    ///
    /// # 契約
    /// - 拒む: 読み書きできれば `None`
    /// - 後: 相手を待っていれば ERROR_PIPE_LISTENING、切れていれば ERROR_PIPE_NOT_CONNECTED @test(sake::guests npstate::the_default_host_matches_windows)
    const fn unready(&self) -> Option<Done> {
        match self.stage {
            Stage::Listening => Some(Done::Refused(Status::PipeListening)),
            Stage::Disconnected => Some(Done::Refused(Status::PipeDisconnected)),
            Stage::Connected | Stage::Closing => None,
        }
    }

    /// 多くとも `most` バイトを読む。
    ///
    /// # 契約
    /// - 拒む: 待ち始めたら `None`
    /// - 後: 置いてあるものを読む。何も無ければ、相手が閉じていれば ERROR_BROKEN_PIPE、待たない端は ERROR_NO_DATA @test(a_model_agrees) @test(sake::guests npstate::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 大きさと数はどの値でも (数えるだけ)
    #[flux_rs::spec(fn(&mut Link, Side, Ticket, usize) -> Option<Done>)]
    fn read(&mut self, side: Side, ticket: Ticket, most: usize) -> Option<Done> {
        if let Some(refused) = self.unready() {
            return Some(refused);
        }
        let (mode, stage) = (self.mode(side), self.stage);
        let (incoming, _, done) = self.flows(side);
        if let Some((bytes, more)) = incoming.take(most, mode.message, done) {
            return Some(Done::Read(bytes, more));
        }
        if stage == Stage::Closing {
            return Some(Done::Refused(Status::PipeBroken));
        }
        if mode.nowait {
            return Some(Done::Refused(Status::PipeEmpty));
        }
        incoming.readers.push_back((ticket, most));
        None
    }

    /// 書く。
    ///
    /// # 契約
    /// - 拒む: 待ち始めたか、答えを `done` に足したら `None`
    /// - 後: 相手が閉じていれば ERROR_NO_DATA、他は [`Conduit::put`] @test(a_model_agrees) @test(sake::guests npstate::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 書くバイトはどの長さでも (写すだけ)
    #[flux_rs::spec(fn(&mut Link, Side, Ticket, &[u8]) -> Option<Done>)]
    fn write(&mut self, side: Side, ticket: Ticket, bytes: &[u8]) -> Option<Done> {
        if let Some(refused) = self.unready() {
            return Some(refused);
        }
        if self.stage == Stage::Closing {
            return Some(Done::Refused(Status::PipeClosing));
        }
        self.pour(side, Some(ticket), bytes);
        None
    }

    /// つながった相手へ書く。
    ///
    /// # 契約
    /// - 後: [`Conduit::put`] に従う。待つ読みの読み方は相手の端の今の設定 @test(a_model_agrees)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 書くバイトはどの長さでも (写すだけ)
    #[flux_rs::spec(fn(&mut Link, Side, Option<Ticket>, &[u8]))]
    fn pour(&mut self, side: Side, asker: Option<Ticket>, bytes: &[u8]) {
        let other = match side {
            Side::Server => Side::Client,
            Side::Client => Side::Server,
        };
        let ways = (self.message, self.mode(other).message, self.mode(side).nowait);
        let (_, outgoing, done) = self.flows(side);
        outgoing.put(asker, bytes, ways, done);
    }

    /// 書いてから返事を読む。
    ///
    /// # 契約
    /// - 拒む: 返事を待ち始めたら `None`
    /// - 後: メッセージを読む端でつながっていなければ ERROR_BAD_PIPE。読んでいないものか待つ読みがあれば受け付けた後の ERROR_PIPE_BUSY。書いたものは置ける量を超えても置き、待たない端でも返事を待つ @test(sake::guests npmessage::the_default_host_matches_windows) @test(sake::guests npstate::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 書くバイトと読む量はどの長さでも (写すだけ)
    #[flux_rs::spec(fn(&mut Link, Side, Ticket, &[u8], usize) -> Option<Done>)]
    fn trade(&mut self, side: Side, ticket: Ticket, bytes: &[u8], most: usize) -> Option<Done> {
        if self.stage != Stage::Connected || !self.mode(side).message {
            return Some(Done::Refused(Status::InvalidPipeState));
        }
        if !self.incoming(side).idle() {
            return Some(Done::Failed(Status::PipeBusy));
        }
        self.pour(side, None, bytes);
        let (incoming, ..) = self.flows(side);
        incoming.readers.push_back((ticket, most));
        None
    }

    /// 取り出さずに見る。
    ///
    /// # 契約
    /// - 後: つながっていなければ ERROR_BAD_PIPE、相手が閉じて何も無ければ ERROR_BROKEN_PIPE。メッセージのパイプは初めの一つだけ、バイトのパイプは続けて見る @test(a_model_agrees) @test(sake::guests npmessage::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 大きさと数はどの値でも (数えるだけ)
    fn peek(&self, side: Side, most: usize) -> Done {
        match self.stage {
            Stage::Listening | Stage::Disconnected => return Done::Refused(Status::InvalidPipeState),
            Stage::Connected | Stage::Closing => {}
        }
        let pieces = &self.incoming(side).pieces;
        let held = self.held(side);
        match pieces.front() {
            None if self.stage == Stage::Closing => Done::Refused(Status::PipeBroken),
            None => Done::Peeked { bytes: Vec::new(), held: 0, left: Some(0) },
            Some(first) if self.message => {
                let bytes: Vec<u8> = first.bytes.iter().copied().take(most).collect();
                let left = first.bytes.len().saturating_sub(bytes.len());
                Done::Peeked { bytes, held, left: Some(left) }
            }
            Some(_) => Done::Peeked { bytes: pieces.iter().flat_map(|piece| piece.bytes.iter().copied()).take(most).collect(), held, left: None },
        }
    }

    /// 書いたものが全て読まれるのを待つ。
    ///
    /// # 契約
    /// - 拒む: 待ち始めたら `None`
    /// - 後: 読まれていないものが無いか、つながっていなければすぐ済む @test(a_model_agrees) @test(sake::guests npstate::the_default_host_matches_windows)
    /// - 変える: self
    fn flush(&mut self, side: Side, ticket: Ticket) -> Option<Done> {
        let (_, outgoing, _) = self.flows(side);
        if outgoing.pieces.is_empty() {
            return Some(Done::Fine);
        }
        outgoing.flushes.push(ticket);
        None
    }

    /// `side` の端の最後のハンドルが閉じた。どちらの端も無くなったかを返す。
    ///
    /// # 契約
    /// - 後: その端の待つ読みと、その端へ書いて待つ呼び出しと、その端から読むのを待つ呼び出しは ERROR_BROKEN_PIPE で済む。その端の書いたものは残り、その端へ書かれたものは捨てる。相手がつながっていれば片方が閉じた段階になって偽、相手がいなければ真 @test(a_model_agrees) @test(sake::guests npstate::the_default_host_matches_windows)
    /// - 変える: self
    pub fn close(&mut self, side: Side) -> bool {
        self.done.extend(self.listeners.drain(..).map(|ticket| (ticket, Done::Refused(Status::PipeBroken))));
        let (incoming, outgoing, done) = self.flows(side);
        incoming.drop_all(Status::PipeBroken, done);
        done.extend(outgoing.readers.drain(..).map(|(ticket, _)| (ticket, Done::Refused(Status::PipeBroken))));
        let alone = self.stage != Stage::Connected;
        if !alone {
            self.stage = Stage::Closing;
        }
        alone
    }

    /// 呼び出し `ticket` を取り消す。取り消せたかを返す (答えは出ない)。
    ///
    /// # 契約
    /// - 後: 済んでいなければ取り消して真。書き込みの読まれていないバイトは捨てる @test(sake::guests npstate::the_default_host_matches_windows)
    /// - 変える: self
    pub fn cancel(&mut self, ticket: Ticket) -> bool {
        let before = self.listeners.len();
        self.listeners.retain(|other| *other != ticket);
        let mut found = self.listeners.len() != before;
        for flow in [&mut self.inward, &mut self.outward] {
            found |= flow.cancel(ticket, &mut self.done);
        }
        for post in [&mut self.server, &mut self.client] {
            let before = post.line.len();
            post.line.retain(|(other, _)| *other != ticket);
            found |= post.line.len() != before;
            if post.running == Some(ticket) {
                post.running = None;
            }
        }
        found
    }
}

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;
