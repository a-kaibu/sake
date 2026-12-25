//! 装置の作成と方法の規則。ゲストのオブジェクトに何を聞くか、頼みをどう断るか、定まった値。
//!
//! 規則は Windows 実機の出力 (guest/d3d12dev.golden・d3d12given.golden・d3d12rest.golden) で確かめる。

use sake_save::Save;
use sake_num::guid;

/// 実験の機能のうち、WARP で入れられるただ一つのもの (D3D12TiledResourceTier4)。
const TILED_RESOURCE_TIER_4: [u8; 16] = guid(0xC9C4_725F, 0xA81A, 0x4F56, [0x8C, 0x5B, 0xC5, 0x10, 0x39, 0xD6, 0x94, 0xFB]);
/// IID_IDXGIAdapter。
const DXGI_ADAPTER: [u8; 16] = guid(0x2411_E7E1, 0x12AC, 0x4CCF, [0xBD, 0x14, 0x97, 0x98, 0xE8, 0x53, 0x4D, 0xC0]);
/// IID_IDXCoreAdapter。
const DXCORE_ADAPTER: [u8; 16] = guid(0xF0DB_4C7F, 0xFE5A, 0x42A2, [0xBD, 0x62, 0xF2, 0xA6, 0xCF, 0x6F, 0xC8, 0x3E]);
/// 公開の見出しに無いインターフェイスの IID。DXGI のアダプターは答えない。
const PRIVATE_ADAPTER: [u8; 16] = guid(0x23FD_BE30, 0x0292, 0x491B, [0x89, 0xF2, 0xAE, 0xEC, 0xFC, 0xFA, 0x11, 0xC6]);
/// 頼まれた水準の届き方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reach {
    /// 作れる。
    Reached,
    /// 水準だが WARP の届かないもの。
    Beyond,
    /// 装置の水準でない番号。
    Unknown,
}

/// D3D_FEATURE_LEVEL の水準 `level` を最低として、装置を作れるか。
///
/// # 契約
/// - 後: 11_0・11_1・12_0・12_1 と、計算だけの 1_0_GENERIC・1_0_CORE は作れる。12_2 は届かない。他は水準でない @test(sake::guests d3d12dev::the_default_host_matches_windows) @kani(d3d12_levels_are_the_six)
///
/// 篩型で絞らない: ゲストの渡す番号はどの値でも
#[must_use]
pub const fn reach(level: u32) -> Reach {
    match level {
        0xB000 | 0xB100 | 0xC000 | 0xC100 | 0x1000 | 0x100 => Reach::Reached,
        0xC200 => Reach::Beyond,
        _ => Reach::Unknown,
    }
}

/// 渡されたアダプターへの問い合わせの、今呼んでいるもの。`first` と `second` は参照を一つずつ預かっているポインタ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Step<A> {
    /// IDXGIAdapter の照会。
    #[save(1)]
    Adapter,
    /// IDXCoreAdapter の照会。始めの照会が断られていれば `first` は `None`。
    #[save(2)]
    Core {
        #[save(1)]
        /// 最初に得たポインター (アダプター自身の写し)。
        first: Option<u32>,
    },
    /// [`PRIVATE_ADAPTER`] の照会。
    #[save(3)]
    Private {
        #[save(1)]
        /// 最初に得たポインター (アダプター自身の写し)。
        first: u32,
    },
    /// 二度目の IDXGIAdapter の照会。
    #[save(4)]
    Again {
        #[save(1)]
        /// 最初に得たポインター (アダプター自身の写し)。
        first: u32,
    },
    /// GetDesc。
    #[save(5)]
    Describe {
        #[save(1)]
        /// 最初に得たポインター (アダプター自身の写し)。
        first: u32,
        #[save(2)]
        /// 2 つ目に得た IDXGIAdapter のポインター。
        second: u32,
    },
    /// 二度目の照会の参照を返す。
    #[save(6)]
    DropSecond {
        #[save(1)]
        /// 最初に得たポインター (アダプター自身の写し)。
        first: u32,
        #[save(2)]
        /// 2 つ目に得た IDXGIAdapter のポインター。
        second: u32,
        #[save(3)]
        /// 説明の指すアダプター。説明が失敗していれば `None`。
        found: Option<A>,
    },
    /// 始めの照会の参照を返す。
    #[save(7)]
    DropFirst {
        #[save(1)]
        /// 最初に得たポインター (アダプター自身の写し)。
        first: u32,
        #[save(2)]
        /// 説明の指すアダプター。説明が失敗していれば `None`。
        found: Option<A>,
    },
}

/// 呼ぶ方法。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    /// IUnknown::QueryInterface。
    Query(&'static [u8; 16]),
    /// IUnknown::Release。
    Release,
    /// IDXGIAdapter::GetDesc。
    Describe,
}

/// 方法の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub enum Answer<A> {
    /// 照会が答えたポインタ。
    Pointer(u32),
    /// 説明の LUID。
    Described(Option<A>),
    /// 失敗の HRESULT。
    Failed,
    /// Release が戻った。
    Released,
}

