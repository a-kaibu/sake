//! VARIANT を空にする・写す関数 (oleaut32 の `VariantInit`・`VariantClear`・`VariantCopy`・`VariantCopyInd`)。
//!
//! 全て Windows 実機 (guest/varhold.golden) で測った。
//! - VariantClear は、持っているもの (BSTR・オブジェクト・SAFEARRAY) を放して種類の語だけを 0 にする。参照の先には触れない。
//! - VariantCopy は、元の種類を確かめてから行き先を空にし、写す。数・参照・オブジェクトは 16 バイト全て、BSTR と配列は種類と番地だけを書く。
//!   NULL の BSTR は長さ 0 の BSTR になる。
//! - VariantCopyInd は、参照なら行き先を空にしてから参照の先を写す。書くのは種類と、値の幅だけ。
//! - 種類でなければ DISP_E_BADVARTYPE、参照の先になれない種類は E_INVALIDARG。

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::api::{Api, api, unsupported};
use crate::win::cases::Oleaut32Case;
use crate::win::ctx::Ctx;
use crate::win::oleaut32::Oleaut32;

use super::answer::{DISP_E_ARRAYISLOCKED, DISP_E_BADVARTYPE, E_INVALIDARG, S_OK, Stop, after, bytes_at, failed, put, settled, word_at};
use super::bstr;
use super::safearray::{copy, release};
use super::work::{Op, Errand, start};

pub(super) mod change;
mod kind;

use self::kind::{BYREF, Held, Target, class_id, held, target};

/// VARIANT の関数。
pub static APIS: [Api; 4] = [
    api!(Oleaut32, "VariantClear", variant_clear),
    api!(Oleaut32, "VariantCopy", variant_copy),
    api!(Oleaut32, "VariantCopyInd", variant_copy_ind),
    api!(Oleaut32, "VariantInit", variant_init),
];

/// VARIANT の大きさ。
const SIZE: u32 = 16;
/// 中身の位置。
const DATA: u32 = 8;
/// VT_RECORD の参照。
const RECORD_REFERENCE: u16 = BYREF | 0x24;

/// 参照の種類と、指す番地。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Reference {
    kind: u16,
    at: u32,
    /// レコードの IRecordInfo。
    info: u32,
}

/// ゲストの VARIANT。
#[derive(Debug, Clone, Copy)]
struct Stored {
    kind: u16,
    /// 中身の二語。
    data: [u32; 2],
    /// 全体の 16 バイト。
    words: [u32; 4],
}

impl Stored {
    /// 番地 `at` の VARIANT。
    ///
    /// # 契約
    /// - 拒む: 触れられなければ access violation の答え、kome の失敗なら `End`
    /// - 後: 種類と中身 @test(sake::guests varhold::the_default_host_matches_windows)
    /// - 変える: ctx
    /// - 失敗: 変えうる ctx — 読むために借りるだけで何も変えない
    ///
    /// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読むだけ)
    #[flux_rs::spec(fn(&mut Ctx<Oleaut32>, u32) -> Result<Stored, Stop>)]
    fn read(ctx: &mut Ctx<'_, '_, Oleaut32>, at: u32) -> Result<Stored, Stop> {
        let words = ctx.read_or_raise::<[u32; 4]>(Va::new(at))?.map_err(Stop::Answer)?;
        let [first, _, low, high] = words;
        let [a, b, ..] = first.to_le_bytes();
        Ok(Stored { kind: u16::from_le_bytes([a, b]), data: [low, high], words })
    }

    /// 中身を指す参照。
    ///
    /// # 契約
    /// - 後: 種類と、中身の二語
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[flux_rs::spec(fn(Self) -> Reference)]
    const fn reference(self) -> Reference {
        let [at, info] = self.data;
        Reference { kind: self.kind, at, info }
    }
}

