//! 同じ機械の中の `AF_INET`: 番地と port の表。
//!
//! 機械が持つ番地はループバック (127.0.0.0/8) だけで、0.0.0.0 はその全てを指す。外の番地へは出ない。同じ port は、番地が
//! 重なれば一つのソケットだけが持てる。両方が使い回し (`SO_REUSEADDR`) を頼み、どちらも待ち受けていなければ重ねられる。

use sake_ordered::BTreeMap;

pub mod attempts;
pub mod streams;

/// 選ぶ port の始め (`ip_local_port_range`)。
pub const FIRST_CHOSEN: u16 = 32_768;
/// 選ぶ port の終わり。
pub const LAST_CHOSEN: u16 = 60_999;
/// 特権が要らない最初の port (`ip_unprivileged_port_start`)。
pub const FIRST_UNPRIVILEGED: u16 = 1024;

/// 番地と port。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Endpoint {
    /// IPv4 の番地。
    pub address: [u8; 4],
    /// port。0 は決まっていない。
    pub port: u16,
}

impl Endpoint {
    /// 二つの番地が、同じ接続を取り合うか。
    fn overlaps(self, other: Endpoint) -> bool {
        self.port == other.port && (self.address == other.address || self.address == ANY || other.address == ANY)
    }
}

/// どの番地でも受ける番地。
pub const ANY: [u8; 4] = [0; 4];

/// この機械で名乗れる番地か。ループバックの他に、群れ (224.0.0.0/4) と同報 (255.255.255.255) は名乗れる。
#[must_use]
pub const fn local(address: [u8; 4]) -> bool {
    let [first, second, third, fourth] = address;
    first == 127 || (first == 0 && second == 0 && third == 0 && fourth == 0) || (first >= 224 && first < 240) || (first == 255 && second == 255 && third == 255 && fourth == 255)
}

/// 運び方。port の表は運び方ごとに別。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Transport {
    /// TCP。
    Stream,
    /// UDP。
    Datagram,
}

/// 頼む人の持つ権利。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Right {
    /// 1024 未満の port も持てる。
    Privileged,
    /// 持てない。
    Ordinary,
}

/// port を頼む中身。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Claim {
    /// 運び方。
    pub transport: Transport,
    /// 頼む番地と port。port が 0 なら選ぶ。
    pub wanted: Endpoint,
    /// 使い回しを頼んだ。
    pub reuse: bool,
}

/// port を持てない理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Taken {
    /// 重なる番地と port を他が持つ (`EADDRINUSE`)。
    InUse,
    /// この機械の番地でない (`EADDRNOTAVAIL`)。
    NotHere,
    /// 特権の要る port (`EACCES`)。
    Denied,
    /// もう持っている (`EINVAL`)。
    Bound,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Held {
    claim: Claim,
    listening: bool,
}

/// port の表。鍵はソケットの番号。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ports {
    held: BTreeMap<u64, Held>,
    /// 次に選ぶことを試す port。
    next: u16,
}

impl Default for Ports {
    fn default() -> Ports {
        Ports::new()
    }
}

impl Ports {
    /// 何も持っていない表。
    #[must_use]
    pub const fn new() -> Ports {
        Ports { held: BTreeMap::new(), next: FIRST_CHOSEN }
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
        self.held.values().all(|other| {
            other.claim.transport != claim.transport || !other.claim.wanted.overlaps(claim.wanted) || (claim.reuse && other.claim.reuse && !other.listening)
        })
    }

    /// port の選び方は、前に選んだ次から順に、空いているもの。
    fn chosen(&mut self, claim: Claim) -> Option<u16> {
        for _ in FIRST_CHOSEN..=LAST_CHOSEN {
            let port = self.next;
            self.next = if port >= LAST_CHOSEN { FIRST_CHOSEN } else { port.saturating_add(1) };
            let wanted = Endpoint { port, ..claim.wanted };
            // 選ぶ port は、使い回しを頼んでいても他と重ねない。
            if self.free(Claim { wanted, reuse: false, ..claim }) {
                return Some(port);
            }
        }
        None
    }

    /// ソケット `id` に番地と port を持たせる (`bind`)。
    ///
    /// # 契約
    /// - 拒む: この機械の番地でなければ `Taken::NotHere`、権利なく 1024 未満なら `Taken::Denied`、持っていれば
    ///   `Taken::Bound`、重なるか選べる port が無ければ `Taken::InUse`
    /// - 後: port が 0 なら 32768 から 60999 の空いた port @test(sake-net-core inet::tests::no_two_sockets_share_an_address)
    /// - 変える: self
    /// - 失敗: 変えうる self — 次に試す port が進む @test(sake-net-core inet::tests::ports_run_out)
    ///
    /// 篩型で絞らない: どの値でも (ゲストが決める)
    pub fn bind(&mut self, id: u64, claim: Claim, right: Right) -> Result<(), Taken> {
        if !local(claim.wanted.address) {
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
        self.held.insert(id, Held { claim: Claim { wanted: Endpoint { port, ..claim.wanted }, ..claim }, listening: false });
        Ok(())
    }

    /// 待ち受けを始めた。後から同じ port は使い回せない。
    pub fn listening(&mut self, id: u64) {
        if let Some(held) = self.held.get_mut(&id) {
            held.listening = true;
        }
    }

    /// `to` へ届く接続を受けるソケット。番地がそのままのものを、0.0.0.0 より先に選ぶ。
    ///
    /// # 契約
    /// - 後: 待ち受けていなければ `None` @test(sake-net-core inet::tests::a_connection_finds_its_listener)
    ///
    /// 篩型で絞らない: どの値でも
    #[must_use]
    pub fn listener(&self, transport: Transport, to: Endpoint) -> Option<u64> {
        let mut any = None;
        for (id, held) in &self.held {
            if !held.listening || held.claim.transport != transport || held.claim.wanted.port != to.port {
                continue;
            }
            if held.claim.wanted.address == to.address {
                return Some(*id);
            }
            if held.claim.wanted.address == ANY {
                any = Some(*id);
            }
        }
        any
    }

    /// 受け付けた接続の端 `id` が、待ち受けと同じ番地と port を使う。
    pub fn adopt(&mut self, id: u64, transport: Transport, local: Endpoint) {
        self.held.insert(id, Held { claim: Claim { transport, wanted: local, reuse: false }, listening: false });
    }

    /// ソケット `id` が無くなった。
    pub fn release(&mut self, id: u64) {
        self.held.remove(&id);
    }
}

#[cfg(test)]
mod tests;
