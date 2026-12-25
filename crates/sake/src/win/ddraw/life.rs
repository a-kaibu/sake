//! DirectDraw の本体とそのインターフェイスの寿命。
//!
//! 実機 (guest/ddhold.golden・guest/d3d7twice.golden): IDirectDraw7・IDirectDraw・IDirectDraw2・IDirectDraw4 は一つの本体に一つずつで、
//! 参照の数は別々に数える。IDirect3D7 は IDirectDraw7 と数を分け合う。IDirectDraw7 と IDirectDraw4 から作った面・色表・クリッパは
//! 作ったインターフェイスの参照を一つ持ち、IDirectDraw・IDirectDraw2 から作ったものと DuplicateSurface の写しは持たない。

use kome::Resource;

use crate::end::End;
use crate::win::api::unsupported;
use crate::win::cases::DdrawCase;
use crate::win::ctx::Ctx;
use crate::win::ole32::com::Interface;
use crate::win::state;

use super::api::{device, device_mut, drop_ref, kind, retain, retained, set_refs};
use super::vtables::{IDIRECTDRAW, IDIRECTDRAW2, IDIRECTDRAW4};
use super::{Ddraw, Device, Kind, Rasterizer};

/// 一つのオブジェクト。作れるのはこのモジュールの [`alone`] と [`make`] だけで、本体から作ったものが本体を生かす形を必ず決める。
#[derive(Debug)]
pub(crate) struct Object {
    /// 参照の数。IDirect3D7 の参照は本体の数で数える。
    pub(crate) refs: u32,
    /// 種類と状態。
    pub(crate) kind: Kind,
    /// プロセスで作った順の番号 (同じ番地に後から作ったオブジェクトと見分ける。[`super::query::Listed`])。
    pub(crate) serial: u64,
    /// 本体のどのインターフェイスを生かしているか。本体から作っていないものは `None`。
    hold: Option<Hold>,
}

impl Object {
    /// 表から外したオブジェクトの、種類と、生かしていた本体。
    ///
    /// # 契約
    /// - 後: 種類と状態、本体の生かし方 (本体から作っていないものは `None`) @test(sake::guests ddhold::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: オブジェクトはどの値でも (分けるだけ)
    #[flux_rs::spec(fn(Self) -> (Kind, Option<Hold>))]
    pub(super) fn into_parts(self) -> (Kind, Option<Hold>) {
        (self.kind, self.hold)
    }
}

/// 本体から作ったものが、本体を生かす形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Hold {
    /// インターフェイスの参照を持つ。
    Refs {
        /// 参照を持つ先 (本体か IDirectDraw4)。
        object: u32,
        /// 参照の数。
        count: u32,
    },
    /// 参照を持たない。本体は生きている数だけを覚える。
    Loose {
        /// 本体。
        body: u32,
    },
}

/// ものを作る方法を呼ばれた、本体のインターフェイス。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Maker {
    /// 本体。
    pub(super) body: u32,
    /// 作ったものの本体の生かし方。
    pub(super) hold: Hold,
}

/// 方法を呼ばれたインターフェイス `this` が作るものの、本体とその生かし方。
///
/// # 契約
/// - 拒む: 本体のインターフェイスでなければ `End`
/// - 後: IDirectDraw7 と IDirectDraw4 なら自らの参照を一つ、IDirect3D7 なら本体の参照を一つ持つ。IDirectDraw と IDirectDraw2 なら持たない @test(sake::guests ddhold::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Ddraw, &str, u32) -> Result<Maker, End>)]
pub(super) fn maker(ddraw: &Ddraw, api: &'static str, this: u32) -> Result<Maker, End> {
    match kind(ddraw, api, this)? {
        Kind::Device(_) => Ok(Maker { body: this, hold: Hold::Refs { object: this, count: 1 } }),
        Kind::D3d7 { device } => Ok(Maker { body: *device, hold: Hold::Refs { object: *device, count: 1 } }),
        Kind::LegacyVersioned { device, version: Version::Fourth } => Ok(Maker { body: *device, hold: Hold::Refs { object: this, count: 1 } }),
        Kind::LegacyVersioned { device, version: Version::First | Version::Second } => Ok(loose(*device)),
        Kind::Surface(_) | Kind::Palette(_) | Kind::Clipper(_) | Kind::Device7(_) | Kind::VertexBuffer7(_) => Err(unsupported(api, DdrawCase::OtherDirectDrawKind)),
    }
}

/// 本体 `body` の参照を持たないもの (DuplicateSurface の写しなど) の、本体とその生かし方。
///
/// # 契約
/// - 後: 本体の参照を持たない @kani(ddraw_copies_hold_nothing) @test(sake::guests ddhold::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地はどの値でも (写すだけ)
#[flux_rs::spec(fn(u32) -> Maker)]
pub(super) const fn loose(body: u32) -> Maker {
    Maker { body, hold: Hold::Loose { body } }
}