/// 番地 `at` の VARIANT を空にする手順を積む。`quiet` なら、空にできない VARIANT を断らずに残す。
///
/// # 契約
/// - 拒む: 種類でなければ DISP_E_BADVARTYPE、錠のかかった配列なら DISP_E_ARRAYISLOCKED の答え。IRecordInfo のあるレコードと VT_CLSID は `Unsupported`、kome の失敗なら `End`
/// - 後: 持っているものを放してから種類を 0 にする @test(sake::guests varhold::the_default_host_matches_windows) @test(sake::guests saown::the_default_host_matches_windows)
/// - 変える: ctx, work
/// - 失敗: 変えうる ctx, work — 手順を積む途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, &mut Errand, u32, bool) -> Result<(), Stop>)]
pub(super) fn clear(ctx: &mut Ctx<'_, '_, Oleaut32>, work: &mut Errand, at: u32, quiet: bool) -> Result<(), Stop> {
    let value = Stored::read(ctx, at)?;
    if class_id(value.kind) {
        return Err(unsupported(work.api(), Oleaut32Case::VariantClassId).into());
    }
    let [low, info] = value.data;
    let emptied = Op::Kind { at, kind: 0 };
    let Some(held) = held(value.kind) else { return refused(quiet, DISP_E_BADVARTYPE) };
    match held {
        Held::Plain => work.next(&[emptied]),
        Held::Text => work.next(&[Op::FreeText(low), emptied]),
        Held::Object => work.next(&[Op::Release(low), emptied]),
        Held::Array => {
            if release::locked(ctx, low)? {
                return refused(quiet, DISP_E_ARRAYISLOCKED);
            }
            work.next(&[emptied]);
            release::destroy(ctx, work, low, true)?;
        }
        Held::Record => {
            if info != 0 {
                return Err(unsupported(work.api(), Oleaut32Case::RecordVariant).into());
            }
            work.next(&[emptied]);
        }
    }
    Ok(())
}

/// どこにも書かなかった VARIANT の四語の持つものを放す手順を積む。
///
/// # 契約
/// - 拒む: 触れられなければ access violation の答え、kome の失敗なら `End`
/// - 後: 文字列とオブジェクトとバイトの配列を放す @test(sake::guests varflag::the_default_host_matches_windows)
/// - 変える: ctx, work
/// - 失敗: 変えうる ctx, work — 手順を積む途中で止まる
///
/// 篩型で絞らない: 語はどの値でも (種類で分けるだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, &mut Errand, [u32; 4]) -> Result<(), Stop>)]
pub(super) fn release(ctx: &mut Ctx<'_, '_, Oleaut32>, work: &mut Errand, [kind, _, low, _]: [u32; 4]) -> Result<(), Stop> {
    let [a, b, ..] = kind.to_le_bytes();
    match held(u16::from_le_bytes([a, b])) {
        Some(Held::Text) => work.next(&[Op::FreeText(low)]),
        Some(Held::Object) => work.next(&[Op::Release(low)]),
        Some(Held::Array) => release::destroy(ctx, work, low, true)?,
        Some(Held::Plain | Held::Record) | None => {}
    }
    Ok(())
}

/// 空にできない VARIANT の扱い。`quiet` なら断らない。
///
/// # 契約
/// - 拒む: `quiet` でなければ `code` の答え
/// - 後: `quiet` なら何もせずに進む @test(sake::guests saown::the_default_host_matches_windows)
///
/// 篩型で絞らない: 値はどの値でも (返すだけ)
#[flux_rs::spec(fn(bool, u32) -> Result<(), Stop>)]
const fn refused(quiet: bool, code: u32) -> Result<(), Stop> {
    if quiet { Ok(()) } else { Err(failed(code)) }
}

/// 番地 `from` の VARIANT を、番地 `to` の VARIANT へ写す手順を積む。
///
/// # 契約
/// - 拒む: 元が種類でなければ DISP_E_BADVARTYPE の答え (行き先に触れない)、[`clear`] と [`place`] の拒むもの、kome の失敗なら `End`
/// - 後: 同じ番地なら何もしない。他は行き先を空にしてから写す @test(sake::guests varhold::the_default_host_matches_windows)
/// - 変える: ctx, work
/// - 失敗: 変えうる ctx, work — 読むために借りるだけで何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, &mut Errand, u32, u32) -> Result<(), Stop>)]
pub(super) fn assign(ctx: &mut Ctx<'_, '_, Oleaut32>, work: &mut Errand, to: u32, from: u32) -> Result<(), Stop> {
    if held(Stored::read(ctx, from)?.kind).is_none() {
        return Err(failed(DISP_E_BADVARTYPE));
    }
    if to != from {
        work.next(&[Op::Clear { at: to, quiet: false }, Op::Place { to, from }]);
    }
    Ok(())
}

