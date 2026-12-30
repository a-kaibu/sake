//! オブジェクトの種類ごとの、ポインタの分かれ方。
//!
//! どの IID がどのポインタを返すかは Windows 実機の guest/d3d12dev.golden (opened と device) と guest/d3d12back.golden (query)。

use sake_num::guid;
use sake_save::Save;

use crate::calls::{E_FAIL, E_POINTER};

/// IID を、メモリの 16 バイトを小さい桁から読んだ一つの数にする (表を引くときに一度の比較で済む)。
///
/// # 契約
/// - 後: [`guid`] のバイトの数 @test(sake::guests d3d12dev::the_default_host_matches_windows)
const fn id(text: u128) -> u128 {
    u128::from_le_bytes(guid(text))
}

/// IID_IUnknown。
pub(super) const UNKNOWN: u128 = id(0x00000000_0000_0000_C000_000000000046);
/// IID_ID3D12DeviceConfiguration。
const DEVICE_CONFIGURATION: u128 = id(0x78DBF87B_F766_422B_A61C_C8C446BDB9AD);

/// ポインタの持つ仮想関数の表。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Face {
    /// ID3D12Debug6 と古い版。
    Debug,
    /// ID3D12Debug1。
    Debug1,
    /// ID3D12Debug2。
    Debug2,
    /// ID3D12Tools。
    Tools,
    /// ID3D12DeviceRemovedExtendedDataSettings2 と古い版。
    Removed,
    /// ID3D12SDKConfiguration1 と古い版。
    Sdk,
    /// ID3D12DeviceFactory。
    Factory,
    /// ID3D12DeviceConfiguration。
    Configuration,
    /// 装置の IUnknown。
    DeviceUnknown,
    /// ID3D12Device14 と古い版。
    Device,
    /// ID3D12RootSignatureDeserializer。
    Reader,
    /// ID3D12VersionedRootSignatureDeserializer。
    VersionedReader,
}

/// オブジェクトのポインタの一つ。
#[derive(Debug)]
pub struct Pointer {
    /// 仮想関数の表。
    pub face: Face,
    /// このポインタを返す IID。
    iids: &'static [u128],
}

/// 根の署名の読み手の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Edition {
    /// 版 1.0 の記述だけを返す古い形。
    Plain,
    /// 版を選べる形。
    Versioned,
}

/// 自分の状態を持たないオブジェクトの種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Plain {
    /// 検査の層 (ID3D12Debug)。
    Debug,
    /// ID3D12Tools。
    Tools,
    /// 装置が外れたときの記録の設定。
    Removed,
    /// SDK の版の設定。
    Sdk,
    /// 装置の工場。
    Factory,
}

/// 入口が返すオブジェクトの種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// 自分の状態を持たないもの。
    Plain(Plain),
    /// 装置。
    Device,
    /// 根の署名の読み手。
    Reader(Edition),
}

/// 検査の層のポインタ。
static DEBUG: [Pointer; 3] = [
    Pointer {
        face: Face::Debug,
        iids: &[
            UNKNOWN,
            id(0x344488B7_6846_474B_B989_F027448245E0),
            id(0x5CF4E58F_F671_4FF1_A542_3686E3D153D1),
            id(0x014B816E_9EC5_4A2F_A845_FFBE441CE13A),
            id(0x548D6B12_09FA_40E0_9069_5DCD589A52C9),
            id(0x82A816D6_5D01_4157_97D0_4975463FD1ED),
        ],
    },
    Pointer { face: Face::Debug1, iids: &[id(0xAFFAA4CA_63FE_4D8E_B8AD_159000AF4304)] },
    Pointer { face: Face::Debug2, iids: &[id(0x93A665C4_A3B2_4E5D_B692_A26AE14E3374)] },
];

/// ID3D12Tools のポインタ。
static TOOLS: [Pointer; 1] = [Pointer { face: Face::Tools, iids: &[UNKNOWN, id(0x7071E1F0_E84B_4B33_974F_12FA49DE65C5)] }];

/// 装置が外れたときの記録の設定のポインタ。
static REMOVED: [Pointer; 1] = [Pointer {
    face: Face::Removed,
    iids: &[
        UNKNOWN,
        id(0x82BC481C_6B9B_4030_AEDB_7EE3D1DF1E63),
        id(0xDBD5AE51_3317_4F0A_ADF9_1D7CEDCAAE0B),
        id(0x61552388_01AB_4008_A436_83DB189566EA),
    ],
}];

/// SDK の版の設定のポインタ。
static SDK: [Pointer; 1] = [Pointer {
    face: Face::Sdk,
    iids: &[
        UNKNOWN,
        id(0xE9EB5314_33AA_42B2_A718_D77F58B1F1C7),
        id(0x8AAF9303_AD25_48B9_9A57_D9C37E009D9F),
    ],
}];

/// 装置の工場のポインタ。
static FACTORY: [Pointer; 2] = [
    Pointer { face: Face::Factory, iids: &[id(0x61F307D3_D34E_4E7C_8374_3BA4DE23CCCB)] },
    Pointer { face: Face::Configuration, iids: &[UNKNOWN, DEVICE_CONFIGURATION] },
];