/// 描く仕組み `rasterizer` の装置が持つ本体の参照の数。
///
/// # 契約
/// - 後: RGB Emulation は 6、HAL と T&L HAL は 7 @test(sake::guests ddhold::the_default_host_matches_windows) @kani(ddraw_device_holds)
///
/// 篩型で絞らない: 二つの値だけを返す (証明 ddraw_device_holds が値そのものを確かめる)
#[flux_rs::spec(fn(Rasterizer) -> u32)]
pub(super) const fn device_holds(rasterizer: Rasterizer) -> u32 {
    match rasterizer {
        Rasterizer::Rgb => 6,
        Rasterizer::Hal | Rasterizer::Tnl => 7,
    }
}

/// 本体 `body` の描画の装置の、本体とその生かし方。
///
/// # 契約
/// - 後: 装置は本体の参照を [`device_holds`] の数だけ持つ @test(sake::guests ddhold::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地はどの値でも (写すだけ)
#[flux_rs::spec(fn(u32, Rasterizer) -> Maker)]
pub(super) const fn rendering(body: u32, rasterizer: Rasterizer) -> Maker {
    Maker { body, hold: Hold::Refs { object: body, count: device_holds(rasterizer) } }
}

/// 参照を数える先のオブジェクト。IDirect3D7 は本体、他は自ら。
///
/// # 契約
/// - 後: IDirect3D7 ならその本体、他 (オブジェクトでない番地も) は `this` @test(sake::guests d3d7twice::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Ddraw, u32) -> u32)]
pub(super) fn counted(ddraw: &Ddraw, this: u32) -> u32 {
    match ddraw.objects.get(&this).map(|object| &object.kind) {
        Some(Kind::D3d7 { device }) => *device,
        _ => this,
    }
}

/// 新しい COM の区画を作り、オブジェクトとして覚える。
///
/// # 契約
/// - 拒む: COM の区画を作れなければ `End` (尽きれば `Limit`)
/// - 後: `interface` の区画を作り、参照 1 の `kind` のオブジェクトとして、作った順の番号と本体の生かし方 `hold` を付けて覚え、その番地を返す @test(sake::guests ddobj::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 区画を作る途中で止まる。オブジェクトは覚えない
/// - 順序: 区画を作ってからオブジェクトを覚える
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &Interface, Kind, Option<Hold>) -> Result<u32, End>)]
fn new_object(ctx: &mut Ctx<'_, '_, Ddraw>, interface: &'static Interface, kind: Kind, hold: Option<Hold>) -> Result<u32, End> {
    let addr = ctx.com_object(interface)?;
    let ddraw = ctx.dll_mut();
    let serial = ddraw.made;
    ddraw.made = serial.saturating_add(1);
    ddraw.objects.insert(addr, Object { refs: 1, kind, serial, hold });
    Ok(addr)
}

/// どの本体も生かさないオブジェクトを作る: 本体そのもの、本体と寿命を共にするインターフェイス、DLL の関数で作るクリッパ。
///
/// # 契約
/// - 拒む: COM の区画を作れなければ `End` (尽きれば `Limit`)
/// - 後: 参照 1 の `kind` のオブジェクトを作り、その番地を返す @test(sake::guests ddobj::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 区画を作る途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &Interface, Kind) -> Result<u32, End>)]
pub(super) fn alone(ctx: &mut Ctx<'_, '_, Ddraw>, interface: &'static Interface, kind: Kind) -> Result<u32, End> {
    new_object(ctx, interface, kind, None)
}

/// 本体 `body` の、参照を持たない生きているものの数を一つ増やす。
///
/// # 契約
/// - 拒む: 本体でなければ `End`、数があふれれば `Limit(Objects)`
/// - 後: 数が一つ増える @test(sake::guests ddhold::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &str, u32) -> Result<(), End>)]
fn count_loose(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, body: u32) -> Result<(), End> {
    let device = device_mut(ctx.dll_mut(), api, body)?;
    device.loose = device.loose.checked_add(1).ok_or(End::Limit(Resource::Objects))?;
    Ok(())
}

/// `maker` からオブジェクトを作り、本体を生かす。
///
/// # 契約
/// - 拒む: COM の区画が尽きるか、参照か生きている数があふれれば `Limit(Objects)`
/// - 後: 参照 1 のオブジェクトを作り、`maker` の決める参照を足す (持たないものは本体の生きている数を一つ増やす) @test(sake::guests ddhold::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 区画を作った後で数があふれて止まる
/// - 順序: 区画を作ってから本体の参照を増やす
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &str, Maker, &Interface, Kind) -> Result<u32, End>)]
pub(super) fn make(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, maker: Maker, interface: &'static Interface, kind: Kind) -> Result<u32, End> {
    let addr = new_object(ctx, interface, kind, Some(maker.hold))?;
    match maker.hold {
        Hold::Refs { object, count } => {
            let refs = retained(ctx.dll(), api, object, count)?;
            set_refs(ctx.dll_mut(), object, refs);
        }
        Hold::Loose { body } => count_loose(ctx, api, body)?,
    }
    Ok(addr)
}