/// 番地 `to` の空の VARIANT へ、種類 `kind` と中身の始めの `bytes` を書く。
///
/// # 契約
/// - 拒む: 触れられなければ access violation の答え、kome の失敗なら `End`
/// - 後: 予約の語と、`bytes` の後ろの中身は元のまま @test(sake::guests varhold::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地と種類はどの値でも (書くだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, u32, u16, &[u8]) -> Result<(), Stop>)]
fn store(ctx: &mut Ctx<'_, '_, Oleaut32>, to: u32, kind: u16, bytes: &[u8]) -> Result<(), Stop> {
    put(ctx, after(to, DATA), bytes)?;
    put(ctx, Va::new(to), &kind.to_le_bytes())
}

/// 番地 `to` の空の VARIANT へ、番地 `from` の VARIANT を写す手順を積む。
///
/// # 契約
/// - 拒む: 種類でなければ DISP_E_BADVARTYPE、レコードを指すのに IRecordInfo の無い参照は E_INVALIDARG、BSTR か配列を取れなければ E_OUTOFMEMORY の答え。IRecordInfo のあるレコードは `Unsupported`、kome の失敗なら `End`
/// - 後: 規則はこのファイルの先頭 @test(sake::guests varhold::the_default_host_matches_windows) @test(sake::guests saown::the_default_host_matches_windows)
/// - 変える: ctx, work
/// - 失敗: 変えうる ctx, work — 書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, &mut Errand, u32, u32) -> Result<(), Stop>)]
pub(super) fn place(ctx: &mut Ctx<'_, '_, Oleaut32>, work: &mut Errand, to: u32, from: u32) -> Result<(), Stop> {
    let value = Stored::read(ctx, from)?;
    let [low, info] = value.data;
    let held = held(value.kind).ok_or(failed(DISP_E_BADVARTYPE))?;
    if (held == Held::Record || value.kind == RECORD_REFERENCE) && info != 0 {
        return Err(unsupported(work.api(), Oleaut32Case::RecordVariant).into());
    }
    if value.kind == RECORD_REFERENCE {
        return if low == 0 { store(ctx, to, value.kind, &[0; 8]) } else { Err(failed(E_INVALIDARG)) };
    }
    match held {
        Held::Plain | Held::Object => {
            let bytes: Vec<u8> = value.words.iter().flat_map(|word| word.to_le_bytes()).collect();
            put(ctx, Va::new(to), &bytes)?;
            if held == Held::Object {
                work.next(&[Op::Keep(low)]);
            }
        }
        Held::Text => {
            let copy = bstr::duplicate(ctx, work.api(), low)?;
            store(ctx, to, value.kind, &copy.to_le_bytes())?;
        }
        Held::Array => {
            work.next(&[Op::Kind { at: to, kind: value.kind }]);
            copy::duplicate(ctx, work, low, after(to, DATA).get())?;
        }
        Held::Record => store(ctx, to, value.kind, &[0; 8])?,
    }
    Ok(())
}

/// 番地 `to` の空の VARIANT へ、参照 `from` の先を写す手順を積む。`nested` は VARIANT の参照の先か。
///
/// # 契約
/// - 拒む: 参照の先になれない種類と、二重の VARIANT の参照は E_INVALIDARG、[`place`] の拒むもの。IRecordInfo のあるレコードは `Unsupported`、kome の失敗なら `End`
/// - 後: 規則はこのファイルの先頭 @test(sake::guests varhold::the_default_host_matches_windows)
/// - 変える: ctx, work
/// - 失敗: 変えうる ctx, work — 書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, &mut Errand, u32, Reference, bool) -> Result<(), Stop>)]
pub(super) fn follow(ctx: &mut Ctx<'_, '_, Oleaut32>, work: &mut Errand, to: u32, from: Reference, nested: bool) -> Result<(), Stop> {
    let kind = from.kind & !BYREF;
    match target(from.kind).ok_or(failed(E_INVALIDARG))? {
        Target::Bytes(count) => {
            let bytes = bytes_at(ctx, Va::new(from.at), count)?;
            store(ctx, to, kind, &bytes)
        }
        Target::Decimal => {
            let bytes = bytes_at(ctx, Va::new(from.at), SIZE)?;
            put(ctx, Va::new(to), &bytes)?;
            put(ctx, Va::new(to), &kind.to_le_bytes())
        }
        Target::Text => {
            let string = word_at(ctx, from.at)?;
            let copy = bstr::duplicate(ctx, work.api(), string)?;
            store(ctx, to, kind, &copy.to_le_bytes())
        }
        Target::Object => {
            let object = word_at(ctx, from.at)?;
            work.next(&[Op::Keep(object)]);
            store(ctx, to, kind, &object.to_le_bytes())
        }
        Target::Array => {
            let array = word_at(ctx, from.at)?;
            work.next(&[Op::Kind { at: to, kind }]);
            copy::duplicate(ctx, work, array, after(to, DATA).get())
        }
        Target::Variant if nested => Err(failed(E_INVALIDARG)),
        Target::Variant => {
            let inner = Stored::read(ctx, from.at)?;
            work.next(&[if inner.kind & BYREF == 0 {
                Op::Place { to, from: from.at }
            } else {
                Op::Follow { to, from: inner.reference(), nested: true }
            }]);
            Ok(())
        }
        Target::Record if from.info == 0 => store(ctx, to, kind, &[0; 8]),
        Target::Record => Err(unsupported(work.api(), Oleaut32Case::RecordVariant).into()),
    }
}

