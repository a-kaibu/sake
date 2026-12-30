//! 資源を作る方法 (CreateBuffer・CreateTexture1D・2D・3D と、D3D10 の形)。説明の確かめ方は [`crate::describe`] と [`crate::ten`]。
//!
//! DYNAMIC と STAGING の資源の中身はゲストのメモリに置くので、殻に区画を頼んでから初めの中身を書く。他の資源の中身はホストが持つ。

use sake_raster::shading::contents::Contents;
use sake_save::Save;
use sake_winapi::args::ComObject;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use super::{Creating, S_FALSE, S_OK, declined};
use crate::address::Table;
use crate::cases::D3d11CoreCase;
use crate::copy::lines;
use crate::describe::Refused;
use crate::faces::Face;
use crate::lives::{Id, Objects};
use crate::object::Kind;
use crate::object::binding::{Rows, gather};
use crate::object::child::Child;
use crate::object::lookup::{device, missing};
use crate::object::making::{Making, Which};
use crate::object::parts::Memory;
use crate::resource::{Resource, Usage};

mod checks;
use checks::{buffer_of, buffer10_of, linear_of, linear10_of, plane_of, plane10_of, plane1_of, volume_of, volume10_of, volume1_of};

/// 資源を作るための頼み。
#[derive(Debug)]
pub enum Building {
    /// ゲストから写せる、この長さの区画を取る。答えは番地で、取れなければ 0。
    Reserve(u32),
    /// 作った資源の面を見せる。答えは面の番地。
    Show(Making),
}

impl Ask for Building {
    type Reply = u32;
}

/// 頼みの後で続ける所。引数は頼みの前と同じものを読み直す。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Stage {
    /// 区画を頼んだ。
    Reserved,
    /// 面を頼んだ。
    Shown,
}

