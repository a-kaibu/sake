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
///
/// 篩型で絞らない: 欄はどの値でも (並べるだけ)
const fn id(first: u32, second: u16, third: u16, rest: [u8; 8]) -> u128 {
    u128::from_le_bytes(guid(first, second, third, rest))
}

/// IID_IUnknown。
const UNKNOWN: u128 = u128::from_le_bytes(IID_IUNKNOWN);
/// IID_ID3D12DeviceConfiguration。
const DEVICE_CONFIGURATION: u128 = id(0x78DB_F87B, 0xF766, 0x422B, [0xA6, 0x1C, 0xC8, 0xC4, 0x46, 0xBD, 0xB9, 0xAD]);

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
            id(0x3444_88B7, 0x6846, 0x474B, [0xB9, 0x89, 0xF0, 0x27, 0x44, 0x82, 0x45, 0xE0]),
            id(0x5CF4_E58F, 0xF671, 0x4FF1, [0xA5, 0x42, 0x36, 0x86, 0xE3, 0xD1, 0x53, 0xD1]),
            id(0x014B_816E, 0x9EC5, 0x4A2F, [0xA8, 0x45, 0xFF, 0xBE, 0x44, 0x1C, 0xE1, 0x3A]),
            id(0x548D_6B12, 0x09FA, 0x40E0, [0x90, 0x69, 0x5D, 0xCD, 0x58, 0x9A, 0x52, 0xC9]),
            id(0x82A8_16D6, 0x5D01, 0x4157, [0x97, 0xD0, 0x49, 0x75, 0x46, 0x3F, 0xD1, 0xED]),
        ],
    },
    Face { interface: &vtables::ID3D12DEBUG1, iids: &[id(0xAFFA_A4CA, 0x63FE, 0x4D8E, [0xB8, 0xAD, 0x15, 0x90, 0x00, 0xAF, 0x43, 0x04])] },
    Face { interface: &vtables::ID3D12DEBUG2, iids: &[id(0x93A6_65C4, 0xA3B2, 0x4E5D, [0xB6, 0x92, 0xA2, 0x6A, 0xE1, 0x4E, 0x33, 0x74])] },
];

/// ID3D12Tools のポインタ。
static TOOLS: [Face; 1] = [Face { interface: &vtables::ID3D12TOOLS, iids: &[UNKNOWN, id(0x7071_E1F0, 0xE84B, 0x4B33, [0x97, 0x4F, 0x12, 0xFA, 0x49, 0xDE, 0x65, 0xC5])] }];

/// 装置が外れたときの記録の設定のポインタ。
static REMOVED: [Face; 1] = [Face {
    interface: &vtables::ID3D12DEVICEREMOVEDEXTENDEDDATASETTINGS,
    iids: &[
        UNKNOWN,
        id(0x82BC_481C, 0x6B9B, 0x4030, [0xAE, 0xDB, 0x7E, 0xE3, 0xD1, 0xDF, 0x1E, 0x63]),
        id(0xDBD5_AE51, 0x3317, 0x4F0A, [0xAD, 0xF9, 0x1D, 0x7C, 0xED, 0xCA, 0xAE, 0x0B]),
        id(0x6155_2388, 0x01AB, 0x4008, [0xA4, 0x36, 0x83, 0xDB, 0x18, 0x95, 0x66, 0xEA]),
    ],
}];

/// SDK の版の設定のポインタ。
static SDK: [Face; 1] = [Face {
    interface: &vtables::ID3D12SDKCONFIGURATION,
    iids: &[
        UNKNOWN,
        id(0xE9EB_5314, 0x33AA, 0x42B2, [0xA7, 0x18, 0xD7, 0x7F, 0x58, 0xB1, 0xF1, 0xC7]),
        id(0x8AAF_9303, 0xAD25, 0x48B9, [0x9A, 0x57, 0xD9, 0xC3, 0x7E, 0x00, 0x9D, 0x9F]),
    ],
}];

/// 装置の工場のポインタ。
static FACTORY: [Face; 2] = [
    Face { interface: &vtables::ID3D12DEVICEFACTORY, iids: &[id(0x61F3_07D3, 0xD34E, 0x4E7C, [0x83, 0x74, 0x3B, 0xA4, 0xDE, 0x23, 0xCC, 0xCB])] },
    Face { interface: &vtables::ID3D12DEVICECONFIGURATION, iids: &[UNKNOWN, DEVICE_CONFIGURATION] },
];

