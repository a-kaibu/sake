//! IWICMetadataQueryReader::GetMetadataByName。塊を読むこと、値のブロックを取ること、読み手を作ることは殻で、[`Wanted`] で頼む。
//!
//! 全て Windows 実機 (guest/wicnames.golden・guest/wicnumbers.golden・guest/wicmeta.golden・guest/wicholds.golden・guest/wickinds.golden) で測った。
//! - 塊の値は新しい読み手で、VARIANT には読み手の IUnknown を入れる。居場所は、尋ねた名前をそのままつないだもの。

use sake_core::end::Broken;
use sake_image::{Found, Miss, Place, Value};
use sake_save::Save;
use sake_winapi::args::ComObject;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use super::listing::Stir;
use super::state::{MetaReader, Source};
use crate::answering::{Stop, foreign, given, settled};
use crate::cases::WindowscodecsCase;
use crate::object::Object;
use crate::refusal::{Refusal, code, faulted};
use crate::source::Objects;

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// VT_UNKNOWN。
const VT_UNKNOWN: u8 = 13;
/// VT_VECTOR の、PROPVARIANT の二つ目のバイト。
const VECTOR: u8 = 0x10;

/// 問い合わせる途中で殻に頼むこと。
#[derive(Debug)]
pub enum Wanted {
    /// 塊を読んだことを、最後のエラーと流れの位置に見せる。
    Stir {
        /// 読み手の出どころ。
        source: Source,
        /// したこと。
        stir: Stir,
    },
    /// 中身を新しいブロックに置く。
    Place(Vec<u8>),
    /// 読み手の使う DLL を読み込む。
    LoadReader {
        /// XMP の読み手も読み込む。
        xmp: bool,
    },
    /// 塊の新しい読み手を作り、その IUnknown のポインタを返す。読み手の参照は 1 で、出どころの参照を一つ持つ。
    Inner(MetaReader),
    /// VARIANT に塊を入れたことを oleaut32 の読み込みに見せる。
    Automation,
    /// 全体の読み手に `/` で始まらない名前を尋ねたときに読む DLL を読み込む。
    Photo,
}

/// [`Wanted`] の済み方。
#[derive(Debug)]
pub enum Supplied {
    /// 見せた。できなければ殻がそのまま答える。
    Stirred,
    /// ブロックの番地。置けなければ殻がそのまま答える。
    Placed(u32),
    /// 読み込んだ。
    Loaded,
    /// 読み手の IUnknown のポインタ。
    Made(u32),
}

impl Ask for Wanted {
    type Reply = Supplied;
}

/// 見つかったもの。
#[derive(Clone, Debug, Save)]
pub enum Outcome {
    /// 値。
    Value(Value),
    /// 塊。
    Block(Place),
    /// 見つからない。`photo` は写真の DLL を読み込む訳で、`code` が無ければ答えを測っていない。
    Missing {
        /// 写真の DLL を読み込む。
        photo: bool,
        /// 答え。
        code: Option<u32>,
    },
}

/// 問い合わせ。
#[derive(Clone, Debug, Save)]
pub struct Query {
    reader: MetaReader,
    text: Vec<u16>,
    out: Va,
    outcome: Outcome,
}

/// 値のブロックを置いた後に書く PROPVARIANT。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Head {
    /// 種類。
    pub kind: u8,
    /// 数。`None` ならブロックの番地が一つ目の語。
    pub count: Option<u32>,
    /// 並び。
    pub many: bool,
}

/// 頼みが済んだ後の続き。
#[derive(Clone, Debug, Save)]
pub enum Next {
    /// 塊を読んだことを見せた。
    Stirred(Query),
    /// 値のブロックを置いた。
    Placed {
        /// VARIANT の出力先。
        out: Va,
        /// 書く形。
        head: Head,
    },
    /// 読み手の DLL を読み込んだ。
    Loaded(Query),
    /// 読み手を作った。
    Made(Va),
    /// oleaut32 に見せた。
    Automated,
    /// 写真の DLL を読み込んだ。
    Photo(Option<u32>),
}

/// 問い合わせの借りる状態。
pub struct State<'a> {
    /// WIC の物の表。
    pub objects: &'a Objects,
    /// 名前を既定の ANSI のコードページへ変換する関数。
    pub ansi: fn(&[u16]) -> Option<Vec<u8>>,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
}

/// 進む先。
type Stepped = Result<Step<Wanted, Next>, Halt>;

/// PROPVARIANT の値の二つの語。
#[derive(Clone, Copy, Debug)]
pub struct Words {
    /// 一つ目の語。
    pub first: u32,
    /// 二つ目の語。
    pub second: u32,
}

