//! IWICMetadataQueryReader::GetMetadataByName。塊を読むこと、値のブロックを取ること、読み手を作ることは殻で、[`Wanted`] で頼む。
//!
//! 全て Windows 実機 (guest/wicnames.golden・guest/wicnumbers.golden・guest/wicmeta.golden・guest/wicholds.golden・guest/wickinds.golden) で測った。
//! - 塊の値は新しい読み手で、VARIANT には読み手の IUnknown を入れる。居場所は、尋ねた名前をそのままつないだもの。

use std::rc::Rc;

use sake_core::end::Broken;
use sake_image::{Found, Kind, Miss, Place, Value};
use sake_save::Save;
use super::fetching::{self, Delivered, Demand, Fetching, Progress};
use sake_winapi::{args::ComObject, guest::{Guest, Va}, word::Word};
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
mod variant;

use variant::{VT_UNKNOWN, shaped, strung, vacant, varied};
pub use variant::{Head, Words, laid, vector};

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
    /// まだ読んでいない塊を読むための頼み。
    Fetch(Demand),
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
    /// [`Wanted::Fetch`] の済み方。
    Fetched(Delivered),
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

/// 答える前の問い合わせ。
#[derive(Clone, Debug, Save)]
pub struct Asking {
    reader: MetaReader,
    text: Vec<u16>,
    out: Va,
}

/// 頼みが済んだ後の続き。
#[derive(Clone, Debug, Save)]
pub enum Next {
    /// まだ読んでいない塊を読んでいる。読み終えたら問い合わせをやり直す。
    Fetching(Fetching, Asking),
    /// 塊を読んだことを見せた。
    Stirred(Query),
    /// 値のブロックを置いた。
    Placed {
        /// VARIANT の出力先。
        out: Va,
        /// 書く形。
        head: Head,
    },
    /// 文字列の並びの一つを置いた。
    Text {
        /// VARIANT の出力先。
        out: Va,
        /// これから置く文字列。
        left: Vec<Vec<u8>>,
        /// 置いたブロックの番地。
        placed: Vec<u32>,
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
    pub objects: &'a mut Objects,
    /// 名前を既定の ANSI のコードページへ変換する関数。
    pub ansi: fn(&[u16]) -> Option<Vec<u8>>,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
    /// 呼んだプログラムの番地の幅。ゲストの物の表を読むのに使う。
    pub word: Word,
}

/// 進む先。
type Stepped = Result<Step<Wanted, Next>, Halt>;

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
        Miss::Unmeasured | Miss::Unread(_) => return None,
    })
}

