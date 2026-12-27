//! 入口が返す COM のオブジェクト: 種類ごとのポインタの分かれ方と、IUnknown の三つの方法。
//!
//! 一つのオブジェクトの全てのポインタは参照の数を共にする。どの IID がどのポインタを返すかは Windows 実機の
//! guest/d3d12dev.golden (opened と device) と guest/d3d12back.golden (query)。

use sake_save::Save;
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::args::ComObject;
use crate::d3d12::cases::D3d12Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::ole32::com::{IID_IUNKNOWN, Interface, S_OK, guid};

use sake_d3d12_core::root::Version;
use super::{D3d12, vtables};

/// E_NOINTERFACE。
pub(super) const E_NOINTERFACE: u32 = 0x8000_4002;
/// E_POINTER。
const E_POINTER: u32 = 0x8000_4003;
/// E_FAIL。
const E_FAIL: u32 = 0x8000_4005;
/// IID を、メモリの 16 バイトを小さい桁から読んだ一つの数にする (表を引くときに一度の比較で済む)。
///
/// # 契約
/// - 後: [`guid`] のバイトの数 @test(sake::guests d3d12dev::the_default_host_matches_windows)
const fn id(text: u128) -> u128 {
    u128::from_le_bytes(guid(text))
}

/// IID_IUnknown。
const UNKNOWN: u128 = u128::from_le_bytes(IID_IUNKNOWN);
/// IID_ID3D12DeviceConfiguration。
const DEVICE_CONFIGURATION: u128 = id(0x78DBF87B_F766_422B_A61C_C8C446BDB9AD);

/// オブジェクトのポインタの一つ。
#[derive(Debug)]
pub(super) struct Face {
    /// 仮想関数の表。
    interface: &'static Interface,
    /// このポインタを返す IID。
    iids: &'static [u128],
}

/// 一つのオブジェクトが持つポインタの数の上限。
const FACES: usize = 3;

/// 入口が返すオブジェクトの種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) enum Kind {
    /// 検査の層 (ID3D12Debug)。
    #[save(1)]
    Debug,
    /// ID3D12Tools。
    #[save(2)]
    Tools,
    /// 装置が外れたときの記録の設定。
    #[save(3)]
    Removed,
    /// SDK の版の設定。
    #[save(4)]
    Sdk,
    /// 装置の工場。
    #[save(5)]
    Factory,
    /// 装置。
    #[save(6)]
    Device,
    /// 根の署名の読み手 (古い形)。
    #[save(7)]
    Reader,
    /// 根の署名の読み手 (版を選べる形)。
    #[save(8)]
    VersionedReader,
}

/// 検査の層のポインタ。
static DEBUG: [Face; 3] = [
    Face {
        interface: &vtables::ID3D12DEBUG,
        iids: &[
            UNKNOWN,
            id(0x344488B7_6846_474B_B989_F027448245E0),
            id(0x5CF4E58F_F671_4FF1_A542_3686E3D153D1),
            id(0x014B816E_9EC5_4A2F_A845_FFBE441CE13A),
            id(0x548D6B12_09FA_40E0_9069_5DCD589A52C9),
            id(0x82A816D6_5D01_4157_97D0_4975463FD1ED),
        ],
    },
    Face { interface: &vtables::ID3D12DEBUG1, iids: &[id(0xAFFAA4CA_63FE_4D8E_B8AD_159000AF4304)] },
    Face { interface: &vtables::ID3D12DEBUG2, iids: &[id(0x93A665C4_A3B2_4E5D_B692_A26AE14E3374)] },
];

/// ID3D12Tools のポインタ。
static TOOLS: [Face; 1] = [Face { interface: &vtables::ID3D12TOOLS, iids: &[UNKNOWN, id(0x7071E1F0_E84B_4B33_974F_12FA49DE65C5)] }];

/// 装置が外れたときの記録の設定のポインタ。
static REMOVED: [Face; 1] = [Face {
    interface: &vtables::ID3D12DEVICEREMOVEDEXTENDEDDATASETTINGS,
    iids: &[
        UNKNOWN,
        id(0x82BC481C_6B9B_4030_AEDB_7EE3D1DF1E63),
        id(0xDBD5AE51_3317_4F0A_ADF9_1D7CEDCAAE0B),
        id(0x61552388_01AB_4008_A436_83DB189566EA),
    ],
}];