/// 装置のポインタ。
static DEVICE: [Face; 3] = [
    Face {
        interface: &vtables::ID3D12DEVICE,
        iids: &[
            id(0xC4FE_C28F, 0x7966, 0x4E95, [0x9F, 0x94, 0xF4, 0x31, 0xCB, 0x56, 0xC3, 0xB8]),
            id(0x1898_19F1, 0x1DB6, 0x4B57, [0xBE, 0x54, 0x18, 0x21, 0x33, 0x9B, 0x85, 0xF7]),
            id(0x77AC_CE80, 0x638E, 0x4E65, [0x88, 0x95, 0xC1, 0xF2, 0x33, 0x86, 0x86, 0x3E]),
            id(0x30BA_A41E, 0xB15B, 0x475C, [0xA0, 0xBB, 0x1A, 0xF5, 0xC5, 0xB6, 0x43, 0x28]),
            id(0x81DA_DC15, 0x2BAD, 0x4392, [0x93, 0xC5, 0x10, 0x13, 0x45, 0xC4, 0xAA, 0x98]),
            id(0xE865_DF17, 0xA9EE, 0x46F9, [0xA4, 0x63, 0x30, 0x98, 0x31, 0x5A, 0xA2, 0xE5]),
            id(0x8B4F_173B, 0x2FEA, 0x4B80, [0x8F, 0x58, 0x43, 0x07, 0x19, 0x1A, 0xB9, 0x5D]),
            id(0xC70B_221B, 0x40E4, 0x4A17, [0x89, 0xAF, 0x02, 0x5A, 0x07, 0x27, 0xA6, 0xDC]),
            id(0x5C01_4B53, 0x68A1, 0x4B9B, [0x8B, 0xD1, 0xDD, 0x60, 0x46, 0xB9, 0x35, 0x8B]),
            id(0x9218_E6BB, 0xF944, 0x4F7E, [0xA7, 0x5C, 0xB1, 0xB2, 0xC7, 0xB7, 0x01, 0xF3]),
            id(0x4C80_E962, 0xF032, 0x4F60, [0xBC, 0x9E, 0xEB, 0xC2, 0xCF, 0xA1, 0xD8, 0x3C]),
            id(0x517F_8718, 0xAA66, 0x49F9, [0xB0, 0x2B, 0xA7, 0xAB, 0x89, 0xC0, 0x60, 0x31]),
            id(0x5405_C344, 0xD457, 0x444E, [0xB4, 0xDD, 0x23, 0x66, 0xE4, 0x5A, 0xEE, 0x39]),
            id(0x5AF5_C532, 0x4C91, 0x4CD0, [0xB5, 0x41, 0x15, 0xA4, 0x05, 0x39, 0x5F, 0xC5]),
            id(0x14EE_CFFC, 0x4DF8, 0x40F7, [0xA1, 0x18, 0x5C, 0x81, 0x6F, 0x45, 0x69, 0x5E]),
            id(0x5F6E_592D, 0xD895, 0x44C2, [0x8E, 0x4A, 0x88, 0xAD, 0x49, 0x26, 0xD3, 0x23]),
        ],
    },
    Face { interface: &vtables::ID3D12DEVICE_UNKNOWN, iids: &[UNKNOWN] },
    Face { interface: &vtables::ID3D12DEVICECONFIGURATION, iids: &[DEVICE_CONFIGURATION] },
];

/// 根の署名の読み手 (古い形) のポインタ。IUnknown の照会も拒む。
static READER: [Face; 1] = [Face { interface: &vtables::ID3D12ROOTSIGNATUREDESERIALIZER, iids: &[id(0x34AB_647B, 0x3CC8, 0x46AC, [0x84, 0x1B, 0xC0, 0x96, 0x56, 0x45, 0xC0, 0x46])] }];

/// 根の署名の読み手 (版を選べる形) のポインタ。IUnknown の照会も拒む。
static VERSIONED_READER: [Face; 1] = [Face { interface: &vtables::ID3D12VERSIONEDROOTSIGNATUREDESERIALIZER, iids: &[id(0x7F91_CE67, 0x090C, 0x4BB7, [0xB7, 0x8E, 0xED, 0x8F, 0xF2, 0xE3, 0x1D, 0xA0])] }];

impl Kind {
    /// 持つポインタ (始めのものがオブジェクトの名前になる)。
    ///
    /// # 契約
    /// - 後: 一つ以上 [`FACES`] 以下 @test(sake::guests d3d12dev::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 列挙子を写すだけ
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
    ///
    /// 篩型で絞らない: IID はどの値でも (表を引くだけ)
    pub(super) fn answering(self, iid: &[u8; 16]) -> Option<usize> {
        let wanted = u128::from_le_bytes(*iid);
        self.faces().iter().position(|face| face.iids.contains(&wanted))
    }

    /// 装置 (ID3D12Device の方法に答える種類) か。
    ///
    /// # 契約
    /// - 後: [`Kind::Device`] だけ真 @test(sake::guests d3d12dev::the_default_host_matches_windows) @kani(d3d12_only_the_device_has_device_methods)
    ///
    /// 篩型で絞らない: 列挙子を分けるだけ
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
    ///
    /// 篩型で絞らない: 列挙子を写すだけ
    pub(super) const fn clears_refused(self) -> bool {
        !matches!(self, Kind::Factory)
    }

    /// NULL の出力先への照会を、IID を見ずに断る答え。
    ///
    /// # 契約
    /// - 後: 読み手は E_FAIL、他は E_POINTER。工場だけは確かめずに進む (`None`) @test(sake::guests d3d12rest::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 列挙子を写すだけ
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 区画を作る途中で止まる
///
/// 篩型で絞らない: 整数は写すだけ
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
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (書くだけ)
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 表から外した後で区画を空ける途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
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
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 表から外した後で区画を空ける途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d12>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn release(ctx: &mut Ctx<'_, '_, D3d12>, (this,): (ComObject,)) -> Result<Reply, End> {
    let (first, _) = owner(ctx, "ID3D12Object::Release", this.0)?;
    Ok(Reply::Return(drop_one(ctx, first)?))
}
