//! 同じ機械の中の `AF_INET`: 番地と port の表。
//!
//! 機械が持つ番地はループバック (127.0.0.0/8) だけで、0.0.0.0 はその全てを指す。外の番地へは出ない。同じ port を二つの
//! ソケットが持てるかは、OS の決まり ([`Stack`]) で違う。両方が使い回し (`SO_REUSEADDR`) を頼み、どちらも待ち受けていなければ
//! 重ねられる。

use sake_ordered::{BTreeMap, BTreeSet};
use sake_save::Save;

mod types;
pub use types::{Endpoint, Stack, Transport, Right, Claim, Group, Taken, Lingering, InternetState, InternetRow};

pub mod attempts;
pub mod group;
pub mod outbound;
pub mod datagrams;
pub mod streams;

/// 選ぶ port の始め (`ip_local_port_range`)。
pub const FIRST_CHOSEN: u16 = 32_768;
/// 選ぶ port の終わり。
pub const LAST_CHOSEN: u16 = 60_999;
/// 特権が要らない最初の port (`ip_unprivileged_port_start`)。
pub const FIRST_UNPRIVILEGED: u16 = 1024;

/// 閉じた接続の番地と port が残る秒数 (`TCP_TIMEWAIT_LEN`)。
pub const LINGERING: u64 = 60;

/// Windows の選ぶ port の始め。
pub const WINDOWS_FIRST_CHOSEN: u16 = 49_152;
/// Windows の選ぶ port の終わり。
pub const WINDOWS_LAST_CHOSEN: u16 = 65_535;

/// どの番地でも受ける番地。
pub const ANY: [u8; 4] = [0; 4];

/// この機械で名乗れる番地か。ループバックの他に、群れ (224.0.0.0/4) と同報 (255.255.255.255) は名乗れる。
#[must_use]
pub const fn local(address: [u8; 4]) -> bool {
    let [first, second, third, fourth] = address;
    first == 127 || (first == 0 && second == 0 && third == 0 && fourth == 0) || (first >= 224 && first < 240) || (first == 255 && second == 255 && third == 255 && fourth == 255)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
struct Held {
    claim: Claim,
    listening: bool,
    /// 持った順番。
    order: u64,
}

/// 閉じた後に残る番地と port。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
struct Remnant {
    claim: Claim,
    remote: Endpoint,
    /// 相手の終わりも届いた (`TIME_WAIT`)。まだなら `FIN_WAIT2`。
    both: bool,
    /// 消える秒。
    until: u64,
}

/// port の表。鍵はソケットの番号。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Ports {
    held: BTreeMap<u64, Held>,
    /// 先に閉じた接続が残した番地と port (`TIME_WAIT`)。
    remnants: BTreeMap<u64, Remnant>,
    /// 今の秒。
    now: u64,
    /// 次に選ぶことを試す port。
    next: u16,
    /// これまでに持たせた数。
    taken: u64,
    /// どの OS の決まりか。
    stack: Stack,
}

impl Default for Ports {
    fn default() -> Ports {
        Ports::new()
    }
}

impl Ports {
    /// 何も持っていない Linux の表。
    #[must_use]
    pub const fn new() -> Ports {
        Ports::of(Stack::Linux)
    }

    /// 何も持っていない `stack` の表。
    #[must_use]
    pub const fn of(stack: Stack) -> Ports {
        let (first, _) = stack.chosen();
        Ports { held: BTreeMap::new(), remnants: BTreeMap::new(), now: 0, next: first, taken: 0, stack }
    }

    /// ソケット `id` の持つ番地と port。持っていなければ 0.0.0.0:0。
    #[must_use]
    pub fn endpoint(&self, id: u64) -> Endpoint {
        match self.held.get(&id) {
            Some(held) => held.claim.wanted,
            None => Endpoint::default(),
        }
    }

