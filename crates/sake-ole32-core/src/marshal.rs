//! CoMarshalInterface の参照の数え方と、流れに書く OBJREF の形。関数は `sake-ole32` の `marshal`。
//!
//! 全て Windows 実機 (guest/comarshal.golden) で測った。
//! - 進程内の受け渡しは、同じアパートメントなら元のポインタを返す。参照は、同じオブジェクトの受け渡しを一つの控えでまとめて持つ。
//!   控えは IUnknown の参照を一つと、IUnknown でない口ごとの参照を二つ持つ。
//! - 控えは受け渡しの回数を数える。普通の旗の受け渡しは CoUnmarshalInterface のたびに一つ減り、表の旗 (TABLESTRONG・TABLEWEAK) は
//!   減らない。CoReleaseMarshalData はどちらでも一つ減らす。0 になれば控えの参照を全て返し、それより後の取り出しは
//!   CO_E_OBJNOTCONNECTED。控えの無い流れの CoReleaseMarshalData は S_OK。
//! - 流れに書くのは 68 バイトの標準の OBJREF。

use kome::ThreadId;
use sake_ordered::BTreeMap;
use sake_save::Save;

#[cfg(test)]
mod tests;

/// 流れに書く OBJREF の大きさ。
pub const OBJREF: usize = 68;
/// 流れから先に読む大きさ (印・種類・IID)。
pub const HEAD: usize = 24;
/// [`HEAD`] の、流れの読みに渡す数。
pub const HEAD_BYTES: u32 = 24;
/// 流れから後で読む大きさ。
pub const REST_BYTES: u32 = 44;
/// OBJREF の印 ("MEOW")。
const SIGNATURE: u32 = 0x574F_454D;
/// 標準の OBJREF の種類。
const STANDARD: u32 = 1;
/// 普通の旗の受け渡しが持つ公開の参照の数。
const PUBLIC_REFERENCES: u32 = 5;
/// STDOBJREF の SORF_NOPING (TABLEWEAK の受け渡しに立つ)。
const NO_PING: u32 = 1;

/// MSHLFLAGS_TABLESTRONG と MSHLFLAGS_TABLEWEAK。
const TABLE_FLAGS: u32 = 3;
/// MSHLFLAGS_TABLEWEAK。
const WEAK_FLAG: u32 = 2;

/// 進程内に代理の登録がある IID (測った中で CoMarshalInterface が通ったもの)。
const REGISTERED: [u32; 17] = [0x1, 0xB, 0xC, 0xD, 0x20400, 0x20404, 0x100, 0x101, 0x109, 0x10B, 0x10C, 0x10E, 0x112, 0x118, 0x122, 0x0F, 0x10F];
/// 代理の登録が無いと測った IID (IDropSource)。
const UNREGISTERED: [u32; 1] = [0x121];
/// OLE の GUID (`xxxxxxxx-0000-0000-C000-000000000046`) の Data4。
const OLE_DATA4: u64 = 0xC000_0000_0000_0046;

/// IID の代理の登録。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Proxy {
    /// 登録がある。
    Registered,
    /// 登録が無い (REGDB_E_IIDNOTREG)。
    Missing,
    /// OLE の形の GUID で、登録を測っていない。
    Unmeasured,
}

/// `iid` の代理の登録。IUnknown は控えが直に扱うので渡さない。
///
/// # 契約
/// - 後: OLE の形の GUID は測った表、他の形はアプリの GUID で登録が無い @test(known_proxies)
#[must_use]
pub fn proxy(iid: [u8; 16]) -> Proxy {
    let [a, b, c, d, e, f, g, h, i, j, k, l, m, n, o, p] = iid;
    if [e, f, g, h] != [0; 4] || u64::from_be_bytes([i, j, k, l, m, n, o, p]) != OLE_DATA4 {
        return Proxy::Missing;
    }
    let number = u32::from_le_bytes([a, b, c, d]);
    if REGISTERED.contains(&number) {
        Proxy::Registered
    } else if UNREGISTERED.contains(&number) {
        Proxy::Missing
    } else {
        Proxy::Unmeasured
    }
}

/// 受け渡しを表の旗で頼んだか。
///
/// # 契約
/// - 後: TABLESTRONG か TABLEWEAK の旗があれば真 @test(objref_round_trip)
#[must_use]
pub const fn table_marshal(flags: u32) -> bool {
    flags & TABLE_FLAGS != 0
}

/// 流れに書く OBJREF の中身。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Objref {
    /// 口の IID。
    pub iid: [u8; 16],
    /// MSHLFLAGS。
    pub flags: u32,
    /// 控えの番号。
    pub stub: u64,
}