/// 種類 `kind` と二つの語の PROPVARIANT。
///
/// # 契約
/// - 後: 種類・0 の予約・値の 16 バイト @kani(wic_variants_keep_their_words) @test(sake::guests wicmeta::the_default_host_matches_windows)
#[must_use]
pub const fn laid(kind: u8, words: Words) -> [u8; 16] {
    let ([a, b, c, d], [e, f, g, h]) = (words.first.to_le_bytes(), words.second.to_le_bytes());
    [kind, 0, 0, 0, 0, 0, 0, 0, a, b, c, d, e, f, g, h]
}

/// 並びの種類にする。
///
/// # 契約
/// - 後: 種類に VT_VECTOR を足した PROPVARIANT @kani(wic_variants_keep_their_words) @test(sake::guests wicmeta::the_default_host_matches_windows)
#[must_use]
pub const fn vector(laid: [u8; 16]) -> [u8; 16] {
    let [kind, _, c, d, e, f, g, h, i, j, k, l, m, n, o, p] = laid;
    [kind, VECTOR, c, d, e, f, g, h, i, j, k, l, m, n, o, p]
}

/// 見つからない訳の答え。`whole` は全体の読み手に尋ねたか。
///
/// # 契約
/// - 拒む: 測っていない塊と名前は `None`
/// - 後: 訳ごとの答え @test(sake::guests wicnames::the_default_host_matches_windows) @kani(wic_misses_are_failures)
#[must_use]
pub const fn missed(miss: Miss, whole: bool) -> Option<Refusal> {
    Some(match miss {
        Miss::Slash if whole => Refusal::PropertyNotSupported,
        Miss::Slash | Miss::Star => Refusal::RootOnly,
        Miss::Kind => Refusal::WrongState,
        Miss::Word => Refusal::InvalidQuery,
        Miss::Index => Refusal::InvalidQueryCharacter,
        Miss::Far => Refusal::ValueOverflow,
        Miss::Absent => Refusal::PropertyNotFound,
        Miss::Argument => Refusal::InvalidArgument,
        Miss::Within => Refusal::UnexpectedMetadata,
        Miss::Mismatch => Refusal::TypeMismatch,
        Miss::Range => Refusal::TypeOverflow,
        Miss::Broken(fault) => faulted(fault),
        Miss::Unmeasured => return None,
    })
}

/// 値の PROPVARIANT。文字列と並びはブロックを頼む。
fn varied(mut state: State<'_>, out: Va, value: Value) -> Stepped {
    let count = |len: usize| u32::try_from(len).map_err(|_| Halt::Broken(Broken::State("値の長さが 32 ビットに収まらない")));
    let done = |state: &mut State<'_>, bytes: [u8; 16]| -> Stepped {
        state.guest.write(out, &bytes)?;
        Ok(Step::Done(Answer::new(0)))
    };
    let placing = |bytes: Vec<u8>, head: Head| Ok(Step::Ask(Wanted::Place(bytes), Next::Placed { out, head }));
    match value {
        Value::Empty => done(&mut state, laid(0, Words { first: 0, second: 0 })),
        Value::Flag(flag) => done(&mut state, laid(11, Words { first: u32::from(flag), second: 0 })),
        Value::Byte(byte) => done(&mut state, laid(17, Words { first: u32::from(byte), second: 0 })),
        Value::Short(word) => done(&mut state, laid(18, Words { first: u32::from(word), second: 0 })),
        Value::Long(long) => done(&mut state, laid(19, Words { first: long, second: 0 })),
        Value::Text(text) => placing([text.as_slice(), &[0]].concat(), Head { kind: 30, count: None, many: false }),
        Value::Wide(units) => placing(units.iter().chain([&0]).flat_map(|unit| unit.to_le_bytes()).collect(), Head { kind: 31, count: None, many: false }),
        Value::Blob(bytes) => {
            let head = Head { kind: 65, count: Some(count(bytes.len())?), many: false };
            placing(bytes, head)
        }
        Value::Bytes(bytes) => {
            let head = Head { kind: 17, count: Some(count(bytes.len())?), many: true };
            placing(bytes, head)
        }
        Value::Shorts(words) => {
            let head = Head { kind: 18, count: Some(count(words.len())?), many: true };
            placing(words.iter().flat_map(|word| word.to_le_bytes()).collect(), head)
        }
        Value::Block(_) => Err(Halt::Broken(Broken::State("塊の値が値として見つかった"))),
    }
}

/// 塊を読んだことを見せた後。
fn found(state: State<'_>, query: Query) -> Stepped {
    match query.outcome.clone() {
        Outcome::Value(value) if query.out.get() != 0 => varied(state, query.out, value),
        Outcome::Value(_) => Ok(Step::Done(Answer::new(0))),
        Outcome::Block(place) => {
            let xmp = query.out.get() != 0 && matches!(place, Place::Xmp(_));
            Ok(Step::Ask(Wanted::LoadReader { xmp }, Next::Loaded(query)))
        }
        Outcome::Missing { photo: true, code } => Ok(Step::Ask(Wanted::Photo, Next::Photo(code))),
        Outcome::Missing { photo: false, code } => missing(code),
    }
}

