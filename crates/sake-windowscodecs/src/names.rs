//! メタデータの名前の並び (IWICMetadataQueryReader::GetEnumerator の IEnumString)。
//!
//! 全て Windows 実機 (guest/wicmeta.golden・guest/wicholds.golden・guest/wickinds.golden) で測った。
//! - 並びは読み手と同じく、デコーダーの参照を一つ持つ。Clone で作った並びは、放してもその参照を減らさない (guest/wicclear.golden)。
//! - 塊の名前は `/名前`、同じ種類の二つ目からは `/[1]名前`。値の名前は `/言葉`・`/{str=…}`・`/{ushort=…}`・`/{}`。
//! - 読めない塊に当たれば、数は書かずにその答えで止まり、そこから先へは進めない。

use sake_save::Save;
use sake_image::{Entry, Name, Place};

use super::Windowscodecs;
use super::cases::WindowscodecsCase;
use super::decoder::faulted;
use super::objects::{Halt, Object, add_ref, given, hand_out, object, object_mut, query_interface, release, retain, settled, write};
use super::reader::{Source, Stir, asked, placed, stirred};
use sake_windowscodecs_core::refusal::Refusal;
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Dll, api, unsupported};
use sake::win::args::{ComObject, DataLength, Number};
use sake::win::ctx::Ctx;
use sake::win::ole32::com::{Interface, S_FALSE, Slot, guid};

/// IID_IEnumString。
pub(super) const IID_STRINGS: [u8; 16] = guid(0x0000_0101, 0, 0, [0xC0, 0, 0, 0, 0, 0, 0, 0x46]);

/// IEnumString。並びは objidl.h の宣言の順。
pub static IENUMSTRING: Interface = Interface {
    module: Dll::Windowscodecs,
    name: "IEnumString",
    slots: &[
        Slot::Api(api!(Windowscodecs, "IWICUnknown::QueryInterface", query_interface)),
        Slot::Api(api!(Windowscodecs, "IWICUnknown::AddRef", add_ref)),
        Slot::Api(api!(Windowscodecs, "IWICUnknown::Release", release)),
        Slot::Api(api!(Windowscodecs, "IEnumString::Next", next)),
        Slot::Api(api!(Windowscodecs, "IEnumString::Skip", skip_names)),
        Slot::Api(api!(Windowscodecs, "IEnumString::Reset", reset)),
        Slot::Api(api!(Windowscodecs, "IEnumString::Clone", clone_names)),
    ],
};

/// 名前の並びの途中。
#[derive(Clone, Debug, Save)]
pub(crate) struct Listing {
    /// 出どころ。
    #[save(1)]
    pub(super) source: Source,
    /// 次の名前の番目。
    #[save(2)]
    pub(super) at: usize,
    /// Clone で作った写しか。写しは出どころの参照を一つ増やしたまま、放しても減らさない。
    #[save(3)]
    pub(super) copied: bool,
}

/// 並びの一つの名前 (一文字が一バイト)。
#[derive(Clone, Debug, PartialEq, Eq)]
enum Spelled {
    /// 名前。
    Name(Vec<u8>),
    /// 並びの終わり。
    End,
    /// 読めない塊の答え。
    Refused(Refusal),
}

impl Listing {
    /// 次の名前。
    ///
    /// # 契約
    /// - 拒む: 測っていない塊なら `None`
    /// - 後: 番目の名前 @test(sake::guests wickinds::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番目はどの値でも (終わりを答える)
    fn spelled(&self) -> Option<Spelled> {
        let meta = &self.source.meta;
        if self.source.place == Place::Whole {
            return match meta.entries.get(self.at) {
                None => Some(Spelled::End),
                Some(Entry::Unmeasured) => None,
                Some(Entry::Broken(fault)) => Some(Spelled::Refused(faulted(*fault))),
                Some(Entry::Block(block)) => {
                    let before = meta.entries.get(..self.at).unwrap_or(&[]);
                    let same = before.iter().filter(|entry| matches!(entry, Entry::Block(other) if other.kind == block.kind)).count();
                    let name = block.kind.name();
                    Some(Spelled::Name(if same == 0 { format!("/{name}") } else { format!("/[{same}]{name}") }.into_bytes()))
                }
            };
        }
        let Some(item) = meta.block(self.source.place).and_then(|block| block.items.get(self.at)) else { return Some(Spelled::End) };
        Some(Spelled::Name(match &item.name {
            Name::Word(word) => format!("/{word}").into_bytes(),
            Name::Text(key) => [b"/{str=", key.as_slice(), b"}"].concat(),
            Name::Number(number) => format!("/{{ushort={number}}}").into_bytes(),
            Name::Nothing => b"/{}".to_vec(),
        }))
    }
}

