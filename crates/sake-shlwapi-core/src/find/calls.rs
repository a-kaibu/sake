//! shlwapi の部分文字列を探す関数 (StrStr・StrStrI・StrRStrI の A と W)。
//!
//! ゲストの文字列を読んで字に分け、[`super::text`] の規則で探し、初めての準備を頼んでから、見つかった場所のアドレスを返す。
//!
//! 測った決まり (guest/strgrid.golden・strgridw.golden・strgrid.ja-golden):
//! - NULL の引数の答えは NULL。最後のエラーは変えない。
//! - StrStr は、初めの字は単位のまま、続く字は大小を区別する並べ方で比べる (W は列で、A は一字ずつ単独で)。空の探す側は NULL。A の 932 はどの関数も先頭の
//!   バイトと次のバイトを一つの字として歩き、2 バイト目からは見つけない。
//! - StrStrI は並べ方で同じとみなす字を区別しない。空の探す側は、無視される字 (U+00AD など) の初めの所を返し、無ければ NULL。
//! - StrRStrI は、終わりの位置より前から始まる最後のものを返す (見つかった列は終わりの位置を越えてよい)。空の探す側は NULL。
//! - 最後のエラーは、プロセスで初めての準備 ([`prepared`]) をした呼び出しだけが変える (guest/strfirst.h)。

use core::marker::PhantomData;

use sake_kernel32_core::codepage::CodePage;
use sake_save::Save;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::PortableArgs;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step, refuse_fault};

use super::First;
use super::text::{Extent, Found, Piece, find_alone, find_first, find_last, pieces_of_bytes, pieces_of_units};
use crate::cases::ShlwapiCase;
use crate::family::Family;

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// 探す処理が借りるもの。
pub struct Searching<'a> {
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
    /// プロセスの ANSI コードページ。
    pub code_page: CodePage,
}

/// 関数の働き。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    /// StrStrA。
    Alone,
    /// StrStrW と StrStrI。
    First(First),
    /// StrRStrI (終わりの引数、0 は文字列の終わり)。
    Last(u32),
}

/// 一つの呼び出しが探すもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Request {
    /// 引数の文字列の族。
    pub family: Family,
    /// 関数の働き。
    pub op: Op,
    /// 探される文字列の番地。
    pub text: Va,
    /// 探す文字列の番地。
    pub wanted: Va,
}

/// 探す関数の一つ。
pub trait Search {
    /// 関数の名前。
    const API: &'static str;
    /// 引数の組。
    type Args: PortableArgs;
    /// 引数から、探すものを作る。
    fn request(args: Self::Args) -> Request;
}

macro_rules! search {
    ($name:ident, $api:literal, $family:ident, $op:expr) => {
        #[doc = concat!("`", $api, "(文字列, 探す文字列)`。")]
        pub struct $name;

        impl Search for $name {
            const API: &'static str = $api;
            type Args = (Va, Va);

            fn request((text, wanted): (Va, Va)) -> Request {
                Request { family: Family::$family, op: $op, text, wanted }
            }
        }
    };
    ($name:ident, $api:literal, $family:ident) => {
        #[doc = concat!("`", $api, "(文字列, 終わり, 探す文字列)`。")]
        pub struct $name;

        impl Search for $name {
            const API: &'static str = $api;
            type Args = (Va, Va, Va);

            fn request((text, last, wanted): (Va, Va, Va)) -> Request {
                Request { family: Family::$family, op: Op::Last(last.get()), text, wanted }
            }
        }
    };
}

search!(StrStrA, "StrStrA", Ansi, Op::Alone);
search!(StrStrW, "StrStrW", Wide, Op::First(First::Unit));
search!(StrStrIA, "StrStrIA", Ansi, Op::First(First::Class));
search!(StrStrIW, "StrStrIW", Wide, Op::First(First::Class));
search!(StrRStrIA, "StrRStrIA", Ansi);
search!(StrRStrIW, "StrRStrIW", Wide);

/// プロセスで初めての準備の頼み。準備は二つあり、どちらもプロセスで一度だけ行う: A の文字列の字を歩くための user32 の読み込み
/// (パスの関数と共有する) と、並べ方の準備 (CompareString と共有し、最後のエラーを 0 にする)。読み込みを先にする。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Prepare {
    /// 頼んだ関数の名前。
    pub api: &'static str,
    /// 字を歩くので、user32 を読み込む。
    pub walks: bool,
    /// 並べ方を使う。
    pub sorts: bool,
}

/// [`Prepare`] で済んだこと。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Prepared {
    /// user32 の読み込みが最後のエラーに書いた値 (読み込まなければ `None`)。
    pub converted: Option<WinError>,
    /// 並べ方を今準備した。
    pub sorted: bool,
}

impl Ask for Prepare {
    type Reply = Prepared;
}

/// 準備の後で返すもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Place {
    /// この番地を返す。
    At(u32),
    /// NULL を返す。
    Missing,
    /// 答えが測っていない重みで決まる。
    Unmeasured,
    /// 見つかった番地が 32 ビットに収まらない。
    Outside,
}