/// 塊を読んだことを見せた後。
fn found(state: State<'_>, query: Query) -> Stepped {
    match query.outcome.clone() {
        Outcome::Value(value) if query.out.get() != 0 => varied(state, query.out, value),
        Outcome::Value(_) => Ok(Step::Done(Answer::new(0))),
        Outcome::Block(place) => {
            let xmp = query.out.get() != 0 && (matches!(place, Place::Xmp(_) | Place::Nested(..)) || query.reader.source.meta.block(place).is_some_and(|block| block.kind == Kind::Xmp));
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
    /// - 後: 名前の NULL と、書く所の種類が VT_EMPTY でないものは E_INVALIDARG で何も書かない @test(sake::guests wicvariant::the_default_host_matches_windows)。他は名前を探し、したことを見せる @test(sake::guests wicnames::the_default_host_matches_windows) @test(sake_windowscodecs_core::metadata::query::tests::a_value_is_written_after_the_reading_is_shown)
    fn start(mut state: State<'_>, (this, name, out): Self::Args) -> Stepped {
        let Some(Object::Reader(reader)) = state.objects.kind_ref(this.0) else { return Err(foreign()) };
        let reader = reader.clone();
        if let Err(refusal) = given(name.get()).and(vacant(&mut state.guest, out)?) {
            return Ok(Step::Done(settled(Err(Stop::Refused(refusal)))?));
        }
        let text = state.guest.wide_string(name, usize::MAX)?.ok_or(Halt::Broken(Broken::State("終わりの無い名前")))?;
        sought(state, Asking { reader, text, out })
    }

    /// # 契約
    /// - 拒む: 答えを測っていない塊と名前は `Metadata` で止まる。書けなければ access violation
    /// - 後: 見つかれば値を書いて S_OK (書く所の NULL は書かないだけ)、無ければその訳の答え @test(sake::guests wicnames::the_default_host_matches_windows) @test(sake::guests wicnumbers::the_default_host_matches_windows) @test(sake_windowscodecs_core::metadata::query::tests::a_value_is_written_after_the_reading_is_shown)
    fn resume(mut state: State<'_>, next: Next, supplied: Supplied) -> Stepped {
        match (next, supplied) {
            (Next::Fetching(next, asking), Supplied::Fetched(delivered)) => {
                let progress = fetching::resume(state.objects, (&mut state.guest, state.word), next, delivered)?;
                fetched(state, progress, asking)
            }
            (Next::Stirred(query), Supplied::Stirred) => found(state, query),
            (Next::Placed { out, head }, Supplied::Placed(address)) => {
                let words = match head.count {
                    Some(count) => Words { first: count, second: address },
                    None => Words { first: address, second: 0 },
                };
                let bytes = laid(head.kind, words);
                let bytes = if head.many { vector(bytes) } else { bytes };
                state.guest.write(out, &shaped(bytes, head.count.is_some(), state.word))?;
                Ok(Step::Done(Answer::new(0)))
            }
            (Next::Text { out, left, mut placed }, Supplied::Placed(address)) => {
                placed.push(address);
                strung((out, state.word), left, placed)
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
                state.guest.write(out, &shaped(laid(VT_UNKNOWN, Words { first: unknown, second: 0 }), false, state.word))?;
                Ok(Step::Ask(Wanted::Automation, Next::Automated))
            }
            (Next::Automated, Supplied::Loaded) => Ok(Step::Done(Answer::new(0))),
            (Next::Photo(code), Supplied::Loaded) => missing(code),
            _ => Err(Halt::Broken(Broken::State("名前の問い合わせの頼みと違う答えが届いた"))),
        }
    }
}

/// 名前を探し、したことを見せる。まだ読んでいない塊の中身を尋ねていれば、先に流れから読む。
fn sought(mut state: State<'_>, asking: Asking) -> Stepped {
    let mut source = asking.reader.source.clone();
    let Some(Object::Decoder(decoding)) = state.objects.kind_ref(source.owner) else { return Err(foreign()) };
    let asked = decoding.asked.get(&source.picture).ok_or(Halt::Broken(Broken::State("メタデータの読み手のデコーダー")))?;
    // 後から読んだ塊は、読み手を作った後で組み直した並びにある。
    source.meta = Rc::clone(&asked.meta);
    let answer = source.meta.find(source.place, &asking.text, &asked.opened, state.ansi);
    if let Err(Miss::Unread(index)) = answer.result {
        let progress = fetching::start(state.objects, (&mut state.guest, state.word), source.owner, index)?;
        return fetched(state, progress, asking);
    }
    let Asking { mut reader, text, out } = asking;
    reader.source = source.clone();
    let stir = Stir { cleared: answer.cleared, named: answer.named, reached: answer.reached, opened: answer.opened, listing: false };
    let whole = source.place == Place::Whole;
    let outcome = match answer.result {
        Ok(Found::Value(value)) => Outcome::Value(value),
        Ok(Found::Block(place)) => Outcome::Block(place),
        Err(miss) => Outcome::Missing { photo: miss == Miss::Slash && whole, code: missed(miss, whole).map(code) },
    };
    Ok(Step::Ask(Wanted::Stir { source, stir }, Next::Stirred(Query { reader, text, out, outcome })))
}

/// 塊を読む進みを問い合わせの進みにする。
fn fetched(state: State<'_>, progress: Progress, asking: Asking) -> Stepped {
    match progress {
        Progress::Ask(demand, next) => Ok(Step::Ask(Wanted::Fetch(demand), Next::Fetching(next, asking))),
        Progress::Done => sought(state, asking),
        Progress::Refused(stop) => Ok(Step::Done(settled(Err(stop))?)),
    }
}