/// SDK の版の設定のポインタ。
static SDK: [Face; 1] = [Face {
    interface: &vtables::ID3D12SDKCONFIGURATION,
    iids: &[
        UNKNOWN,
        id(0xE9EB5314_33AA_42B2_A718_D77F58B1F1C7),
        id(0x8AAF9303_AD25_48B9_9A57_D9C37E009D9F),
    ],
}];

/// 装置の工場のポインタ。
static FACTORY: [Face; 2] = [
    Face { interface: &vtables::ID3D12DEVICEFACTORY, iids: &[id(0x61F307D3_D34E_4E7C_8374_3BA4DE23CCCB)] },
    Face { interface: &vtables::ID3D12DEVICECONFIGURATION, iids: &[UNKNOWN, DEVICE_CONFIGURATION] },
];

/// 装置のポインタ。
static DEVICE: [Face; 3] = [
    Face {
        interface: &vtables::ID3D12DEVICE,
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
    Face { interface: &vtables::ID3D12DEVICE_UNKNOWN, iids: &[UNKNOWN] },
    Face { interface: &vtables::ID3D12DEVICECONFIGURATION, iids: &[DEVICE_CONFIGURATION] },
];

/// 根の署名の読み手 (古い形) のポインタ。IUnknown の照会も拒む。
static READER: [Face; 1] = [Face { interface: &vtables::ID3D12ROOTSIGNATUREDESERIALIZER, iids: &[id(0x34AB647B_3CC8_46AC_841B_C0965645C046)] }];

/// 根の署名の読み手 (版を選べる形) のポインタ。IUnknown の照会も拒む。
static VERSIONED_READER: [Face; 1] = [Face { interface: &vtables::ID3D12VERSIONEDROOTSIGNATUREDESERIALIZER, iids: &[id(0x7F91CE67_090C_4BB7_B78E_ED8FF2E31DA0)] }];

impl Kind {
    /// 持つポインタ (始めのものがオブジェクトの名前になる)。
    ///
    /// # 契約
    /// - 後: 一つ以上 [`FACES`] 以下 @test(sake::guests d3d12dev::the_default_host_matches_windows)
    pub(super) const fn faces(self) -> &'static [Face] {
        match self {
            Kind::Debug => &DEBUG,
            Kind::Tools => &TOOLS,
            Kind::Removed => &REMOVED,
            Kind::Sdk => &SDK,
            Kind::Factory => &FACTORY,
            Kind::Device => &DEVICE,
            Kind::Reader => &READER,
            Kind::VersionedReader => &VERSIONED_READER,
        }
    }

    /// `iid` を答えるポインタの番号。
    ///
    /// # 契約
    /// - 拒む: 答えない IID なら `None`
    /// - 後: `iid` を持つ始めのポインタの番号 @test(sake::guests d3d12dev::the_default_host_matches_windows) @kani(d3d12_interfaces_answer_with_a_face)
    pub(super) fn answering(self, iid: &[u8; 16]) -> Option<usize> {
        let wanted = u128::from_le_bytes(*iid);
        self.faces().iter().position(|face| face.iids.contains(&wanted))
    }

    /// 装置 (ID3D12Device の方法に答える種類) か。
    ///
    /// # 契約
    /// - 後: [`Kind::Device`] だけ真 @test(sake::guests d3d12dev::the_default_host_matches_windows) @kani(d3d12_only_the_device_has_device_methods)
    pub(super) const fn is_device(self) -> bool {
        match self {
            Kind::Device => true,
            Kind::Debug | Kind::Tools | Kind::Removed | Kind::Sdk | Kind::Factory | Kind::Reader | Kind::VersionedReader => false,
        }
    }

    /// 答えない IID のとき、出力先に NULL を書くか (工場だけが前のまま残す)。
    ///
    /// # 契約
    /// - 後: 工場なら偽 @test(sake::guests d3d12dev::the_default_host_matches_windows)
    pub(super) const fn clears_refused(self) -> bool {
        !matches!(self, Kind::Factory)
    }

    /// NULL の出力先への照会を、IID を見ずに断る答え。
    ///
    /// # 契約
    /// - 後: 読み手は E_FAIL、他は E_POINTER。工場だけは確かめずに進む (`None`) @test(sake::guests d3d12rest::the_default_host_matches_windows)
    const fn refuses_null_out(self) -> Option<u32> {
        match self {
            Kind::Debug | Kind::Tools | Kind::Removed | Kind::Sdk | Kind::Device => Some(E_POINTER),
            Kind::Reader | Kind::VersionedReader => Some(E_FAIL),
            Kind::Factory => None,
        }
    }
}