/// `this` の名前の並び。
///
/// # 契約
/// - 拒む: 並びのポインタでなければ `NotWicObject` で止まる
/// - 後: 並びの写し @test(sake::guests wicmeta::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地はどの値でも (拒む)
fn listing_at(ctx: &Ctx<'_, '_, Windowscodecs>, api: &'static str, this: u32) -> Result<Listing, End> {
    if let Object::Names(listing) = object(ctx, api, this)? { Ok(listing.clone()) } else { Err(unsupported(api, WindowscodecsCase::NotWicObject)) }
}

/// `this` の並びの番目を `at` にする。
///
/// # 契約
/// - 拒む: 並びのポインタでなければ `NotWicObject` で止まる
/// - 後: 次の名前は `at` 番目 @test(sake::guests wicmeta::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (拒む)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, u32, usize) -> Result<(), End>)]
fn moved(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, this: u32, at: usize) -> Result<(), End> {
    let Object::Names(listing) = object_mut(ctx, api, this)? else { return Err(unsupported(api, WindowscodecsCase::NotWicObject)) };
    listing.at = at;
    Ok(())
}

/// IEnumString::Next。
///
/// # 契約
/// - 拒む: 並びでない物と、名前を測っていない塊なら `End`。書けなければ access violation
/// - 後: 名前の出力先の NULL は数に 0 を書いて E_INVALIDARG。出力先を全て NULL にしてから、名前を新しいブロックに置いて数を書く。一つでもあれば (頼んだ数が 0 でも) S_OK、一つも無ければ S_FALSE @test(sake::guests wicmeta::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, Number, Va, Va)) -> Result<Reply, End>)]
fn next(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, wanted, out, count): (ComObject, Number, Va, Va)) -> Result<Reply, End> {
    match listed(ctx, this.0, wanted.0, out, count) {
        Ok(0) if wanted.0 != 0 => Ok(Reply::Return(S_FALSE)),
        listed => settled(listed.map(|_| ())),
    }
}

/// [`next`] の中身。並べた数を返す。
///
/// # 契約
/// - 拒む: [`next`] の拒むもの。読めない塊はその答え
/// - 後: 並べた名前の数 @test(sake::guests wicmeta::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, u32, u32, Va, Va) -> Result<u32, Halt>)]
fn listed(ctx: &mut Ctx<'_, '_, Windowscodecs>, this: u32, wanted: u32, out: Va, count: Va) -> Result<u32, Halt> {
    const API: &str = "IEnumString::Next";
    let mut listing = listing_at(ctx, API, this)?;
    if out.get() == 0 {
        if count.get() != 0 {
            write(ctx, count, &[0; 4])?;
        }
        return Err(Refusal::InvalidArgument.into());
    }
    for at in 0..wanted {
        write(ctx, Va::new(out.get().wrapping_add(at.wrapping_mul(4))), &[0; 4])?;
    }
    let mut done = 0_u32;
    while done < wanted {
        let source = listing.source.clone();
        let spelled = listing.spelled();
        let mut stir = Stir { listing: true, ..Stir::default() };
        let mut refused = None;
        if source.place == Place::Whole {
            stir.reached = Some(source.meta.entries.len().min(listing.at.saturating_add(1)));
        } else if !asked(ctx, API, &source)?.opened.contains(&source.place) {
            stir.opened.push(source.place);
            if source.meta.block(source.place).is_some_and(|block| block.broken) {
                refused = Some(Refusal::InvalidArgument);
            }
        }
        stirred(ctx, API, &source, stir)?;
        let name = match spelled {
            None => return Err(unsupported(API, WindowscodecsCase::Metadata).into()),
            Some(Spelled::End) if refused.is_none() => break,
            Some(Spelled::Refused(refusal)) => return cut(done, refusal),
            Some(Spelled::End | Spelled::Name(_)) if let Some(refusal) = refused => return cut(done, refusal),
            Some(Spelled::End) => break,
            Some(Spelled::Name(name)) => name,
        };
        // 1252 の表によらず、一バイトを同じ値の一文字にする (0x80 は € でない、guest/wicwide.golden)。
        let bytes: Vec<u8> = name.iter().chain([&0]).flat_map(|byte| [*byte, 0]).collect();
        let addr = placed(ctx, &bytes)?;
        write(ctx, Va::new(out.get().wrapping_add(done.wrapping_mul(4))), &addr.to_le_bytes())?;
        listing.at = listing.at.saturating_add(1);
        moved(ctx, API, this, listing.at)?;
        done = done.saturating_add(1);
    }
    if count.get() != 0 {
        write(ctx, count, &done.to_le_bytes())?;
    }
    Ok(done)
}