impl Objref {
    /// 流れに書くバイト。
    ///
    /// # 契約
    /// - 後: [`Objref::parse`] で控えの番号と旗の表か否かが戻る @test(objref_round_trip)
    #[must_use]
    pub fn bytes(self) -> Vec<u8> {
        let weak = if self.flags & WEAK_FLAG == 0 { 0 } else { NO_PING };
        let public = if table_marshal(self.flags) { 0 } else { PUBLIC_REFERENCES };
        let mut out = Vec::with_capacity(OBJREF);
        out.extend(SIGNATURE.to_le_bytes());
        out.extend(STANDARD.to_le_bytes());
        out.extend(self.iid);
        out.extend(weak.to_le_bytes());
        out.extend(public.to_le_bytes());
        // OXID と OID は控えの番号、IPID は番号と IID の先頭。
        out.extend(1_u64.to_le_bytes());
        out.extend(self.stub.to_le_bytes());
        out.extend(self.stub.to_le_bytes());
        out.extend(self.iid.iter().take(8));
        // 空の番地の列 (数 0 と安全の位置 0)。
        out.extend([0; 4]);
        out
    }

    /// 先頭の [`HEAD`] バイトが標準の OBJREF のものか。
    ///
    /// # 契約
    /// - 後: 印と種類が合えば真 @test(objref_round_trip)
    #[must_use]
    pub fn is_standard(head: &[u8]) -> bool {
        let word = |at: usize| head.get(at..).and_then(|rest| rest.first_chunk::<4>()).copied().map(u32::from_le_bytes);
        word(0) == Some(SIGNATURE) && word(4) == Some(STANDARD)
    }

    /// [`OBJREF`] バイトから、控えの番号と表の旗。
    ///
    /// # 契約
    /// - 拒む: 短ければ `None`
    /// - 後: [`Objref::bytes`] の値 @test(objref_round_trip)
    #[must_use]
    pub fn parse(bytes: &[u8]) -> Option<Mark> {
        let public = bytes.get(28..).and_then(|rest| rest.first_chunk::<4>()).copied().map(u32::from_le_bytes)?;
        let stub = bytes.get(40..).and_then(|rest| rest.first_chunk::<8>()).copied().map(u64::from_le_bytes)?;
        Some(Mark { stub, table: public == 0 })
    }
}

/// 流れから読んだ控えの指し方。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Mark {
    /// 控えの番号。
    #[save(1)]
    pub stub: u64,
    /// 表の旗の受け渡しか。
    #[save(2)]
    pub table: bool,
}

/// 控えを持つアパートメント。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Home {
    /// 一本のスレッドのアパートメント。
    #[save(1)]
    Single(#[save(1)] ThreadId),
    /// 複数のスレッドのアパートメント (進程に一つ)。
    #[save(2)]
    Multi,
}

/// IUnknown でない口の控え。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Face {
    /// 口の IID。
    #[save(1)]
    pub iid: [u8; 16],
    /// 口のポインタ (参照を二つ持つ)。
    #[save(2)]
    pub pointer: u32,
}

/// 一つのオブジェクトの受け渡しの控え。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Stub {
    /// 持つアパートメント。
    #[save(1)]
    pub home: Home,
    /// IUnknown のポインタ (参照を一つ持つ)。
    #[save(2)]
    pub identity: u32,
    /// 受け渡しの回数。
    #[save(3)]
    pub count: u32,
    /// IUnknown でない口。
    #[save(4)]
    pub faces: Vec<Face>,
}

impl Stub {
    /// 控えの参照を返すポインタ (口は二回ずつ、IUnknown は一回)。
    fn references(self) -> Vec<u32> {
        let mut all = Vec::new();
        for face in &self.faces {
            all.push(face.pointer);
            all.push(face.pointer);
        }
        all.push(self.identity);
        all
    }
}

/// 受け渡しを作る途中の仕事。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Job {
    /// 渡すオブジェクト。
    #[save(1)]
    pub object: u32,
    /// 口の IID。
    #[save(2)]
    pub iid: [u8; 16],
    /// MSHLFLAGS。
    #[save(3)]
    pub flags: u32,
    /// 書く流れ。
    #[save(4)]
    pub stream: u32,
    /// CoMarshalInterThreadInterfaceInStream の出力先。
    #[save(5)]
    pub out: Option<u32>,
    /// 持つアパートメント。
    #[save(6)]
    pub home: Home,
}