/// 読み手の持つ記述。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) struct Described {
    /// 塊の版。
    #[save(1)]
    pub(super) own: Version,
    /// 記述を置いたヒープのブロック。
    #[save(2)]
    pub(super) block: u32,
    /// 版 1.0・1.1・1.2 の D3D12_VERSIONED_ROOT_SIGNATURE_DESC の番地。
    #[save(3)]
    pub(super) at: [u32; 3],
}

/// オブジェクト。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) struct Object {
    /// 種類。
    #[save(1)]
    pub(super) kind: Kind,
    /// ポインタの番地 ([`Kind::faces`] の順、無い所は 0)。
    #[save(2)]
    faces: [u32; FACES],
    /// 読み手の持つ記述 (他の種類は `None`)。
    #[save(3)]
    pub(super) described: Option<Described>,
    /// 外れた装置か (実験の機能の切り替えで外れる)。
    #[save(4, absent = false)]
    pub(super) removed: bool,
}

impl Object {
    /// 外れた装置にしたもの。
    pub(super) const fn reset(self) -> Object {
        Object { removed: true, ..self }
    }
}

/// 参照 1 の `kind` のオブジェクトを作る。
///
/// # 契約
/// - 拒む: 区画を取れなければ `End`
/// - 後: 新しいオブジェクトの始めのポインタの番地。全てのポインタから引ける @test(sake::guests d3d12dev::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3d12>, Kind, Option<Described>) -> Result<u32, End>)]
pub(super) fn create(ctx: &mut Ctx<'_, '_, D3d12>, kind: Kind, described: Option<Described>) -> Result<u32, End> {
    let mut faces = [0; FACES];
    for (slot, face) in faces.iter_mut().zip(kind.faces()) {
        *slot = ctx.com_object(face.interface)?;
    }
    let [first, ..] = faces;
    for at in faces {
        if at != 0 {
            ctx.dll_mut().faces.insert(at, first);
        }
    }
    ctx.dll_mut().objects.counted_insert(first, Object { kind, faces, described, removed: false });
    Ok(first)
}

/// `this` を持つオブジェクトの始めのポインタと中身。
///
/// # 契約
/// - 拒む: 生きているオブジェクトのポインタでなければ `End`
/// - 後: 覚えている中身 @test(sake::guests d3d12dev::the_default_host_matches_windows)
pub(super) fn owner(ctx: &Ctx<'_, '_, D3d12>, api: &'static str, this: u32) -> Result<(u32, Object), End> {
    let dll = ctx.dll();
    let first = *dll.faces.get(&this).ok_or(unsupported(api, D3d12Case::NotDirect3dObject))?;
    let object = dll.objects.counted_value(first).ok_or(unsupported(api, D3d12Case::NotDirect3dObject))?;
    Ok((first, object))
}

/// オブジェクト `first` の `iid` のポインタを、参照を増やして `out` に書く。
///
/// # 契約
/// - 前: `first` は生きているオブジェクトの始めのポインタで、`object` はその中身 @caller
/// - 拒む: 出力先に書けなければ access violation
/// - 後: 答える IID なら参照を一つ増やしてポインタを書き S_OK。答えなければ [`Kind::clears_refused`] の通りで E_NOINTERFACE @test(sake::guests d3d12dev::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3d12>, u32, &Object, &[u8; 16], Va) -> Result<Reply, End>)]
pub(super) fn hand(ctx: &mut Ctx<'_, '_, D3d12>, first: u32, object: &Object, iid: &[u8; 16], out: Va) -> Result<Reply, End> {
    let found = object.kind.answering(iid).and_then(|face| object.faces.get(face).copied());
    let (pointer, result) = match found {
        Some(pointer) => {
            ctx.dll_mut().objects.counted_add(first)?;
            (pointer, S_OK)
        }
        None if object.kind.clears_refused() => (0, E_NOINTERFACE),
        None => return Ok(Reply::Return(E_NOINTERFACE)),
    };
    Ok(match ctx.write_or_raise(out, &pointer.to_le_bytes())? {
        Ok(()) => Reply::Return(result),
        Err(reply) => reply,
    })
}

