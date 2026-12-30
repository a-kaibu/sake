//! 足したドライバと開いた自前の変換の表の引き方。

use sake_num::{Absent, OrAbsent as _};

use super::handles::{Handles, OwnFacts, Pair, Pick, Want, id};
use super::Added;
use crate::builtin::Place;
use crate::host::{Installed, Object, Serial};
use crate::script::Whom;
use super::Candidate;

impl Handles {
    /// 全てのプロセスの駆動部か (`global`)、このプロセスだけの駆動部。
    ///
    /// # 契約
    /// - 後: 並びの順。このプロセスだけの駆動部は新しいものが先 @test(prop_the_registry_follows_its_model) @test(sake::guests acmuser::the_default_host_matches_windows)
    #[must_use]
    pub fn roster(&self, global: bool) -> Vec<(u32, &Added)> {
        let mut found = Vec::new();
        if global {
            for serial in &self.globals {
                if let Some(added) = self.added.get(serial) {
                    found.push((*serial, added));
                }
            }
            return found;
        }
        for (serial, added) in self.added.iter().rev() {
            if !added.global {
                found.push((*serial, added));
            }
        }
        found
    }

    /// 足した駆動部 `added` を、番号 `serial` で並びに入れる。
    ///
    /// # 契約
    /// - 後: 全てのプロセスの駆動部なら、その並びの終わりに入る @test(prop_the_registry_follows_its_model) @test(sake::guests acmuser::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, u32, Added))]
    pub fn enlist(&mut self, serial: u32, added: Added) {
        if added.global {
            self.globals.push(serial);
        }
        self.added.insert(serial, added);
    }

    /// 番号 `serial` の駆動部を並びから除く。
    ///
    /// # 契約
    /// - 後: 表と並びのどちらにも無い @test(prop_the_registry_follows_its_model) @test(sake::guests acmuser::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, u32))]
    pub fn dismiss(&mut self, serial: u32) {
        self.added.remove(&serial);
        self.globals.retain(|kept| *kept != serial);
    }

    /// プロセスの終わりに片付けの知らせを送る駆動部が残っているか。
    ///
    /// # 契約
    /// - 後: 足して外していない駆動部があれば真 @test(prop_the_registry_follows_its_model) @test(sake::guests acmuser::the_default_host_matches_windows)
    #[must_use]
    pub const fn keeps_drivers(&self) -> bool {
        !self.added.is_empty()
    }

    /// 足した駆動部の HACMDRIVERID と fdwSupport。
    ///
    /// # 契約
    /// - 後: 種類 (`global`) の中の並びの順 @test(prop_the_registry_follows_its_model) @test(sake::guests acmuser::the_default_host_matches_windows)
    #[must_use]
    pub fn own_ids(&self, global: bool) -> Vec<(u32, u32)> {
        self.roster(global).into_iter().filter_map(|(serial, added)| id(serial).map(|id| (id, added.support))).collect()
    }

    /// 足した駆動部の HACMDRIVERID `handle` の番号。
    ///
    /// # 契約
    /// - 拒む: 足していないか、外したなら `None`
    /// - 後: 足した順の番号 @test(prop_the_registry_follows_its_model) @test(sake::guests acmuser::the_default_host_matches_windows)
    #[must_use]
    pub fn own_listed(&self, handle: u32) -> Option<u32> {
        let Serial(serial) = Installed(Place::count()).serial(handle)?;
        self.added.contains_key(&serial).then_some(serial)
    }

    /// HACMDRIVERID か HACMDRIVER か HACMSTREAM `object` の後ろの、足した駆動部の番号。
    ///
    /// # 契約
    /// - 拒む: 足した駆動部のハンドルでなければ `None`
    /// - 後: 足した順の番号 @test(prop_the_registry_follows_its_model) @test(sake::guests acmuser::the_default_host_matches_windows)
    #[must_use]
    pub fn own_behind(&self, object: u32) -> Option<u32> {
        let open = self.opened_own.get(&object).map(|open| open.serial);
        let flow = self.flows.get(&object).map(|flow| flow.begun.serial);
        self.own_listed(object).or(open).or(flow)
    }

    /// `object` の後ろの、足した駆動部の HACMDRIVERID。
    ///
    /// # 契約
    /// - 拒む: 足した駆動部のハンドルでなければ `None`
    /// - 後: 足したときに渡した HACMDRIVERID @test(prop_the_registry_follows_its_model) @test(sake::guests acmuser::the_default_host_matches_windows)
    #[must_use]
    pub fn own_id(&self, object: u32) -> Option<u32> {
        id(self.own_behind(object)?)
    }

    /// 説明を聞ける HACMDRIVERID か HACMDRIVER `handle` の、足した駆動部。
    ///
    /// # 契約
    /// - 拒む: 足した駆動部のハンドルでなければ `None`
    /// - 後: 表の駆動部 @test(prop_the_registry_follows_its_model) @test(sake::guests acmuser::the_default_host_matches_windows)
    #[must_use]
    pub fn own_named(&self, handle: u32) -> Option<&Added> {
        let open = self.opened_own.get(&handle).map(|open| open.serial);
        self.added.get(&self.own_listed(handle).or(open)?)
    }

    /// acmMetrics の相手 `object` の、足した駆動部の説明。
    ///
    /// # 契約
    /// - 拒む: 足した駆動部のハンドルでなければ `None`
    /// - 後: このプロセスだけの駆動部の順位は 0、全てのプロセスの駆動部は Windows の駆動部の後ろの順位 @test(prop_the_registry_follows_its_model) @test(sake::guests acmuser::the_default_host_matches_windows)
    #[must_use]
    pub fn own_facts(&self, object: u32) -> Option<OwnFacts> {
        let serial = self.own_behind(object)?;
        let added = self.added.get(&serial)?;
        let mut priority = 0;
        if added.global {
            priority = Place::count();
            for other in &self.globals {
                priority = priority.saturating_add(1);
                if *other == serial {
                    break;
                }
            }
        }
        Some(OwnFacts { support: added.support, largest: added.size(None).absent_default(Absent::Unset), priority })
    }