/// 続き。引数の語を持つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Next {
    stage: Stage,
    device: u32,
    desc: u32,
    data: u32,
    out: u32,
}
/// 資源を作る方法の引数。装置・説明・初めの中身・出力先。
type Args = (ComObject, Va, Va, Va);
/// 一歩。
type Built = Result<Step<Building, Next>, Halt>;
/// 説明を読んで確かめる関数。
type Check = fn(&Objects<Kind>, &mut Guest<'_>, ComObject, Va) -> Result<Result<Resource<()>, Refused>, Halt>;

/// 作る資源の確かめ方と見せる面。
#[derive(Clone, Copy)]
struct Wanted {
    check: Check,
    seen: Face,
}

/// 説明の確かめを終えた、作る資源。
struct Planned {
    /// 持ち主の装置。
    device: Id,
    /// 中身を持つ前の資源。
    resource: Resource<()>,
    /// 番ごとの初めの中身。
    contents: Option<Vec<Vec<u8>>>,
}

/// 初めの中身 (D3D11_SUBRESOURCE_DATA の並び) を読む。番のどれかのデータが NULL なら `None`。
fn initial(guest: &mut Guest<'_>, resource: &Resource<()>, data: Va) -> Result<Option<Vec<Vec<u8>>>, Halt> {
    let bad = || Halt::Refused(D3d11CoreCase::BadPointer.into());
    let mut parts = Vec::new();
    for sub in 0..resource.subs() {
        let entry = Table { base: data.get(), stride: 12 }.at(sub).ok_or_else(bad)?;
        let [memory, row, slice]: [u32; 3] = guest.words(Va::new(entry))?;
        if memory == 0 {
            return Ok(None);
        }
        let part = resource.part(sub).ok_or_else(bad)?;
        let rows = Rows { at: Va::new(memory), row: sake_winapi::args::DataLength(row), slice: sake_winapi::args::DataLength(slice) };
        parts.push(gather(guest, resource.unit, part.level.size, rows)?);
    }
    Ok(Some(parts))
}

/// 引数を確かめる。作らないなら答えを持つ一歩を `Err` で返す。
fn plan(creating: &mut Creating<'_>, wanted: Wanted, (this, desc, data, out): Args) -> Result<Result<Planned, Built>, Halt> {
    let mut guest = creating.guest.reborrow();
    let checked = (wanted.check)(creating.objects, &mut guest, this, desc)?;
    let (device, _) = device(creating.objects, this.0)?;
    let resource = match checked {
        Ok(resource) => resource,
        Err(refused) => return Ok(Err(declined(guest, out, refused))),
    };
    let contents = if data.get() == 0 { None } else { Some(initial(&mut guest, &resource, data)?) };
    if contents == Some(None) || (contents.is_none() && resource.usage == Usage::Immutable) || (contents.is_some() && resource.samples > 1) {
        return Ok(Err(declined(guest, out, Refused::Bad)));
    }
    if out.get() == 0 {
        return Ok(Err(Ok(Step::Done(Answer::new(S_FALSE)))));
    }
    Ok(Ok(Planned { device, resource, contents: contents.flatten() }))
}

/// 初めの中身の番ごとの行を、資源の中身の中の位置と並べて `put` に渡す。
fn spread(resource: &Resource<()>, contents: Option<&[Vec<u8>]>, mut put: impl FnMut(u32, &[u8]) -> Result<(), Halt>) -> Result<(), Halt> {
    let Some(contents) = contents else { return Ok(()) };
    for (sub, rows) in (0..).zip(contents) {
        let part = resource.part(sub).ok_or_else(|| Halt::Refused(D3d11CoreCase::BadPointer.into()))?;
        let (starts, len) = lines(resource.unit, part, ([0; 3], part.level.size)).ok_or_else(|| missing("資源の範囲の位置"))?;
        let len = usize::try_from(len).map_err(|_| missing("資源の行の長さ"))?;
        for (start, row) in starts.into_iter().zip(rows.chunks(len.max(1))) {
            put(start, row)?;
        }
    }
    Ok(())
}

/// ホストが中身を持つ資源。長さは確かめ済み。
fn hosted(resource: Resource<()>, contents: Option<&[Vec<u8>]>, len: u32) -> Result<Resource<Memory>, Halt> {
    let mut all = vec![0; usize::try_from(len).map_err(|_| missing("資源の中身の長さ"))?];
    spread(&resource, contents, |start, row| {
        let place = crate::address::Window { offset: start, len: row.len() }.of_mut(&mut all);
        place.ok_or_else(|| missing("資源の中身の外を触った"))?.copy_from_slice(row);
        Ok(())
    })?;
    Ok(resource.holding(Memory::Host(Contents::of(all))))
}

/// 引数の語を持つ続き。
const fn kept(stage: Stage, (this, desc, data, out): Args) -> Next {
    Next { stage, device: this.0, desc: desc.get(), data: data.get(), out: out.get() }
}

/// 装置 `device` の子の、新しい資源。
pub(super) fn child_of(device: Id, resource: Resource<Memory>) -> Which {
    Which::New { kind: Box::new(Kind::Child(Child::Resource(Box::new(resource)))), parents: vec![device], held: Vec::new() }
}

/// 資源 `resource` を装置 `device` の子にして、面 `seen` を頼む一歩。
fn show(device: Id, resource: Resource<Memory>, seen: Face, args: Args) -> Built {
    let which = child_of(device, resource);
    let then = if seen == Face::Main { None } else { Some(seen) };
    Ok(Step::Ask(Building::Show(Making { which, face: Face::Main, then }), kept(Stage::Shown, args)))
}

/// 資源を作り始める。
fn begin(mut creating: Creating<'_>, wanted: Wanted, args: Args) -> Built {
    let planned = match plan(&mut creating, wanted, args)? {
        Ok(planned) => planned,
        Err(done) => return done,
    };
    let (.., out) = args;
    let Some(len) = planned.resource.allocation() else { return declined(creating.guest, out, Refused::TooBig) };
    if matches!(planned.resource.usage, Usage::Dynamic | Usage::Staging) {
        return Ok(Step::Ask(Building::Reserve(len), kept(Stage::Reserved, args)));
    }
    let resource = hosted(planned.resource, planned.contents.as_deref(), len)?;
    show(planned.device, resource, wanted.seen, args)
}

/// 頼みの答え `reply` で続ける。
fn went_on(mut creating: Creating<'_>, wanted: Wanted, Next { stage, device, desc, data, out }: Next, reply: u32) -> Built {
    let args = (ComObject(device), Va::new(desc), Va::new(data), Va::new(out));
    let (.., out) = args;
    if stage == Stage::Shown {
        creating.guest.write(out, &reply.to_le_bytes())?;
        return Ok(Step::Done(Answer::new(S_OK)));
    }
    if reply == 0 {
        return declined(creating.guest, out, Refused::TooBig);
    }
    let planned = match plan(&mut creating, wanted, args)? {
        Ok(planned) => planned,
        Err(done) => return done,
    };
    spread(&planned.resource, planned.contents.as_deref(), |start, row| {
        let at = Table { base: reply, stride: 1 }.at(start).ok_or_else(|| missing("資源の中身の位置"))?;
        creating.guest.write(Va::new(at), row)
    })?;
    show(planned.device, planned.resource.holding(Memory::Guest(Va::new(reply))), wanted.seen, args)
}

/// 資源を一つ作る方法の操作。
macro_rules! resources {
    ($($(#[$doc:meta])* $name:ident = $check:ident, $seen:ident;)*) => {$(
        $(#[$doc])*
        pub struct $name;

        impl Operation for $name {
            type Args = Args;
            type State<'a> = Creating<'a>;
            type Ask = Building;
            type Next = Next;

            fn start(creating: Creating<'_>, args: Self::Args) -> Built {
                begin(creating, Wanted { check: $check, seen: Face::$seen }, args)
            }

            fn resume(creating: Creating<'_>, next: Next, reply: u32) -> Built {
                went_on(creating, Wanted { check: $check, seen: Face::$seen }, next, reply)
            }
        }
    )*};
}

resources! {
    /// ID3D11Device::CreateBuffer。
    ///
    /// # 契約
    /// - 拒む: 装置でない、測っていない旗、読み書きできない番地
    /// - 後: 受ける説明なら参照 1 のバッファで S_OK、誤った説明か NULL の説明は E_INVALIDARG で NULL @test(sake_d3d11_core::object::creating::tests::a_buffer_is_made_with_its_first_bytes) @test(sake::guests d3d11make::the_default_host_matches_windows)
    CreateBuffer = buffer_of, Main;
    /// ID3D11Device::CreateTexture1D。
    ///
    /// # 契約
    /// - 拒む: 装置でない、測っていない旗・形、読み書きできない番地
    /// - 後: 受ける説明なら参照 1 のテクスチャで S_OK、誤った説明は E_INVALIDARG で NULL @test(sake_d3d11_core::object::creating::tests::a_wrong_description_is_declined) @test(sake::guests d3d11lines::the_default_host_matches_windows)
    CreateTexture1D = linear_of, Main;
    /// ID3D11Device::CreateTexture2D。
    ///
    /// # 契約
    /// - 拒む: 装置でない、測っていない旗・形・寸法、読み書きできない番地
    /// - 後: 受ける説明なら参照 1 のテクスチャで S_OK、誤った説明は E_INVALIDARG で NULL @test(sake_d3d11_core::object::creating::tests::a_wrong_description_is_declined) @test(sake::guests d3d11make::the_default_host_matches_windows)
    CreateTexture2D = plane_of, Main;
    /// ID3D11Device::CreateTexture3D。
    ///
    /// # 契約
    /// - 拒む: 装置でない、測っていない旗・形、読み書きできない番地
    /// - 後: 受ける説明なら参照 1 のテクスチャで S_OK、誤った説明は E_INVALIDARG で NULL @test(sake_d3d11_core::object::creating::tests::a_wrong_description_is_declined) @test(sake::guests d3d11make::the_default_host_matches_windows)
    CreateTexture3D = volume_of, Main;
    /// ID3D11Device3::CreateTexture2D1。
    ///
    /// # 契約
    /// - 拒む: 装置でない、測っていない旗・形・寸法、読み書きできない番地
    /// - 後: 受ける説明なら参照 1 のテクスチャで S_OK、誤った説明は E_INVALIDARG で NULL @test(sake_d3d11_core::object::creating::tests::a_wrong_description_is_declined) @test(sake::guests d3d11planes::the_default_host_matches_windows)
    CreateTexture2D1 = plane1_of, Main;
    /// ID3D11Device3::CreateTexture3D1。
    ///
    /// # 契約
    /// - 拒む: 装置でない、測っていない旗・形・寸法、読み書きできない番地
    /// - 後: 受ける説明なら参照 1 のテクスチャで S_OK、誤った説明は E_INVALIDARG で NULL @test(sake_d3d11_core::object::creating::tests::a_wrong_description_is_declined) @test(sake::guests d3d11planes::the_default_host_matches_windows)
    CreateTexture3D1 = volume1_of, Main;
    /// ID3D10Device1::CreateBuffer。
    ///
    /// # 契約
    /// - 拒む: 装置でない、測っていない段・組、読み書きできない番地
    /// - 後: 受ける説明なら ID3D10Buffer の面で S_OK @test(sake_d3d11_core::object::creating::tests::a_wrong_description_is_declined) @test(sake::guests d3d10res::the_default_host_matches_windows)
    CreateBuffer10 = buffer10_of, D3d10Buffer;
    /// ID3D10Device1::CreateTexture1D。
    ///
    /// # 契約
    /// - 拒む: 装置でない、測っていない段・組、読み書きできない番地
    /// - 後: 受ける説明なら ID3D10Texture1D の面で S_OK @test(sake_d3d11_core::object::creating::tests::a_wrong_description_is_declined) @test(sake::guests d3d10res::the_default_host_matches_windows)
    CreateTexture1D10 = linear10_of, D3d10Line;
    /// ID3D10Device1::CreateTexture2D。
    ///
    /// # 契約
    /// - 拒む: 装置でない、測っていない段・組、読み書きできない番地
    /// - 後: 受ける説明なら ID3D10Texture2D の面で S_OK @test(sake_d3d11_core::object::creating::tests::a_wrong_description_is_declined) @test(sake::guests d3d10res::the_default_host_matches_windows)
    CreateTexture2D10 = plane10_of, D3d10Plane;
    /// ID3D10Device1::CreateTexture3D。
    ///
    /// # 契約
    /// - 拒む: 装置でない、測っていない段・組、読み書きできない番地
    /// - 後: 受ける説明なら ID3D10Texture3D の面で S_OK @test(sake_d3d11_core::object::creating::tests::a_wrong_description_is_declined) @test(sake::guests d3d10res::the_default_host_matches_windows)
    CreateTexture3D10 = volume10_of, D3d10Volume;
}