/// 装置のポインタ。
static DEVICE: [Pointer; 3] = [
    Pointer {
        face: Face::Device,
        iids: &[
            id(0xC4FEC28F_7966_4E95_9F94_F431CB56C3B8),
            id(0x189819F1_1DB6_4B57_BE54_1821339B85F7),
            id(0x77ACCE80_638E_4E65_8895_C1F23386863E),
            id(0x30BAA41E_B15B_475C_A0BB_1AF5C5B64328),
            id(0x81DADC15_2BAD_4392_93C5_101345C4AA98),
            id(0xE865DF17_A9EE_46F9_A463_3098315AA2E5),
            id(0x8B4F173B_2FEA_4B80_8F58_4307191AB95D),
            id(0xC70B221B_40E4_4A17_89AF_025A0727A6DC),
            id(0x5C014B53_68A1_4B9B_8BD1_DD6046B9358B),
            id(0x9218E6BB_F944_4F7E_A75C_B1B2C7B701F3),
            id(0x4C80E962_F032_4F60_BC9E_EBC2CFA1D83C),
            id(0x517F8718_AA66_49F9_B02B_A7AB89C06031),
            id(0x5405C344_D457_444E_B4DD_2366E45AEE39),
            id(0x5AF5C532_4C91_4CD0_B541_15A405395FC5),
            id(0x14EECFFC_4DF8_40F7_A118_5C816F45695E),
            id(0x5F6E592D_D895_44C2_8E4A_88AD4926D323),
        ],
    },
    Pointer { face: Face::DeviceUnknown, iids: &[UNKNOWN] },
    Pointer { face: Face::Configuration, iids: &[DEVICE_CONFIGURATION] },
];

/// 根の署名の読み手 (古い形) のポインタ。IUnknown の照会も拒む。
static READER: [Pointer; 1] = [Pointer { face: Face::Reader, iids: &[id(0x34AB647B_3CC8_46AC_841B_C0965645C046)] }];

/// 根の署名の読み手 (版を選べる形) のポインタ。IUnknown の照会も拒む。
static VERSIONED_READER: [Pointer; 1] = [Pointer { face: Face::VersionedReader, iids: &[id(0x7F91CE67_090C_4BB7_B78E_ED8FF2E31DA0)] }];

impl Kind {
    /// 持つポインタ (始めのものがオブジェクトの名前になる)。
    #[must_use]
    pub const fn faces(self) -> &'static [Pointer] {
        match self {
            Self::Plain(Plain::Debug) => &DEBUG,
            Self::Plain(Plain::Tools) => &TOOLS,
            Self::Plain(Plain::Removed) => &REMOVED,
            Self::Plain(Plain::Sdk) => &SDK,
            Self::Plain(Plain::Factory) => &FACTORY,
            Self::Device => &DEVICE,
            Self::Reader(Edition::Plain) => &READER,
            Self::Reader(Edition::Versioned) => &VERSIONED_READER,
        }
    }

    /// `iid` を答えるポインタの番号。
    ///
    /// # 契約
    /// - 拒む: 答えない IID なら `None`
    /// - 後: `iid` を持つ始めのポインタの番号 @test(sake::guests d3d12dev::the_default_host_matches_windows) @kani(d3d12_interfaces_answer_with_a_face)
    #[must_use]
    pub fn answering(self, iid: &[u8; 16]) -> Option<usize> {
        let wanted = u128::from_le_bytes(*iid);
        self.faces().iter().position(|pointer| pointer.iids.contains(&wanted))
    }

    /// 答えない IID のとき、出力先に NULL を書くか (工場だけが前のまま残す)。
    ///
    /// # 契約
    /// - 後: 工場なら偽 @test(sake::guests d3d12dev::the_default_host_matches_windows)
    pub(crate) const fn clears_refused(self) -> bool {
        !matches!(self, Self::Plain(Plain::Factory))
    }

    /// NULL の出力先への照会を、IID を見ずに断る答え。
    ///
    /// # 契約
    /// - 後: 読み手は E_FAIL、他は E_POINTER。工場だけは確かめずに進む (`None`) @test(sake::guests d3d12rest::the_default_host_matches_windows)
    pub(crate) const fn refuses_null_out(self) -> Option<u32> {
        match self {
            Self::Plain(Plain::Debug | Plain::Tools | Plain::Removed | Plain::Sdk) | Self::Device => Some(E_POINTER),
            Self::Reader(_) => Some(E_FAIL),
            Self::Plain(Plain::Factory) => None,
        }
    }
}

/// D3D12GetInterface のクラスと、作るオブジェクト。
static CLASSES: [([u8; 16], Plain); 5] = [
    (guid(0xF2352AEB_DD84_49FE_B97B_A9DCFDCC1B4F), Plain::Debug),
    (guid(0xE38216B1_3C8C_4833_AA09_0A06B65D96C8), Plain::Tools),
    (guid(0x4A75BBC4_9FF4_4AD8_9F18_ABAE84DC5FF2), Plain::Removed),
    (guid(0x7CDA6ACA_A03E_49C8_9458_0334D20E07CE), Plain::Sdk),
    (guid(0x114863BF_C386_4AEE_B39D_8F0BBB062955), Plain::Factory),
];

/// クラス `class` が作るオブジェクトの種類。
///
/// # 契約
/// - 拒む: 知らないクラスなら `None`
/// - 後: 五つのクラスの一つの種類 @test(sake::guests d3d12dev::the_default_host_matches_windows) @kani(d3d12_classes_make_their_kinds)
pub(crate) fn class_kind(class: &[u8; 16]) -> Option<Plain> {
    for (id, kind) in &CLASSES {
        if id == class {
            return Some(*kind);
        }
    }
    None
}

/// D3D12GetDebugInterface が `wanted` のために作るオブジェクトの種類。
///
/// # 契約
/// - 後: 検査の層・道具・外れたときの記録の設定の順で、`wanted` を答える始めの種類。どれも答えなければ検査の層 @test(sake::guests d3d12dev::the_default_host_matches_windows) @kani(d3d12_debug_kinds_answer)
pub(crate) fn debug_kind(wanted: &[u8; 16]) -> Plain {
    for kind in [Plain::Debug, Plain::Tools, Plain::Removed] {
        if Kind::Plain(kind).answering(wanted).is_some() {
            return kind;
        }
    }
    Plain::Debug
}
