//! IEnumString::Next。塊を読むことと名前のブロックを取ることは殻で、[`Wanted`] で頼む。
//!
//! 全て Windows 実機 (guest/wicmeta.golden・guest/wicholds.golden・guest/wickinds.golden) で測った。
//! - 塊の名前は `/名前`、同じ種類の二つ目からは `/[1]名前`。値の名前は `/言葉`・`/{str=…}`・`/{ushort=…}`・`/{}`。
//! - 読めない塊に当たれば、数は書かずにその答えで止まり、そこから先へは進めない。

use std::rc::Rc;

use sake_image::{Entry, Name, Place};
use sake_save::Save;
use sake_winapi::portable::WordOut;
use sake_winapi::args::{ComObject, Number};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use super::fetching::{self, Delivered, Demand, Fetching, Progress};
use super::state::{Listing, Source};
use crate::guestly::pointed;
use crate::answering::{Stop, foreign, settled};
use crate::cases::WindowscodecsCase;
use crate::object::Object;
use crate::refusal::{Refusal, code, faulted};

#[cfg(test)]
mod tests;

/// S_FALSE: 並べる名前が無い。
const S_FALSE: u32 = 1;

/// 一つの問い合わせの間にしたこと。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Stir {
    /// 数か ANSI の文字列を読み替えた。
    pub cleared: bool,
    /// 塊の名前を、登録されている名前から探した。
    pub named: bool,
    /// 全体の並びから探したなら、読んだ塊の数。
    pub reached: Option<usize>,
    /// 中を開いた塊。
    pub opened: Vec<Place>,
    /// 名前を並べただけか。
    pub listing: bool,
}

/// 並べる途中で殻に頼むこと。
#[derive(Debug)]
pub enum Wanted {
    /// 塊 `place` の中を開いたことがあるか。
    Opened {
        /// 並びの出どころ。
        source: Source,
        /// 塊。
        place: Place,
    },
    /// 塊を読んだことを、最後のエラーと流れの位置に見せる。
    Stir {
        /// 並びの出どころ。
        source: Source,
        /// したこと。
        stir: Stir,
    },
    /// 中身を新しいブロックに置く。
    Place(Vec<u8>),
    /// まだ読んでいない塊を読むための頼み。
    Fetch(Demand),
}

/// [`Wanted`] の済み方。
#[derive(Debug)]
pub enum Supplied {
    /// 開いたことがあるか。
    Opened(bool),
    /// 見せた。できなければ失敗の HRESULT。
    Stirred(Result<(), u32>),
    /// ブロックの番地。置けなければ失敗の HRESULT。
    Placed(Result<u32, u32>),
    /// [`Wanted::Fetch`] の済み方。
    Fetched(Delivered),
}

impl Ask for Wanted {
    type Reply = Supplied;
}

/// 並べる引数と、並べた数。
#[derive(Clone, Copy, Debug, Save)]
pub struct Walk {
    this: u32,
    wanted: u32,
    out: WordOut,
    count: Va,
    done: u32,
}

/// 次の名前を調べた結果。
#[derive(Clone, Debug, Save)]
pub enum Turn {
    /// 名前 (一文字が一バイト)。
    Name(Vec<u8>),
    /// 並びの終わり。
    End,
    /// 読めない塊の答え。
    Cut(u32),
    /// 名前を測っていない塊。
    Unmeasured,
}

/// 頼みが済んだ後の続き。
#[derive(Clone, Debug, Save)]
pub enum Next {
    /// まだ読んでいない塊を読んでいる。
    Fetching(Fetching, Walk),
    /// 塊を開いたことがあるかを聞いた。
    Opened(Walk),
    /// 塊を読んだことを見せた。
    Stirred(Walk, Turn),
    /// 名前を置いた。
    Placed(Walk),
}

/// 進む先。
type Stepped = Result<Step<Wanted, Next>, Halt>;

pub use crate::object::calls::State;

/// 番地 `at` の列挙。
fn listing_at<'a>(state: &'a State<'_>, at: u32) -> Result<&'a Listing, Halt> {
    if let Some(Object::Names(listing)) = state.objects.kind_ref(at) { Ok(listing) } else { Err(foreign()) }
}