/// 読めない塊で止まった並べ方の答え。
///
/// # 契約
/// - 拒む: いつも。初めの名前なら `refusal`、前に並べた名前があれば測っていないので `Metadata` で止まる
/// - 後: 成功しない @test(sake::guests wicmeta::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも
fn cut(done: u32, refusal: Refusal) -> Result<u32, Halt> {
    Err(if done == 0 { refusal.into() } else { unsupported("IEnumString::Next", WindowscodecsCase::Metadata).into() })
}

/// IEnumString::Skip。
///
/// # 契約
/// - 拒む: 並びでない物と、並びの終わりを越える数 (Windows は落ちる) と、まだ読んでいない塊を飛ばす数なら `End`
/// - 後: 数だけ飛ばして S_OK @test(sake::guests wicmeta::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 番目を変えるために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, DataLength)) -> Result<Reply, End>)]
fn skip_names(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, count): (ComObject, DataLength)) -> Result<Reply, End> {
    const API: &str = "IEnumString::Skip";
    let listing = listing_at(ctx, API, this.0)?;
    let source = &listing.source;
    let to = usize::try_from(count.0).ok().and_then(|count| listing.at.checked_add(count)).ok_or(unsupported(API, WindowscodecsCase::SkippedPast))?;
    let len = match source.meta.block(source.place) {
        Some(block) => block.items.len(),
        None => source.meta.entries.len(),
    };
    if to > len {
        return Err(unsupported(API, WindowscodecsCase::SkippedPast));
    }
    let asked = asked(ctx, API, source)?;
    let read = if source.place == Place::Whole { asked.reached >= to } else { asked.opened.contains(&source.place) };
    if count.0 != 0 && !read {
        return Err(unsupported(API, WindowscodecsCase::Metadata));
    }
    moved(ctx, API, this.0, to)?;
    settled(Ok(()))
}

/// IEnumString::Reset。
///
/// # 契約
/// - 拒む: 並びでなければ `End`
/// - 後: 次の名前は初めの名前。S_OK @test(sake::guests wicmeta::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 番目を変えるために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject,)) -> Result<Reply, End>)]
fn reset(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this,): (ComObject,)) -> Result<Reply, End> {
    moved(ctx, "IEnumString::Reset", this.0, 0)?;
    settled(Ok(()))
}

/// IEnumString::Clone。
///
/// # 契約
/// - 拒む: 並びでなければ `End`。書けなければ access violation
/// - 後: 出力先の NULL は E_INVALIDARG。同じ番目に居る、参照 1 の新しい並びを書いて S_OK。増やした出どころの参照は、写しを放しても減らない @test(sake::guests wicmeta::the_default_host_matches_windows) @test(sake::guests wicclear::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 物を作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, Va)) -> Result<Reply, End>)]
fn clone_names(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IEnumString::Clone";
    let listing = listing_at(ctx, API, this.0)?;
    settled(given(out).and_then(|()| {
        retain(ctx, API, listing.source.owner)?;
        hand_out(ctx, Object::Names(Listing { copied: true, ..listing }), out)
    }))
}