    fn free(&self, claim: Claim) -> bool {
        let apart = |other: &Claim| other.transport != claim.transport || !self.stack.clashes(other.wanted, claim.wanted);
        let reused = |other: &Claim| claim.reuse && other.reuse;
        let grouped = |other: &Claim| claim.group.shares(other.group);
        self.held.values().all(|other| apart(&other.claim) || grouped(&other.claim) || (reused(&other.claim) && !other.listening))
            && self.remnants.values().all(|other| other.until <= self.now || apart(&other.claim) || reused(&other.claim) || grouped(&other.claim))
    }

    /// `claim` の番地で、他が使っている port。選ぶ port は、使い回しを頼んでいても他と重ねない。
    fn used(&self, claim: Claim) -> BTreeSet<u16> {
        let mut used = BTreeSet::new();
        let mut add = |other: Claim| {
            let same = Endpoint { port: other.wanted.port, ..claim.wanted };
            if other.transport == claim.transport && self.stack.clashes(other.wanted, same) {
                used.insert(same.port);
            }
        };
        for other in self.held.values() {
            add(other.claim);
        }
        for other in self.remnants.values() {
            if other.until > self.now {
                add(other.claim);
            }
        }
        used
    }

    /// port の選び方は、前に選んだ次から順に、空いているもの。
    fn chosen(&mut self, claim: Claim) -> Option<u16> {
        let (first, last) = self.stack.chosen();
        let used = self.used(claim);
        let port = (self.next..=last).chain(first..self.next).find(|port| !used.contains(port))?;
        self.next = if port >= last { first } else { port.saturating_add(1) };
        Some(port)
    }

    /// ソケット `id` に番地と port を持たせる (`bind`)。
    ///
    /// # 契約
    /// - 拒む: この機械の番地でなければ `Taken::NotHere`、権利なく 1024 未満なら `Taken::Denied`、持っていれば
    ///   `Taken::Bound`、重なるか選べる port が無ければ `Taken::InUse`
    /// - 後: port が 0 なら 32768 から 60999 の空いた port @test(sake-net-core inet::tests::no_two_sockets_share_an_address)
    /// - 後: 選べる port が全て使われるまでは選べる @test(sake-net-core inet::tests::ports_run_out)
    pub fn bind(&mut self, id: u64, claim: Claim, right: Right) -> Result<(), Taken> {
        if !self.stack.holds(claim.wanted.address) {
            return Err(Taken::NotHere);
        }
        if claim.wanted.port != 0 && claim.wanted.port < FIRST_UNPRIVILEGED && right == Right::Ordinary {
            return Err(Taken::Denied);
        }
        if self.held.contains_key(&id) {
            return Err(Taken::Bound);
        }
        let port = match claim.wanted.port {
            0 => self.chosen(claim).ok_or(Taken::InUse)?,
            port => {
                if !self.free(claim) {
                    return Err(Taken::InUse);
                }
                port
            }
        };
        self.hold(id, Claim { wanted: Endpoint { port, ..claim.wanted }, ..claim });
        Ok(())
    }

    /// 待ち受けを始める。後から同じ port は使い回せない。
    ///
    /// # 契約
    /// - 拒む: 使い回しで重ねた、組が違う相手が待ち受けていれば `Taken::InUse`
    /// - 後: 持っていなければ何も変えない @test(sake-net-core inet::tests::only_one_of_the_shared_ports_listens)
    pub fn listening(&mut self, id: u64) -> Result<(), Taken> {
        let Some(mine) = self.held.get(&id).map(|held| held.claim) else { return Ok(()) };
        let rival = self.held.iter().any(|(other, held)| {
            *other != id && held.listening && held.claim.transport == mine.transport && self.stack.clashes(held.claim.wanted, mine.wanted) && !mine.group.shares(held.claim.group)
        });
        if rival {
            return Err(Taken::InUse);
        }
        if let Some(held) = self.held.get_mut(&id) {
            held.listening = true;
        }
        Ok(())
    }

    /// ソケット `id` の使い回しの頼み (`SO_REUSEADDR`) を変える。
    pub fn share(&mut self, id: u64, reuse: bool) {
        if let Some(held) = self.held.get_mut(&id) {
            held.claim.reuse = reuse;
        }
    }