/// 番目 `listing.at` の名前。
fn spelled(listing: &Listing) -> Turn {
    let meta = &listing.source.meta;
    if listing.source.place == Place::Whole {
        return match meta.entries.get(listing.at) {
            None => Turn::End,
            Some(Entry::Unmeasured) => Turn::Unmeasured,
            Some(Entry::Broken(fault)) => Turn::Cut(code(faulted(*fault))),
            Some(Entry::Block(block)) => {
                let same = meta.entries.iter().take(listing.at).filter(|entry| matches!(entry, Entry::Block(other) if other.kind == block.kind)).count();
                let name = block.kind.name();
                Turn::Name(if same == 0 { format!("/{name}") } else { format!("/[{same}]{name}") }.into_bytes())
            }
        };
    }
    let Some(item) = meta.block(listing.source.place).and_then(|block| block.items.get(listing.at)) else { return Turn::End };
    Turn::Name(match &item.name {
        Name::Word(word) => format!("/{word}").into_bytes(),
        Name::Text(key) => [b"/{str=", key.as_slice(), b"}"].concat(),
        Name::Number(number) => format!("/{{ushort={number}}}").into_bytes(),
        Name::Nothing => b"/{}".to_vec(),
    })
}

/// 次の名前を調べ始める。頼んだ数を並べ終えていれば答える。
fn turn(mut state: State<'_>, walk: Walk) -> Stepped {
    if walk.done >= walk.wanted {
        return finished(state, walk);
    }
    refresh(&mut state, walk.this)?;
    let listing = listing_at(&state, walk.this)?;
    if let Some(index) = listing.source.meta.block(listing.source.place).and_then(|block| block.unread) {
        let owner = listing.source.owner;
        let progress = fetching::start(state.objects, (&mut state.guest, state.word), owner, index)?;
        return fetched(state, progress, walk);
    }
    let source = listing.source.clone();
    if source.place != Place::Whole {
        return Ok(Step::Ask(Wanted::Opened { place: source.place, source }, Next::Opened(walk)));
    }
    let turn = spelled(listing);
    let reached = Some(source.meta.entries.len().min(listing.at.saturating_add(1)));
    let stir = Stir { listing: true, reached, ..Stir::default() };
    Ok(Step::Ask(Wanted::Stir { source, stir }, Next::Stirred(walk, turn)))
}

/// 列挙の塊の並びを、デコーダーが今持つものにする。後から読んだ塊は組み直した並びにある。
fn refresh(state: &mut State<'_>, this: u32) -> Result<(), Halt> {
    let source = &listing_at(state, this)?.source;
    let Some(Object::Decoder(decoding)) = state.objects.kind_ref(source.owner) else { return Ok(()) };
    let Some(meta) = decoding.asked.get(&source.picture).map(|asked| Rc::clone(&asked.meta)) else { return Ok(()) };
    let Some(Object::Names(listing)) = state.objects.kind_mut(this) else { return Err(foreign()) };
    listing.source.meta = meta;
    Ok(())
}

/// 塊を読む進みを並べる進みにする。
fn fetched(state: State<'_>, progress: Progress, walk: Walk) -> Stepped {
    match progress {
        Progress::Ask(demand, next) => Ok(Step::Ask(Wanted::Fetch(demand), Next::Fetching(next, walk))),
        Progress::Done => turn(state, walk),
        Progress::Refused(stop) => Ok(Step::Done(settled(Err(stop))?)),
    }
}

/// 開いたことがあるかを聞いた後: 初めて開く塊なら、開いたことを見せる。
fn opened(state: &State<'_>, walk: Walk, before: bool) -> Stepped {
    let listing = listing_at(state, walk.this)?;
    let source = listing.source.clone();
    let mut stir = Stir { listing: true, ..Stir::default() };
    let mut turn = spelled(listing);
    if !before {
        stir.opened.push(source.place);
        if source.meta.block(source.place).is_some_and(|block| block.broken) && matches!(turn, Turn::Name(_) | Turn::End) {
            turn = Turn::Cut(code(Refusal::InvalidArgument));
        }
    }
    Ok(Step::Ask(Wanted::Stir { source, stir }, Next::Stirred(walk, turn)))
}