/// 見つからないときの答え。
fn missing(code: Option<u32>) -> Stepped {
    let Some(code) = code else { return Err(Halt::Refused(WindowscodecsCase::Metadata.into())) };
    Ok(Step::Done(Answer::new(code)))
}

/// IWICMetadataQueryReader::GetMetadataByName。
pub struct GetMetadataByName;

impl Operation for GetMetadataByName {
    type Args = (ComObject, Va, Va);
    type State<'a> = State<'a>;
    type Ask = Wanted;
    type Next = Next;

    /// # 契約
    /// - 拒む: 読み手でない物は `NotWicObject` で止まる。名前を読めなければ access violation
    /// - 後: 名前の NULL は E_INVALIDARG。他は名前を探し、したことを見せる @test(sake::guests wicnames::the_default_host_matches_windows) @test(sake_windowscodecs_core::metadata::query::tests::a_value_is_written_after_the_reading_is_shown)
    fn start(mut state: State<'_>, (this, name, out): Self::Args) -> Stepped {
        let Some(Object::Reader(reader)) = state.objects.kind_ref(this.0) else { return Err(foreign()) };
        let reader = reader.clone();
        if let Err(refusal) = given(name.get()) {
            return Ok(Step::Done(settled(Err(Stop::Refused(refusal)))?));
        }
        let text = state.guest.wide_string(name, usize::MAX)?.ok_or(Halt::Broken(Broken::State("終わりの無い名前")))?;
        let source = reader.source.clone();
        let Some(Object::Decoder(decoding)) = state.objects.kind_ref(source.owner) else { return Err(foreign()) };
        let asked = decoding.asked.get(&source.picture).ok_or(Halt::Broken(Broken::State("メタデータの読み手のデコーダー")))?;
        let answer = source.meta.find(source.place, &text, &asked.opened, state.ansi);
        let stir = Stir { cleared: answer.cleared, named: answer.named, reached: answer.reached, opened: answer.opened, listing: false };
        let whole = source.place == Place::Whole;
        let outcome = match answer.result {
            Ok(Found::Value(value)) => Outcome::Value(value),
            Ok(Found::Block(place)) => Outcome::Block(place),
            Err(miss) => Outcome::Missing { photo: miss == Miss::Slash && whole, code: missed(miss, whole).map(code) },
        };
        Ok(Step::Ask(Wanted::Stir { source, stir }, Next::Stirred(Query { reader, text, out, outcome })))
    }

    /// # 契約
    /// - 拒む: 答えを測っていない塊と名前は `Metadata` で止まる。書けなければ access violation
    /// - 後: 見つかれば値を書いて S_OK (書く所の NULL は書かないだけ)、無ければその訳の答え @test(sake::guests wicnames::the_default_host_matches_windows) @test(sake::guests wicnumbers::the_default_host_matches_windows) @test(sake_windowscodecs_core::metadata::query::tests::a_value_is_written_after_the_reading_is_shown)
    fn resume(mut state: State<'_>, next: Next, supplied: Supplied) -> Stepped {
        match (next, supplied) {
            (Next::Stirred(query), Supplied::Stirred) => found(state, query),
            (Next::Placed { out, head }, Supplied::Placed(address)) => {
                let words = match head.count {
                    Some(count) => Words { first: count, second: address },
                    None => Words { first: address, second: 0 },
                };
                let bytes = laid(head.kind, words);
                state.guest.write(out, &if head.many { vector(bytes) } else { bytes })?;
                Ok(Step::Done(Answer::new(0)))
            }
            (Next::Loaded(query), Supplied::Loaded) => match query.outcome {
                Outcome::Block(place) if query.out.get() != 0 => {
                    let source = Source { place, ..query.reader.source.clone() };
                    let path = [query.reader.path.as_slice(), &query.text].concat();
                    Ok(Step::Ask(Wanted::Inner(MetaReader { source, path }), Next::Made(query.out)))
                }
                Outcome::Block(_) => Ok(Step::Ask(Wanted::Automation, Next::Automated)),
                Outcome::Value(_) | Outcome::Missing { .. } => Err(foreign()),
            },
            (Next::Made(out), Supplied::Made(unknown)) => {
                state.guest.write(out, &laid(VT_UNKNOWN, Words { first: unknown, second: 0 }))?;
                Ok(Step::Ask(Wanted::Automation, Next::Automated))
            }
            (Next::Automated, Supplied::Loaded) => Ok(Step::Done(Answer::new(0))),
            (Next::Photo(code), Supplied::Loaded) => missing(code),
            _ => Err(Halt::Broken(Broken::State("名前の問い合わせの頼みと違う答えが届いた"))),
        }
    }
}