/// オブジェクト `first` の参照を一つ減らし、0 になれば消す。
///
/// # 契約
/// - 前: `first` は生きているオブジェクトの始めのポインタ @caller
/// - 拒む: 区画かブロックを空けられなければ `End`
/// - 後: 残りの数。0 なら全てのポインタの区画と読み手の記述を空け、最後の装置なら最後のエラーは ERROR_NOT_LOCKED、他の装置が生きているか他の種類なら最後のエラーを変えない @test(sake::guests d3d12given::the_default_host_matches_windows) @test(sake::guests d3d12back::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3d12>, u32) -> Result<u32, End>)]
pub(super) fn drop_one(ctx: &mut Ctx<'_, '_, D3d12>, first: u32) -> Result<u32, End> {
    let (left, last) = ctx.dll_mut().objects.counted_release(first)?;
    let Some(object) = last else { return Ok(left) };
    if let Some(adapter) = ctx.dll().adapter_of(first) {
        *ctx.dll_mut().device_mut(adapter) = None;
        if ctx.dll().devices().iter().all(Option::is_none) {
            ctx.set_last_error(WinError::NOT_LOCKED)?;
        }
    }
    if let Some(described) = object.described {
        ctx.heap_return(described.block, "根の署名の記述のブロック")?;
    }
    for at in object.faces {
        if at != 0 {
            ctx.dll_mut().faces.remove(&at);
            ctx.free_com_object(at)?;
        }
    }
    Ok(0)
}

/// ID3D12Object::QueryInterface — d3d12.dll のどのオブジェクトの照会も。
///
/// # 契約
/// - 拒む: オブジェクトでないポインタなら `End`。IID を読めないか出力先に書けなければ access violation
/// - 後: [`hand`] の答え。NULL の出力先は [`Kind::refuses_null_out`] の答え。最後のエラーは変えない @test(sake::guests d3d12dev::the_default_host_matches_windows) @test(sake::guests d3d12back::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3d12>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn query_interface(ctx: &mut Ctx<'_, '_, D3d12>, (this, iid, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D12Object::QueryInterface";
    let (first, object) = owner(ctx, API, this.0)?;
    if out.get() == 0
        && let Some(refused) = object.kind.refuses_null_out()
    {
        return Ok(Reply::Return(refused));
    }
    match ctx.read_or_raise::<[u8; 16]>(iid)? {
        Ok(wanted) => hand(ctx, first, &object, &wanted, out),
        Err(reply) => Ok(reply),
    }
}

/// ID3D12Object::AddRef — d3d12.dll のどのオブジェクトも。
///
/// # 契約
/// - 拒む: オブジェクトでないポインタなら `End`。数があふれれば `Limit`
/// - 後: オブジェクトの参照を一つ増やし、増やした後の数。最後のエラーは変えない @test(sake::guests d3d12dev::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3d12>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn add_ref(ctx: &mut Ctx<'_, '_, D3d12>, (this,): (ComObject,)) -> Result<Reply, End> {
    let (first, _) = owner(ctx, "ID3D12Object::AddRef", this.0)?;
    Ok(Reply::Return(ctx.dll_mut().objects.counted_add(first)?))
}

/// ID3D12Object::Release — d3d12.dll のどのオブジェクトも。
///
/// # 契約
/// - 拒む: オブジェクトでないポインタなら `End`
/// - 後: [`drop_one`] の残りと最後のエラー @test(sake::guests d3d12dev::the_default_host_matches_windows) @test(sake::guests d3d12back::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3d12>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn release(ctx: &mut Ctx<'_, '_, D3d12>, (this,): (ComObject,)) -> Result<Reply, End> {
    let (first, _) = owner(ctx, "ID3D12Object::Release", this.0)?;
    Ok(Reply::Return(drop_one(ctx, first)?))
}
