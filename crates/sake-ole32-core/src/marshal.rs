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

mod objref;
mod step;
#[cfg(test)]
mod tests;

pub use objref::{HEAD, HEAD_BYTES, Mark, OBJREF, Objref, Proxy, REST_BYTES, proxy, table_marshal};
pub use step::{Job, Step};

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
