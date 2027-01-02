//! 処理の関数が借りる状態と、番地からの引き方。

use sake_core::end::Broken;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Ask, Halt};

use super::cases::D3d9Case;
use super::device::Device;
use super::object::{Kind, Private};
use super::surface::Shape;
use super::texture::Request;
use crate::common::lives::Refused;
use crate::common::table::Table;

/// オブジェクトの表とゲストのメモリを借りる状態。
pub struct Calling<'a> {
    /// オブジェクトの表。
    pub objects: &'a mut Table<Kind, Private>,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
}

/// 装置の参照を一つ取らせて、参照 1 の新しいオブジェクトを作る頼み。答えは新しいオブジェクトの番地。
pub struct NewChild {
    /// 頼んだ関数の名前。
    pub api: &'static str,
    /// 持ち主の装置。
    pub device: u32,
    /// 作る物。
    pub kind: Wanted,
}

/// 作る物。ゲストのメモリに中身を置く物は、作るときに 0 の領域を取る。
pub enum Wanted {
    /// 中身を持たないか、ホストに持つ物。
    Ready(Kind),
    /// 頂点バッファ。
    Vertices(Buffered),
    /// インデックスのバッファ。
    Indices(Buffered),
    /// 画素をゲストのメモリに置く面。
    Plain(Shape),
    /// CPU が Lock できる色の描く先の面。画素を見せる窓をゲストのメモリに取る。
    Windowed(Shape),
    /// テクスチャ。
    Textured {
        /// 求め。
        request: Request,
        /// 大きい順の段の形。
        shapes: Vec<Shape>,
    },
}

#[cfg(test)]
impl Wanted {
    /// 領域の要らない物。
    pub(crate) fn ready(self) -> Kind {
        match self {
            Wanted::Ready(kind) => kind,
            Wanted::Vertices(_) | Wanted::Indices(_) | Wanted::Plain(_) | Wanted::Windowed(_) | Wanted::Textured { .. } => panic!("領域の要る物"),
        }
    }
}

/// 領域を取る前の、バッファの形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Buffered {
    /// バイト数。
    pub length: u32,
    /// 使い道 (D3DUSAGE_*)。
    pub usage: u32,
    /// 頂点の形 (D3DFVF) かインデックスの形式 (D3DFORMAT)。
    pub form: u32,
    /// 置き場所 (D3DPOOL)。
    pub pool: u32,
}

impl Ask for NewChild {
    type Reply = u32;
}

/// 扱わない使い方で止まる。
pub(crate) fn refused(case: D3d9Case) -> Halt {
    Halt::Refused(case.into())
}

/// 数えられない訳の止まり方。
pub(crate) fn stopped(refused_by: Refused) -> Halt {
    match refused_by {
        Refused::Missing => refused(D3d9Case::NotDirect3dObject),
        Refused::Full => Halt::Exhausted(kome::Resource::Objects),
        Refused::NotPinned => Halt::Broken(Broken::State("留めていない Direct3D 9 のオブジェクト")),
        Refused::Lent => refused(D3d9Case::DcOutlivesSurface),
        Refused::Broken(why) => Halt::Broken(Broken::State(why)),
    }
}

/// `from` の `N` 語を読む。
///
/// # 契約
/// - 拒む: 読めなければ `UnreadableArgs` で止まる
/// - 後: 小さい方からのバイトの並びの語 @test(crate::d3d9::resource::tests::only_known_interfaces_are_given)
pub(crate) fn read_words<const N: usize>(guest: &mut Guest<'_>, from: Va) -> Result<[u32; N], Halt> {
    let mut words = [0; N];
    let mut at = from.get();
    for word in &mut words {
        *word = u32::from_le_bytes(guest.read(Va::new(at)).map_err(|_| refused(D3d9Case::UnreadableArgs))?);
        at = at.wrapping_add(4);
    }
    Ok(words)
}

/// 番地 `this` の物の種類。
///
/// # 契約
/// - 拒む: オブジェクトでなければ止まる
/// - 後: 表の種類 @test(crate::d3d9::query::calls::tests::only_queries_and_devices_are_taken)
pub(crate) fn kind(objects: &Table<Kind, Private>, this: u32) -> Result<&Kind, Halt> {
    objects.get(&this).map(|object| &object.kind).ok_or_else(|| refused(D3d9Case::NotDirect3dObject))
}

/// [`kind`] の書き換えられる形。
pub(crate) fn kind_mut(objects: &mut Table<Kind, Private>, this: u32) -> Result<&mut Kind, Halt> {
    objects.get_mut(&this).map(|object| &mut object.kind).ok_or_else(|| refused(D3d9Case::NotDirect3dObject))
}

/// 装置 `this`。
///
/// # 契約
/// - 拒む: 装置でなければ止まる
/// - 後: 装置の状態 @test(crate::d3d9::query::calls::tests::only_queries_and_devices_are_taken)
pub(crate) fn device(objects: &Table<Kind, Private>, this: u32) -> Result<&Device, Halt> {
    let Kind::Device(device) = kind(objects, this)? else {
        return Err(refused(D3d9Case::NotDevice));
    };
    Ok(device)
}

/// [`device`] の書き換えられる形。
///
/// # 契約
/// - 拒む: 装置でなければ止まる
/// - 後: 装置の状態 @test(crate::d3d9::query::calls::tests::only_queries_and_devices_are_taken)
pub(crate) fn device_mut(objects: &mut Table<Kind, Private>, this: u32) -> Result<&mut Device, Halt> {
    let Kind::Device(device) = kind_mut(objects, this)? else {
        return Err(refused(D3d9Case::NotDevice));
    };
    Ok(device)
}

/// `words` を小さい方からのバイトの並びで `out` へ書く。書けなければ、実機と同じアクセス違反の例外になる。
///
/// # 契約
/// - 拒む: 書けなければアクセス違反の例外
/// - 後: 書いた @test(crate::d3d9::query::calls::tests::the_device_comes_with_a_reference)
pub(crate) fn raise_words(guest: &mut Guest<'_>, out: Va, words: &[u32]) -> Result<(), Halt> {
    let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
    guest.write(out, &bytes)
}

/// [`raise_words`] で、書けない出力先を扱わない使い方にする。
///
/// # 契約
/// - 拒む: 書けなければ `UnwritableOut` で止まる
/// - 後: 書いた @test(crate::d3d9::query::calls::tests::a_query_is_made_only_when_it_can_be)
pub(crate) fn write_words(guest: &mut Guest<'_>, out: Va, words: &[u32]) -> Result<(), Halt> {
    raise_words(guest, out, words).map_err(|_| refused(D3d9Case::UnwritableOut))
}