/// 準備を待つ間に覚えること。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Finishing {
    /// 932 の StrStrA (並べ方の準備が後になる)。
    pub sorts_last: bool,
    /// 返すもの。
    pub place: Place,
}

/// 初めての準備の後の最後のエラー。
///
/// # 契約
/// - 拒む: どちらの準備もしなければ `None` (変えない)
/// - 後: 両方なら、932 の StrStrA (`sorts_last`) は並べ方の準備が後で 0、他は A の準備が後で `converted` の値 @kani(find_first_errors) @test(sake::guests strfirsts_matches_japanese_windows) @test(sake::guests strfirsti_matches_japanese_windows)
#[must_use]
pub const fn prepared(done: Prepared, sorts_last: bool) -> Option<WinError> {
    let Prepared { converted, sorted } = done;
    match converted {
        Some(_) if sorted && sorts_last => Some(WinError::SUCCESS),
        None if sorted => Some(WinError::SUCCESS),
        Some(_) | None => converted,
    }
}

/// ゲストの文字列 `at` (終わりの 0 まで) を字に分ける。長さ (族の単位の数) も返す。
fn read_pieces(state: &mut Searching<'_>, family: Family, at: Va) -> Result<(Vec<Piece>, usize), Halt> {
    let unreadable = Halt::Refused(ShlwapiCase::UnreadableText.into());
    match family {
        Family::Ansi => {
            let bytes = refuse_fault(state.guest.c_string(at, usize::MAX), ShlwapiCase::UnreadableText)?.ok_or(unreadable)?;
            let pieces = pieces_of_bytes(&bytes, state.code_page).ok_or(Halt::Refused(ShlwapiCase::BrokenText.into()))?;
            Ok((pieces, bytes.len()))
        }
        Family::Wide => {
            let units = refuse_fault(state.guest.wide_string(at, usize::MAX), ShlwapiCase::UnreadableText)?.ok_or(unreadable)?;
            Ok((pieces_of_units(&units), units.len()))
        }
    }
}

/// 探す処理。
pub struct Finding<S>(PhantomData<S>);

impl<S: Search> Operation for Finding<S> {
    type Args = S::Args;
    type State<'a> = Searching<'a>;
    type Ask = Prepare;
    type Next = Finishing;

    fn start(mut state: Searching<'_>, args: S::Args) -> Result<Step<Prepare, Finishing>, Halt> {
        let Request { family, op, text, wanted } = S::request(args);
        if text.get() == 0 || wanted.get() == 0 {
            return Ok(Step::Done(Answer::new(0)));
        }
        let (pieces, len) = read_pieces(&mut state, family, text)?;
        let (sought, _) = read_pieces(&mut state, family, wanted)?;
        let locale = state.code_page;
        let any = !pieces.is_empty();
        let splits = locale == CodePage::Japanese;
        let (found, walks, sorts) = match op {
            Op::Alone => {
                // 932 は二バイトの字を分けるのに A の準備を使い、1252 は並べ方で比べるときだけ使う (guest/strfirsta.c・strfirstx.c)。
                let (found, sorted) = find_alone(&pieces, &sought, locale);
                (found, if splits { any } else { sorted }, sorted)
            }
            Op::First(first) => {
                // StrStrW は、探す側の初めの字がどこかにあるときだけ並べ方を使う (guest/strfirstm.c)。
                let compared = match first {
                    First::Class => any,
                    First::Unit => sought.first().is_some_and(|head| pieces.iter().any(|piece| piece.code == head.code)),
                };
                (find_first(&pieces, &sought, first, locale), any, compared)
            }
            Op::Last(last) => {
                let end = if last == 0 {
                    None
                } else {
                    Some(Extent { text: text.get(), family, len }.offset(last).ok_or(Halt::Refused(ShlwapiCase::LastOutsideText.into()))?)
                };
                let compared = any && !sought.is_empty() && end != Some(0);
                (find_last(&pieces, end, &sought, locale), compared, compared)
            }
        };
        let place = match found {
            Found::Missing => Place::Missing,
            Found::Unmeasured => Place::Unmeasured,
            Found::At(units) => match family.place(text.get(), units) {
                Some(place) => Place::At(place),
                None => Place::Outside,
            },
        };
        let walks = family == Family::Ansi && walks;
        Ok(Step::Ask(Prepare { api: S::API, walks, sorts }, Finishing { sorts_last: splits && op == Op::Alone, place }))
    }

    fn resume(_: Searching<'_>, next: Finishing, reply: Prepared) -> Result<Step<Prepare, Finishing>, Halt> {
        let value = match next.place {
            Place::At(place) => place,
            Place::Missing => 0,
            Place::Unmeasured => return Err(Halt::Refused(ShlwapiCase::UnmeasuredWeights.into())),
            Place::Outside => return Err(Halt::Refused(ShlwapiCase::UnreadableText.into())),
        };
        Ok(Step::Done(match prepared(reply, next.sorts_last) {
            Some(error) => Answer::fail(error, value),
            None => Answer::new(value),
        }))
    }
}