/// 答えの後にすること。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Next<A> {
    /// 次を呼ぶ。
    Call(Step<A>),
    /// DXGI のアダプターではなかった。
    NotAdapter,
    /// 聞き終えた。説明の指すアダプター。説明が失敗していれば `None`。
    Found(Option<A>),
    /// Windows で測っていない答え方。
    Unmeasured,
}

impl<A: Copy> Step<A> {
    /// 渡されたアダプター `adapter` への、呼ぶオブジェクトと方法。
    ///
    /// # 契約
    /// - 後: 照会は渡されたもの、説明と返却は照会が答えたものに頼む @test(sake::guests d3d12given::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番地はどの値でも (写すだけ)
    #[must_use]
    pub const fn call(self, adapter: u32) -> (u32, Method) {
        match self {
            Step::Adapter | Step::Again { .. } => (adapter, Method::Query(&DXGI_ADAPTER)),
            Step::Core { .. } => (adapter, Method::Query(&DXCORE_ADAPTER)),
            Step::Private { .. } => (adapter, Method::Query(&PRIVATE_ADAPTER)),
            Step::Describe { second, .. } => (second, Method::Describe),
            Step::DropSecond { second, .. } => (second, Method::Release),
            Step::DropFirst { first, .. } => (first, Method::Release),
        }
    }

    /// `answer` を受けた後にすること。
    ///
    /// # 契約
    /// - 後: 聞き終えたときと断ったとき、照会が答えた参照は一つずつ返してある @test(sake::guests d3d12given::the_default_host_matches_windows) @kani(d3d12_adapter_references_are_given_back)
    ///
    /// 篩型で絞らない: 答えはゲストの書いたオブジェクトのもので、どの値でも
    #[must_use]
    pub const fn next(self, answer: Answer<A>) -> Next<A> {
        match (self, answer) {
            (Step::Adapter, Answer::Pointer(first)) => Next::Call(Step::Core { first: Some(first) }),
            (Step::Adapter, Answer::Failed) => Next::Call(Step::Core { first: None }),
            (Step::Core { first: Some(first) }, Answer::Failed) => Next::Call(Step::Private { first }),
            (Step::Core { first: None }, Answer::Failed) => Next::NotAdapter,
            (Step::Private { first }, Answer::Failed) => Next::Call(Step::Again { first }),
            (Step::Again { first }, Answer::Pointer(second)) => Next::Call(Step::Describe { first, second }),
            (Step::Describe { first, second }, Answer::Described(found)) => Next::Call(Step::DropSecond { first, second, found }),
            (Step::Describe { first, second }, Answer::Failed) => Next::Call(Step::DropSecond { first, second, found: None }),
            (Step::DropSecond { first, found, .. }, Answer::Released) => Next::Call(Step::DropFirst { first, found }),
            (Step::DropFirst { found, .. }, Answer::Released) => Next::Found(found),
            (Step::Adapter | Step::Core { .. } | Step::Private { .. } | Step::Again { .. } | Step::Describe { .. } | Step::DropSecond { .. } | Step::DropFirst { .. }, _) => Next::Unmeasured,
        }
    }
}

/// 生きている装置か水準のために、アダプターの装置を作らず返しもしない理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Closed {
    /// アダプターの生きている装置が外れている。
    Reset,
    /// WARP の届かない水準。
    Beyond,
}

/// 水準 `level` の頼みを、生きている装置が外れているか (`removed`) と合わせて断る理由。
///
/// # 契約
/// - 後: 外れた装置があれば水準によらず [`Closed::Reset`]、他は届かない水準だけ [`Closed::Beyond`] @test(sake::guests d3d12rest::the_default_host_matches_windows)
///
/// 篩型で絞らない: ゲストの渡す番号はどの値でも
#[must_use]
pub const fn closed(removed: bool, level: u32) -> Option<Closed> {
    if removed {
        return Some(Closed::Reset);
    }
    match reach(level) {
        Reach::Reached => None,
        Reach::Beyond | Reach::Unknown => Some(Closed::Beyond),
    }
}

/// 種類 `kind` (D3D12_DESCRIPTOR_HEAP_TYPE) の記述子の間隔。
///
/// # 契約
/// - 後: 資源とサンプラーは 64、描画先は 16、奥行きは 4、知らない種類は 0 @test(sake::guests d3d12dev::the_default_host_matches_windows) @kani(d3d12_increments_are_the_four)
///
/// 篩型で絞らない: ゲストの渡す番号はどの値でも
#[must_use]
pub const fn increment(kind: u32) -> u32 {
    match kind {
        0 | 1 => 64,
        2 => 16,
        3 => 4,
        _ => 0,
    }
}

/// 実験の機能 `feature` を WARP で入れられるか。
///
/// # 契約
/// - 後: D3D12TiledResourceTier4 だけ真 @test(sake::guests d3d12dev::the_default_host_matches_windows) @kani(d3d12_one_feature_is_enableable)
///
/// 篩型で絞らない: IID はどの値でも (比べるだけ)
#[must_use]
pub fn enableable(feature: &[u8; 16]) -> bool {
    *feature == TILED_RESOURCE_TIER_4
}

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;