/// 壊れたオブジェクトが生かしていた本体を手放す。
///
/// # 契約
/// - 拒む: 参照か生きている数が足りなければ `End` (内部の不変条件の違反)。最後の参照で本体を壊すときは [`settle`] に従う
/// - 後: `hold` の参照を返すか、生きている数を一つ減らし、尽きた本体を壊す @test(sake::guests ddhold::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を返す途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &str, Hold) -> Result<(), End>)]
pub(super) fn let_go(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, hold: Hold) -> Result<(), End> {
    match hold {
        Hold::Refs { object, count } => {
            for _ in 0..count {
                drop_ref(ctx, object)?;
            }
            Ok(())
        }
        Hold::Loose { body } => {
            let device = device_mut(ctx.dll_mut(), api, body)?;
            device.loose = device.loose.checked_sub(1).ok_or(state("本体の参照を持たないものの数"))?;
            settle(ctx, api, body)
        }
    }
}

/// どのインターフェイスの参照も尽きた本体を壊す。
///
/// # 契約
/// - 拒む: 本体の参照を持たない面・色表・クリッパが残るまま全てのインターフェイスが尽きれば `Unsupported`
/// - 後: IDirectDraw7 の参照が 0 で、他の版のインターフェイスも無ければ、本体と IDirect3D7 を壊して区画を返す。他は何もしない @test(sake::guests ddhold::the_default_host_matches_windows) @test(sake::guests ddlegacy::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 本体を外した後で区画を返せずに止まる
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &str, u32) -> Result<(), End>)]
pub(super) fn settle(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, body: u32) -> Result<(), End> {
    let refs = ctx.dll().objects.get(&body).ok_or(state("DirectDraw の本体が無い"))?.refs;
    let Device { older, loose, d3d, .. } = device(ctx.dll(), api, body)?;
    if refs > 0 || !older.is_empty() {
        return Ok(());
    }
    if *loose > 0 {
        return Err(unsupported(api, DdrawCase::ReleaseWithLiveChildren));
    }
    for gone in [*d3d, Some(body)].into_iter().flatten() {
        ctx.dll_mut().objects.remove(&gone);
        ctx.free_com_object(gone)?;
    }
    Ok(())
}

/// 本体の、7 より古い版のインターフェイス。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Version {
    /// IDirectDraw。
    First,
    /// IDirectDraw2。
    Second,
    /// IDirectDraw4。
    Fourth,
}

/// 本体に一つずつある、7 より古い版のインターフェイスのオブジェクト。
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Older {
    /// IDirectDraw。
    first: Option<u32>,
    /// IDirectDraw2。
    second: Option<u32>,
    /// IDirectDraw4。
    fourth: Option<u32>,
}

impl Older {
    /// どの版のインターフェイスも無いか。
    ///
    /// # 契約
    /// - 後: 三つの欄が全て空なら真 @kani(ddraw_older_faces_are_apart)
    ///
    /// 篩型で絞らない: 欄はどの値でも (見るだけ)
    #[flux_rs::spec(fn(&Self) -> bool)]
    pub(super) const fn is_empty(&self) -> bool {
        self.first.is_none() && self.second.is_none() && self.fourth.is_none()
    }

    /// 版 `version` の欄。
    ///
    /// # 契約
    /// - 拒む: なし
    /// - 後: 版の欄 (書き換えられる形) @kani(ddraw_older_faces_are_apart) @test(sake::guests ddhold::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 欄はどの値でも (選ぶだけ)
    #[flux_rs::spec(fn(&mut Older, Version) -> &mut Option<u32>)]
    pub(super) const fn of(&mut self, version: Version) -> &mut Option<u32> {
        match version {
            Version::First => &mut self.first,
            Version::Second => &mut self.second,
            Version::Fourth => &mut self.fourth,
        }
    }
}

/// 本体 `body` の版 `version` のインターフェイスを渡す。初めてなら作り、二度目からは同じものの参照を増やす。
///
/// # 契約
/// - 拒む: 本体でなければ `End`。区画が尽きるか参照の数があふれれば `Limit`
/// - 後: 版ごとに一つのオブジェクトの番地。初めてなら参照 1 で作り、次からは参照を一つ増やす @test(sake::guests ddhold::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 区画を作った後で止まる
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &str, u32, Version) -> Result<u32, End>)]
pub(super) fn older_face(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, body: u32, version: Version) -> Result<u32, End> {
    if let Some(known) = *device_mut(ctx.dll_mut(), api, body)?.older.of(version) {
        retain(ctx, api, known)?;
        return Ok(known);
    }
    let interface = match version {
        Version::First => &IDIRECTDRAW,
        Version::Second => &IDIRECTDRAW2,
        Version::Fourth => &IDIRECTDRAW4,
    };
    let addr = alone(ctx, interface, Kind::LegacyVersioned { device: body, version })?;
    *device_mut(ctx.dll_mut(), api, body)?.older.of(version) = Some(addr);
    Ok(addr)
}