/// ゲストのオブジェクトの関数を呼んだ後の続き。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Step {
    /// IMarshal を尋ねた。
    #[save(1)]
    AskedMarshal(#[save(1)] Job),
    /// IUnknown を尋ねた。
    #[save(2)]
    AskedIdentity(#[save(1)] Job),
    /// 口を尋ねた。
    #[save(3)]
    AskedFace {
        /// 仕事。
        #[save(1)]
        job: Job,
        /// IUnknown のポインタ。
        #[save(2)]
        identity: u32,
    },
    /// 口の参照をもう一つ取った。
    #[save(4)]
    Added {
        /// 仕事。
        #[save(1)]
        job: Job,
        /// IUnknown のポインタ。
        #[save(2)]
        identity: u32,
        /// 口のポインタ。
        #[save(3)]
        pointer: u32,
    },
    /// 取り出しの QueryInterface が戻った。
    #[save(5)]
    Unmarshaled(#[save(1)] Mark),
    /// アパートメントの終わりの参照を返している。
    #[save(6)]
    Ending {
        /// 残りのポインタ (後ろから返す)。
        #[save(1)]
        rest: Vec<u32>,
        /// このプロセスの最後の CoUninitialize か。
        #[save(2)]
        last: bool,
    },
}

/// 控えの表。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Marshals {
    #[save(1)]
    stubs: BTreeMap<u64, Stub>,
    #[save(2)]
    last: u64,
}

/// 新しい受け渡し。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Export {
    /// 持つアパートメント。
    #[save(1)]
    pub home: Home,
    /// IUnknown のポインタ (QueryInterface で参照を一つ取った)。
    #[save(2)]
    pub identity: u32,
    /// IUnknown でない口の、QueryInterface で参照を一つ取ったポインタ。
    #[save(3)]
    pub face: Option<Face>,
}

/// 受け渡しを控えた後。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Exported {
    /// 控えの番号。
    pub stub: u64,
    /// 余った参照を返すポインタ。
    pub spare: Vec<u32>,
}

impl Marshals {
    /// `home` の `identity` の控えの番号。
    fn find(&self, home: Home, identity: u32) -> Option<u64> {
        self.stubs.iter().find(|(_, stub)| stub.home == home && stub.identity == identity).map(|(id, _)| *id)
    }

    /// 控えが口 `iid` を持つか (持たなければ口の参照をもう一つ取る)。
    ///
    /// # 契約
    /// - 後: 控えが無ければ偽 @test(a_history_returns_every_reference)
    #[must_use]
    pub fn has_face(&self, home: Home, identity: u32, iid: [u8; 16]) -> bool {
        self.find(home, identity).and_then(|id| self.stubs.get(&id)).is_some_and(|stub| stub.faces.iter().any(|face| face.iid == iid))
    }

    /// 受け渡しを一つ数える。新しい口は、呼ぶ人がもう一つ参照を取ってから渡す。
    ///
    /// # 契約
    /// - 後: 控えに既にある参照は余り @test(a_history_returns_every_reference)
    /// - 失敗: 変えうる self — 数と番号が進む
    pub fn export(&mut self, Export { home, identity, face }: Export) -> Exported {
        let mut spare = Vec::new();
        let id = if let Some(id) = self.find(home, identity) {
            spare.push(identity);
            id
        } else {
            self.last = self.last.wrapping_add(1);
            self.stubs.insert(self.last, Stub { home, identity, count: 0, faces: Vec::new() });
            self.last
        };
        if let Some(stub) = self.stubs.get_mut(&id) {
            stub.count = stub.count.saturating_add(1);
            if let Some(face) = face {
                if stub.faces.iter().any(|known| known.iid == face.iid) {
                    spare.push(face.pointer);
                } else {
                    stub.faces.push(face);
                }
            }
        }
        Exported { stub: id, spare }
    }

    /// 番号 `id` の控え。
    ///
    /// # 契約
    /// - 後: 返し終えた控えは `None` @test(a_history_returns_every_reference)
    #[must_use]
    pub fn stub(&self, id: u64) -> Option<&Stub> {
        self.stubs.get(&id)
    }

    /// 取り出した後。普通の旗なら数を一つ減らし、0 なら返す参照。
    ///
    /// # 契約
    /// - 後: 表の旗は何も変えない @test(a_history_returns_every_reference)
    pub fn consume(&mut self, Mark { stub, table }: Mark) -> Vec<u32> {
        if table { Vec::new() } else { self.release(stub) }
    }

    /// 数を一つ減らし、0 なら控えを消して返す参照。控えが無ければ何もしない。
    ///
    /// # 契約
    /// - 後: 最後の一つなら控えの参照の全て @test(a_history_returns_every_reference)
    pub fn release(&mut self, stub: u64) -> Vec<u32> {
        let Some(entry) = self.stubs.get_mut(&stub) else { return Vec::new() };
        entry.count = entry.count.saturating_sub(1);
        if entry.count > 0 {
            return Vec::new();
        }
        match self.stubs.remove(&stub) {
            Some(gone) => gone.references(),
            None => Vec::new(),
        }
    }

    /// アパートメント `home` の終わり。控えを全て消して返す参照。
    ///
    /// # 契約
    /// - 後: `home` の控えは残らない @test(a_history_returns_every_reference)
    pub fn end(&mut self, home: Home) -> Vec<u32> {
        let mut ids = Vec::new();
        for (id, stub) in &self.stubs {
            if stub.home == home {
                ids.push(*id);
            }
        }
        let mut all = Vec::new();
        for id in ids {
            if let Some(gone) = self.stubs.remove(&id) {
                all.extend(gone.references());
            }
        }
        all
    }
}
