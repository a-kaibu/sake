//! msacm32 の状態と、ハンドルの引き方。

use sake_ordered::BTreeMap;
use sake_save::Save;

use super::{Added, Buffers, OpenOwn, OwnFlow, Stream};
use crate::builtin::{AcmDriver, Place};
use crate::host::{Installed, Object, Serial};
use crate::metrics::Subject;
use crate::script::Whom;

/// msacm32 の状態 (プロセスの状態の一部)。
#[derive(Debug, Default, Save)]
pub struct Handles {
    /// 駆動部の一覧を使ったか。
    pub loaded: bool,
    /// 開いている HACMDRIVER から、その駆動部へ。
    pub open: BTreeMap<u32, Place>,
    /// 今までに作った HACMDRIVER の数。
    pub made: u32,
    /// 開いている HACMSTREAM から、その流れへ。
    pub streams: BTreeMap<u32, Stream>,
    /// 今までに作った HACMSTREAM の数。
    pub streamed: u32,
    /// アプリが足した駆動部。鍵は足した順の番号。
    pub added: BTreeMap<u32, Added>,
    /// アプリが足した駆動部のうち、全てのプロセスのものの番号。並びの順。
    pub globals: Vec<u32>,
    /// 今までに足した駆動部の数。
    pub adds: u32,
    /// 開いている HACMDRIVER から、アプリが足した駆動部へ。
    pub opened_own: BTreeMap<u32, OpenOwn>,
    /// 開いている HACMSTREAM から、アプリが足した駆動部の流れへ。
    pub flows: BTreeMap<u32, OwnFlow>,
}

/// 流れ `handle` の番地 `at` の頭。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Head {
    /// HACMSTREAM。
    pub handle: u32,
    /// 頭の番地。
    pub at: u32,
}

/// 変換の元と、決めていれば先の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pair {
    /// 元の種類。
    pub from: u32,
    /// 先の種類。
    pub to: Option<u32>,
}

/// 開くものの種類と仕事。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Want {
    /// 形式の種類。
    pub tag: u32,
    /// ACMDRIVERDETAILS_SUPPORTF_CODEC か CONVERTER。
    pub kind: u32,
}

/// 番号 `serial` の駆動部の HACMDRIVERID。
///
/// # 契約
/// - 拒む: 32 ビットで表せなければ `None`
/// - 後: Windows に入っている駆動部の後ろの番号のハンドル @test(prop_the_registry_follows_its_model) @test(sake::guests acmuser::the_default_host_matches_windows)
#[must_use]
pub fn id(serial: u32) -> Option<u32> {
    Installed(Place::count()).id(Serial(serial))
}

/// 種類の説明を答える駆動部。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pick {
    /// 足した駆動部。
    Own(Whom),
    /// Windows に入っている駆動部か、無い。
    Other,
}

/// ハンドルの後ろの、足した駆動部の説明。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OwnFacts {
    /// fdwSupport。
    pub support: u32,
    /// 形式の最も大きいバイト数。
    pub largest: u32,
    /// 優先の順位。
    pub priority: u32,
}