/// 番地 `from` の VARIANT を、参照なら先を辿って、番地 `to` の VARIANT へ写す手順を積む。
///
/// # 契約
/// - 拒む: 参照でなければ [`assign`]、参照なら [`clear`] と [`follow`] の拒むもの、kome の失敗なら `End`
/// - 後: 参照でなければ [`assign`]、参照なら行き先を空にしてから [`follow`] @test(sake::guests varhold::the_default_host_matches_windows)
/// - 変える: ctx, work
/// - 失敗: 変えうる ctx, work — 読むために借りるだけで何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, &mut Errand, u32, u32) -> Result<(), Stop>)]
fn assign_target(ctx: &mut Ctx<'_, '_, Oleaut32>, work: &mut Errand, to: u32, from: u32) -> Result<(), Stop> {
    let value = Stored::read(ctx, from)?;
    if value.kind & BYREF == 0 {
        return assign(ctx, work, to, from);
    }
    work.next(&[Op::Clear { at: to, quiet: false }, Op::Follow { to, from: value.reference(), nested: false }]);
    Ok(())
}

/// `VariantInit(VARIANT)`。
///
/// # 契約
/// - 拒む: 触れられなければ access violation の答え、kome の失敗なら `End`
/// - 後: 16 バイト全てを 0 にする @test(sake::guests varhold::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, (u32,)) -> Result<Reply, End>)]
fn variant_init(ctx: &mut Ctx<'_, '_, Oleaut32>, (value,): (u32,)) -> Result<Reply, End> {
    settled(put(ctx, Va::new(value), &[0; 16]).map(|()| S_OK))
}

/// `VariantClear(VARIANT)`。
///
/// # 契約
/// - 拒む: 測っていない使い方は `Unsupported`、kome の失敗なら `End`
/// - 後: [`clear`] @test(sake::guests varhold::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 手順の途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, (u32,)) -> Result<Reply, End>)]
fn variant_clear(ctx: &mut Ctx<'_, '_, Oleaut32>, (value,): (u32,)) -> Result<Reply, End> {
    let mut work = Errand::new("VariantClear");
    let first = clear(ctx, &mut work, value, false);
    start(ctx, work, first)
}

/// `VariantCopy(行き先, 元)`。
///
/// # 契約
/// - 拒む: 測っていない使い方は `Unsupported`、kome の失敗なら `End`
/// - 後: [`assign`] @test(sake::guests varhold::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 手順の途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, (u32, u32)) -> Result<Reply, End>)]
fn variant_copy(ctx: &mut Ctx<'_, '_, Oleaut32>, (to, from): (u32, u32)) -> Result<Reply, End> {
    let mut work = Errand::new("VariantCopy");
    let first = assign(ctx, &mut work, to, from);
    start(ctx, work, first)
}

/// `VariantCopyInd(行き先, 元)`。
///
/// # 契約
/// - 拒む: 測っていない使い方は `Unsupported`、kome の失敗なら `End`
/// - 後: [`assign_target`] @test(sake::guests varhold::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 手順の途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, (u32, u32)) -> Result<Reply, End>)]
fn variant_copy_ind(ctx: &mut Ctx<'_, '_, Oleaut32>, (to, from): (u32, u32)) -> Result<Reply, End> {
    let mut work = Errand::new("VariantCopyInd");
    let first = assign_target(ctx, &mut work, to, from);
    start(ctx, work, first)
}