/// 並べた数を書いて答える。
fn finished(mut state: State<'_>, walk: Walk) -> Stepped {
    if walk.count.get() != 0 {
        state.guest.write(walk.count, &walk.done.to_le_bytes())?;
    }
    Ok(Step::Done(Answer::new(if walk.done == 0 && walk.wanted != 0 { S_FALSE } else { 0 })))
}

/// 名前の出力先の `at` 番目。
const fn slot(walk: Walk, at: u32) -> WordOut {
    walk.out.element(at)
}

/// IEnumString::Next。
pub struct NextNames;

impl Operation for NextNames {
    type Args = (ComObject, Number, WordOut, Va);
    type State<'a> = State<'a>;
    type Ask = Wanted;
    type Next = Next;

    /// # 契約
    /// - 拒む: 並びでない物は `NotWicObject` で止まる。書けなければ access violation
    /// - 後: 名前の出力先の NULL は数に 0 を書いて E_INVALIDARG。出力先を全て NULL にしてから名前を並べる @test(sake::guests wicmeta::the_default_host_matches_windows) @test(sake_windowscodecs_core::metadata::listing::tests::every_block_is_named_in_order)
    fn start(mut state: State<'_>, (this, wanted, out, count): Self::Args) -> Stepped {
        listing_at(&state, this.0)?;
        let walk = Walk { this: this.0, wanted: wanted.0, out, count, done: 0 };
        if out.at().get() == 0 {
            if count.get() != 0 {
                state.guest.write(count, &[0; 4])?;
            }
            return Ok(Step::Done(settled(Err(Stop::Refused(Refusal::InvalidArgument)))?));
        }
        for at in 0..walk.wanted {
            pointed(&mut state.guest, slot(walk, at), 0)?;
        }
        turn(state, walk)
    }

    /// # 契約
    /// - 拒む: 名前を測っていない塊と、途中で読めない塊に当たった後の名前は `Metadata` で止まる
    /// - 後: 名前を新しいブロックに置いて数を書く。一つでもあれば (頼んだ数が 0 でも) S_OK、一つも無ければ S_FALSE @test(sake::guests wicmeta::the_default_host_matches_windows) @test(sake_windowscodecs_core::metadata::listing::tests::every_block_is_named_in_order)
    fn resume(mut state: State<'_>, next: Next, supplied: Supplied) -> Stepped {
        match (next, supplied) {
            (Next::Fetching(next, walk), Supplied::Fetched(delivered)) => {
                let progress = fetching::resume(state.objects, (&mut state.guest, state.word), next, delivered)?;
                fetched(state, progress, walk)
            }
            (Next::Opened(walk), Supplied::Opened(before)) => opened(&state, walk, before),
            (Next::Stirred(walk, turn), Supplied::Stirred(Ok(()))) => match turn {
                Turn::End => finished(state, walk),
                // 1252 の表によらず、一バイトを同じ値の一文字にする (0x80 は € でない、guest/wicwide.golden)。
                Turn::Name(name) => Ok(Step::Ask(Wanted::Place(name.iter().chain([&0]).flat_map(|byte| [*byte, 0]).collect()), Next::Placed(walk))),
                Turn::Cut(answer) if walk.done == 0 => Ok(Step::Done(Answer::new(answer))),
                Turn::Cut(_) | Turn::Unmeasured => Err(Halt::Refused(WindowscodecsCase::Metadata.into())),
            },
            (Next::Placed(walk), Supplied::Placed(Ok(address))) => {
                pointed(&mut state.guest, slot(walk, walk.done), address)?;
                let Some(Object::Names(listing)) = state.objects.kind_mut(walk.this) else { return Err(foreign()) };
                listing.at = listing.at.saturating_add(1);
                turn(state, Walk { done: walk.done.saturating_add(1), ..walk })
            }
            (Next::Stirred(..), Supplied::Stirred(Err(answer))) | (Next::Placed(_), Supplied::Placed(Err(answer))) => Ok(Step::Done(Answer::new(answer))),
            _ => Err(foreign()),
        }
    }
}