    /// 時刻を進めて、期限の過ぎた残りを消す。
    ///
    /// # 契約
    /// - 後: 残した番地と port は [`LINGERING`] 秒で使える @test(sake-net-core inet::tests::a_closed_connection_keeps_its_port_for_a_while)
    pub fn advance(&mut self, now: u64) {
        self.now = now;
        let mut gone = Vec::new();
        for (id, remnant) in &self.remnants {
            if remnant.until <= now {
                gone.push(*id);
            }
        }
        for id in gone {
            self.remnants.remove(&id);
        }
    }

    /// 先に閉じたソケット `id` の番地と port を、しばらく残す。`both` は相手の終わりが先に届いていたか。
    pub fn linger(&mut self, id: u64, local: Endpoint, remote: Endpoint, both: bool) {
        if let Some(held) = self.held.remove(&id) {
            self.remnants.insert(id, Remnant { claim: Claim { wanted: local, ..held.claim }, remote, both, until: self.now.saturating_add(LINGERING) });
        }
    }

    /// 相手の終わりが届いたので、`id` の残りはここから数え直す。
    pub fn linger_again(&mut self, id: u64) {
        if let Some(remnant) = self.remnants.get_mut(&id)
            && !remnant.both
        {
            (remnant.both, remnant.until) = (true, self.now.saturating_add(LINGERING));
        }
    }

    /// 残っている接続の全て。
    ///
    /// # 契約
    /// - 後: 期限の過ぎたものは無い @test(sake-net-core inet::tests::a_closed_connection_keeps_its_port_for_a_while)
    #[must_use]
    pub fn lingering(&self) -> Vec<Lingering> {
        let mut all = Vec::new();
        for remnant in self.remnants.values() {
            if remnant.until > self.now {
                all.push(Lingering { local: remnant.claim.wanted, remote: remnant.remote, both: remnant.both, seconds: remnant.until.saturating_sub(self.now) });
            }
        }
        all
    }

    /// 相手の切断が届いたので、`id` の残りは消える。
    pub fn forget_remnant(&mut self, id: u64) {
        self.remnants.remove(&id);
    }

    /// `to` へ届く接続を受けるソケット。組の中の振り分けは [`Ports::spread`]。
    ///
    /// # 契約
    /// - 後: 待ち受けていなければ `None` @test(sake-net-core inet::tests::a_connection_finds_its_listener)
    #[must_use]
    pub fn listener(&self, transport: Transport, to: Endpoint) -> Option<u64> {
        let waiting_at = |address| {
            self.held.iter().find_map(|(id, held)| {
                let reached = held.claim.wanted == Endpoint { address, port: to.port };
                (held.listening && held.claim.transport == transport && reached).then_some(*id)
            })
        };
        // その番地の待ち受けが、0.0.0.0 の待ち受けより先 (guest/winstream.golden の two listeners)。
        waiting_at(to.address).or_else(|| waiting_at(ANY))
    }

    /// 受け付けた接続の端 `id` が、待ち受けと同じ番地と port を使う。使い回しの頼みは待ち受けから引き継ぐ。
    pub fn adopt(&mut self, id: u64, claim: Claim) {
        self.hold(id, claim);
    }

    fn hold(&mut self, id: u64, claim: Claim) {
        self.taken = self.taken.saturating_add(1);
        self.held.insert(id, Held { claim, listening: false, order: self.taken });
    }

    /// `port` を持つ UDP のソケットと、その番地。後から持ったものが後ろ。
    #[must_use]
    pub fn datagram_holders(&self, port: u16) -> Vec<(u64, [u8; 4])> {
        let mut holders = Vec::new();
        for (id, held) in &self.held {
            if held.claim.transport == Transport::Datagram && held.claim.wanted.port == port {
                holders.push((held.order, *id, held.claim.wanted.address));
            }
        }
        holders.sort_unstable();
        holders.into_iter().map(|(_, id, address)| (id, address)).collect()
    }

    /// ソケット `id` が無くなった。
    pub fn release(&mut self, id: u64) {
        self.held.remove(&id);
    }
}

#[cfg(test)]
mod tests;