impl Handles {
    /// 開いている HACMDRIVER `handle` の駆動部。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ `None`
    /// - 後: 表の駆動部 @test(prop_the_registry_follows_its_model) @test(sake::guests acmadmin::the_default_host_matches_windows)
    #[must_use]
    pub fn opened(&self, handle: u32) -> Option<&'static AcmDriver> {
        self.open.get(&handle).and_then(|place| place.driver())
    }

    /// 説明を聞ける HACMDRIVERID か HACMDRIVER `handle` の駆動部。
    ///
    /// # 契約
    /// - 拒む: 渡していないか閉じたハンドルなら `None`
    /// - 後: 表の駆動部 @test(prop_the_registry_follows_its_model) @test(sake::guests acmedge::the_default_host_matches_windows)
    #[must_use]
    pub fn named(&self, handle: u32) -> Option<&'static AcmDriver> {
        Place::listed(handle).and_then(Place::driver).or_else(|| self.opened(handle))
    }

    /// HACMDRIVERID か HACMDRIVER か HACMSTREAM `object` の駆動部。
    ///
    /// # 契約
    /// - 拒む: 渡していないか閉じたハンドルなら `None`
    /// - 後: 流れは変換している駆動部 @test(prop_the_registry_follows_its_model) @test(sake::guests acmadmin::the_default_host_matches_windows)
    #[must_use]
    pub fn behind(&self, object: u32) -> Option<Place> {
        let open = self.open.get(&object).copied();
        Place::listed(object).or(open).or_else(|| self.streams.get(&object).map(|stream| stream.place))
    }

    /// 流れ `handle` が開いているか。
    ///
    /// # 契約
    /// - 後: Windows の駆動部か足した駆動部の流れなら真 @test(prop_the_registry_follows_its_model) @test(sake::guests acmuser::the_default_host_matches_windows)
    #[must_use]
    pub fn streaming(&self, handle: u32) -> bool {
        self.streams.contains_key(&handle) || self.flows.contains_key(&handle)
    }

    /// 流れ `handle` に、用意したままの頭があるか。
    ///
    /// # 契約
    /// - 後: 一つでも残っていれば真 @test(prop_the_registry_follows_its_model) @test(sake::guests acmmode::the_default_host_matches_windows) @test(prop_the_registry_follows_its_model) @test(sake::guests acmuser::the_default_host_matches_windows)
    #[must_use]
    pub fn holds_header(&self, handle: u32) -> bool {
        self.streams.get(&handle).is_some_and(|stream| !stream.prepared.is_empty()) || self.flows.get(&handle).is_some_and(OwnFlow::holds)
    }

    /// 流れ `handle` で頭 `addr` を用意したときの元と先。
    ///
    /// # 契約
    /// - 拒む: 用意していなければ `None`
    /// - 後: 用意したときの値 @test(prop_the_registry_follows_its_model) @test(sake::guests acmstream::the_default_host_matches_windows)
    #[must_use]
    pub fn prepared(&self, Head { handle, at: addr }: Head) -> Option<Buffers> {
        let built_in = self.streams.get(&handle).and_then(|stream| stream.prepared.get(&addr).copied());
        built_in.or_else(|| self.flows.get(&handle).and_then(|flow| flow.head(addr)))
    }

    /// 次に開く流れの HACMSTREAM。
    ///
    /// # 契約
    /// - 拒む: 32 ビットで表せなければ `None`
    /// - 後: まだ渡していないハンドル @test(prop_the_registry_follows_its_model) @test(sake::guests acmstream::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self) -> Option<u32>)]
    pub fn issue_stream(&mut self) -> Option<u32> {
        let handle = Object::Stream.handle(self.streamed)?;
        self.streamed = self.streamed.saturating_add(1);
        Some(handle)
    }

    /// 足した駆動部のハンドル `object` の種類。
    ///
    /// # 契約
    /// - 拒む: 足した駆動部のハンドルでなければ `None`
    /// - 後: HACMDRIVERID か HACMDRIVER か HACMSTREAM @test(prop_the_registry_follows_its_model) @test(sake::guests acmuser::the_default_host_matches_windows)
    #[must_use]
    pub fn own_subject(&self, object: u32) -> Option<Subject> {
        if self.flows.contains_key(&object) {
            return Some(Subject::Stream);
        }
        if self.opened_own.contains_key(&object) {
            return Some(Subject::Opened);
        }
        self.own_id(object).map(|_| Subject::Listed)
    }

    /// ハンドル `object` の種類と駆動部。
    ///
    /// # 契約
    /// - 拒む: 渡していないか閉じたハンドルなら `None`
    /// - 後: NULL は駆動部の無い [`Subject::All`] @test(prop_the_registry_follows_its_model) @test(sake::guests acmedge::the_default_host_matches_windows)
    #[must_use]
    pub fn subject(&self, object: u32) -> Option<(Subject, Option<Place>)> {
        if object == 0 {
            return Some((Subject::All, None));
        }
        if let Some(place) = Place::listed(object) {
            return Some((Subject::Listed, Some(place)));
        }
        if let Some(place) = self.open.get(&object) {
            return Some((Subject::Opened, Some(*place)));
        }
        self.streams.get(&object).map(|stream| (Subject::Stream, Some(stream.place)))
    }
}