    /// 足した駆動部だけの、種類 `tag` の形式の最も大きいバイト数。
    ///
    /// # 契約
    /// - 拒む: 扱う駆動部が無ければ `None`
    /// - 後: cbFormatSize の最も大きいもの @test(prop_the_registry_follows_its_model) @test(sake::guests acmuser::the_default_host_matches_windows)
    #[must_use]
    pub fn own_largest(&self, tag: Option<u32>) -> Option<u32> {
        self.added.values().filter_map(|added| added.size(tag)).max()
    }

    /// 全ての駆動部から種類 `tag` を探すときに説明を聞く駆動部。
    ///
    /// # 契約
    /// - 後: 並びの中で終わりの、その種類を扱う駆動部 @test(prop_the_registry_follows_its_model) @test(sake::guests acmuser::the_default_host_matches_windows)
    #[must_use]
    pub fn describer(&self, tag: u32) -> Pick {
        let last = |global: bool| self.roster(global).into_iter().rev().find(|(_, added)| added.handles(tag)).map(|(_, added)| added.whom);
        if let Some(whom) = last(true) {
            return Pick::Own(whom);
        }
        if Place::handled(tag) {
            return Pick::Other;
        }
        last(false).map(Pick::Own).absent(Absent::NotFound, Pick::Other)
    }

    /// 全ての駆動部から、種類 `tag` (0 ならどれでも) の最も大きい形式を答える駆動部。
    ///
    /// # 契約
    /// - 後: 並びの中で初めの、最も大きい形式の駆動部 @test(prop_the_registry_follows_its_model) @test(sake::guests acmuser::the_default_host_matches_windows)
    #[must_use]
    pub fn largest_describer(&self, tag: u32) -> Pick {
        let asked = (tag != 0).then_some(tag);
        let (mut pick, mut most) = (Pick::Other, None);
        for (_, added) in self.roster(false) {
            let size = added.size(asked);
            if size > most {
                (pick, most) = (Pick::Own(added.whom), size);
            }
        }
        let built_in = Place::largest(asked);
        if built_in > most {
            (pick, most) = (Pick::Other, built_in);
        }
        for (_, added) in self.roster(true) {
            let size = added.size(asked);
            if size > most {
                (pick, most) = (Pick::Own(added.whom), size);
            }
        }
        pick
    }

    /// 元 `from` と先 `to` の両方を扱う駆動部。
    ///
    /// # 契約
    /// - 後: 種類 (`global`) の中の並びの順 @test(prop_the_registry_follows_its_model) @test(sake::guests acmuser::the_default_host_matches_windows)
    #[must_use]
    pub fn both(&self, global: bool, Pair { from, to }: Pair) -> Vec<(u32, Whom)> {
        let mut found = Vec::new();
        for (serial, added) in self.roster(global) {
            if added.handles(from) && to.is_none_or(|to| added.handles(to)) {
                found.push((serial, added.whom));
            }
        }
        found
    }

    /// 種類 `tag` の形式を `kind` (ACMDRIVERDETAILS_SUPPORTF_CODEC か CONVERTER) で変換するという駆動部。
    ///
    /// # 契約
    /// - 後: 種類 (`global`) の中の並びの順 @test(prop_the_registry_follows_its_model) @test(sake::guests acmuser::the_default_host_matches_windows)
    #[must_use]
    pub fn openers(&self, global: bool, Want { tag, kind }: Want) -> Vec<Candidate> {
        let mut found = Vec::new();
        for (serial, added) in self.roster(global) {
            if added.support & kind != 0 && added.handles(tag) {
                found.push(Candidate::Own { serial, whom: added.whom });
            }
        }
        found
    }

    /// 次に開く駆動部の HACMDRIVER。
    ///
    /// # 契約
    /// - 拒む: 32 ビットで表せなければ `None`
    /// - 後: まだ渡していないハンドル @test(prop_the_registry_follows_its_model) @test(sake::guests acmuser::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self) -> Option<u32>)]
    pub fn issue_open(&mut self) -> Option<u32> {
        let handle = Object::Open.handle(self.made)?;
        self.made = self.made.saturating_add(1);
        Some(handle)
    }

    /// 足した全ての駆動部の受け手。
    ///
    /// # 契約
    /// - 後: 並びの順 @test(prop_the_registry_follows_its_model) @test(sake::guests acmuser::the_default_host_matches_windows)
    #[must_use]
    pub fn everyone(&self) -> Vec<Whom> {
        self.roster(false).into_iter().chain(self.roster(true)).map(|(_, added)| added.whom).collect()
    }

    /// 開いた HACMDRIVER `handle` の、足した駆動部の、足したときの受け手。
    ///
    /// # 契約
    /// - 拒む: 足した駆動部を開いたハンドルでなければ `None`
    /// - 後: 形式の種類の説明は、開いたときでなく足したときの dwDriverId で聞く @test(prop_the_registry_follows_its_model) @test(sake::guests acmuser::the_default_host_matches_windows)
    #[must_use]
    pub fn own_opened(&self, handle: u32) -> Option<Whom> {
        let serial = self.opened_own.get(&handle)?.serial;
        self.added.get(&serial).map(|added| added.whom)
    }
}
