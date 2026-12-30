//! 部分文字列を探す関数の規則。
//!
//! どの関数も、並べ方 (CompareString) で同じ列かを見る。StrStr は大小を区別し、StrStrI・StrRStrI は区別しない
//! (NORM_IGNORECASE)。StrStrA だけは列でなく一字ずつを単独で比べるので、`\u{AD}` は `\u{AD}` か列の終わりとだけ同じになる。
//! Windows 実機で測った決まり:
//! - 字は [`Letter`] の値で決まる: 同じとみなす仲間 (大小を区別しない表は guest/strfold0.c から strfold7.c が全ての単位を総当たりで、
//!   区別する表は guest/strsame.c が測った)、字の働き ([`Weight`]、guest/strkind.c)、印の組 ([`MarkGroup`]) と前の字の種類
//!   ([`Before`]、guest/strmark.c・strmarkc.c)。日本語版と英語版で違うので、表は設定ごとに持つ。
//! - 平らな字だけの列は、長さが同じで一字ずつ仲間が同じときだけ同じ (guest/strkind.c の乱択 300 万組で違いは 0)。
//! - 無視される字 (U+00AD など) は無いものとして比べる。
//! - 長音と繰り返しの印は前の字で変わる: 前がかななら同じ組の印とだけ同じ。前が他の字なら、長音・繰り返しの印どうしと、前の
//!   字と同じ字とも同じになる。前に字が無ければ (比べる列の初めから印だけが続くとき)、印は全て互いに同じ。
//! - 探す側の初めの字と同じ字 (StrStr は単位、StrStrI と StrRStrI は仲間) のある所だけを比べる (`\u{AD}k` の中の `k` は 1 の
//!   所で見つかる)。
//!
//! 結合する字と二つ以上の重みに広がる字 ([`Weight::Loose`]) は、同じ列なら同じで、違う列で答えがそれらの重みで変わりうるときは
//! 決めない (`None`)。

pub mod calls;
pub mod text;

use sake_num::{Absent, OrAbsent};

/// 列 `letters` の、位置 `from` からの初めの無視されない字の位置。
///
/// # 契約
/// - 拒む: 無ければ `None`
/// - 後: `from` 以上の、無視されない字の最も小さい位置 @kani(find_equal_two)
fn next(letters: &[Letter], from: usize) -> Option<usize> {
    let mut at = from;
    while let Some(letter) = letters.get(at) {
        if letter.weight != Weight::Ignored {
            return Some(at);
        }
        at = at.saturating_add(1);
    }
    None
}

/// 位置 `from` からの初めの無視されない字が、前の字の重みを変えうる字か。
///
/// # 契約
/// - 後: [`Weight::Loose`] の字なら真 @kani(find_equal_two)
fn loose_at(letters: &[Letter], from: usize) -> bool {
    next(letters, from).and_then(|at| letters.get(at)).is_some_and(|letter| letter.weight == Weight::Loose)
}

/// 前の様子が `previous` のときの、二つの字 `a`・`b` の重みが同じか。
///
/// # 契約
/// - 拒む: 測っていない組 (仲間の違う結合する字か広がる字、測っていない字か印の後の印) は `None`
/// - 後: 平らな字どうしは仲間で決まる。前の字の無い印は、印とだけ同じ。字の後の印は [`MarkGroup`] の決まり @kani(find_same_weight) @test(sake win::shlwapi::find::tests::marks_follow_the_measured_previous_letters)
#[must_use]
pub fn same(previous: Previous, a: Letter, b: Letter) -> Option<bool> {
    if a.unit == b.unit {
        return Some(true);
    }
    let (mark, other) = match (a.weight, b.weight) {
        (Weight::Plain | Weight::Ignored | Weight::Loose, Weight::Plain | Weight::Ignored | Weight::Loose) if a.class == b.class => return Some(true),
        (Weight::Loose, _) | (_, Weight::Loose) => return None,
        (Weight::Mark(mark), _) => (mark, b),
        (_, Weight::Mark(mark)) => (mark, a),
        (Weight::Plain | Weight::Ignored, Weight::Plain | Weight::Ignored) => return Some(false),
    };
    let kind = match previous {
        Previous::Start => return Some(matches!(other.weight, Weight::Mark(_))),
        Previous::Marked | Previous::Letter(Before::Unmeasured) => return None,
        Previous::Letter(kind) => kind,
    };
    Some(if let Weight::Mark(group) = other.weight {
        group == mark || (kind != Before::Kana && group.copies() && mark.copies())
    } else {
        matches!(kind, Before::Base(class) if class == other.class) && mark.copies()
    })
}

/// 前の字の重みを、次の字へそのまま渡す字か (前の字と同じ重みになる印か、印でない字)。
///
/// # 契約
/// - 後: 印なら [`MarkGroup::copies`]、他は真 @kani(find_same_weight)
const fn carries(letter: Letter) -> bool {
    match letter.weight {
        Weight::Mark(group) => group.copies(),
        Weight::Plain | Weight::Ignored | Weight::Loose => true,
    }
}

/// 様子 `previous` の後で同じとみなした二つの字 `a`・`b` の後の様子。
///
/// # 契約
/// - 後: 印は、前に字が無いときと、前の字の重みを受け継ぐときは様子を変えず、他は `Marked`。平らな字は種類 (二つの種類が違えば測っていない種類) @kani(find_same_weight)
#[must_use]
pub fn after(previous: Previous, a: Letter, b: Letter) -> Previous {
    match (a.weight, b.weight) {
        (Weight::Mark(_), _) | (_, Weight::Mark(_)) => match previous {
            Previous::Start => Previous::Start,
            Previous::Letter(Before::Base(..)) if carries(a) && carries(b) => previous,
            Previous::Letter(..) | Previous::Marked => Previous::Marked,
        },
        (Weight::Plain, Weight::Plain) if a.before == b.before => Previous::Letter(a.before),
        (Weight::Plain | Weight::Ignored | Weight::Loose, Weight::Plain | Weight::Ignored | Weight::Loose) => Previous::Letter(Before::Unmeasured),
    }
}

/// 単独で比べた二つの字 `a`・`b` が同じか。
///
/// # 契約
/// - 後: 前に字の無い [`same`] の答えで、結合する字と広がる字も仲間で決まる @kani(find_same_weight)
#[must_use]
pub fn same_alone(a: Letter, b: Letter) -> bool {
    same(Previous::Start, a, b).absent(Absent::Declined, a.class == b.class)
}

/// 一字ずつ単独で比べた答え ([`begins_alone`])。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Alone {
    /// 列が同じか。
    pub same: bool,
    /// 書いた字の違う組を並べ方で比べたか (同じ字は並べ方を使わずに同じになる)。
    pub sorted: bool,
}

/// 文字列の終わりまでの残り `text` の初めが、一字ずつ単独で比べて `wanted` と同じか (StrStrA)。
///
/// `text` の終わりの 0 は無視される字と同じなので、`wanted` のその所が無視される字なら、そこで終わって同じになる
/// (guest/strgrid.golden の `%aa` と `%aa%ada`)。
///
/// # 契約
/// - 後: 初めの字が書いた字のまま違えば、比べずに偽。全ての字が [`same_alone`] で同じか、`text` の終わりまで同じで `wanted` の次の字が無視されるなら真 @kani(find_alone_pairs) @test(sake win::shlwapi::find::tests::the_rules_match_the_windows_grids)
#[must_use]
pub fn begins_alone(text: &[Letter], wanted: &[Letter]) -> Alone {
    let mut sorted = false;
    let mut at = 0usize;
    while let Some(&sought) = wanted.get(at) {
        let Some(&letter) = text.get(at) else { return Alone { same: sought.weight == Weight::Ignored, sorted: true } };
        if letter.code != sought.code {
            if at == 0 {
                return Alone { same: false, sorted: false };
            }
            sorted = true;
            if !same_alone(letter, sought) {
                return Alone { same: false, sorted };
            }
        }
        at = at.saturating_add(1);
    }
    Alone { same: true, sorted }
}

/// 比べ始める所か: 初めの字 `head` が探す側の初めの字 `sought` と `first` の選び方で同じか。
///
/// # 契約
/// - 後: StrStr は書いた字、StrStrI と StrRStrI は仲間が同じなら真 @kani(find_equal_one)
#[must_use]
pub const fn begun(head: Letter, sought: Letter, first: First) -> bool {
    match first {
        First::Unit => head.code == sought.code,
        First::Class => head.class == sought.class,
    }
}

/// 列 `text` が `wanted` と同じか (`text` は `wanted` と同じ長さに切った列)。
///
/// # 契約
/// - 拒む: 答えが測っていない重みで決まるなら `None`
/// - 後: 初めの字が `first` の選び方で違えば偽。他は、無視される字を除いた列が [`same`] で一字ずつ同じで長さも同じなら真。どちらかが空なら真 @kani(find_equal_one) @kani(find_equal_two) @test(sake win::shlwapi::find::tests::the_rules_match_the_windows_grids)
#[must_use]
pub fn begins(text: &[Letter], wanted: &[Letter], first: First) -> Option<bool> {
    let (Some(head), Some(sought)) = (text.first(), wanted.first()) else { return Some(true) };
    if !begun(*head, *sought, first) {
        return Some(false);
    }
    let (mut at, mut to) = (0usize, 0usize);
    let mut previous = Previous::Start;
    loop {
        let (left, right) = (next(text, at), next(wanted, to));
        let (Some(i), Some(j)) = (left, right) else {
            // 片方だけに残った字が結合する字か広がる字なら、前の字と合わせた重みが要る。
            return if left.is_none() && right.is_none() {
                Some(true)
            } else if loose_at(text, at) || loose_at(wanted, to) {
                None
            } else {
                Some(false)
            };
        };
        let (Some(&a), Some(&b)) = (text.get(i), wanted.get(j)) else { return None };
        (at, to) = (i.saturating_add(1), j.saturating_add(1));
        if !same(previous, a, b)? {
            // 続く結合する字が、違う方の字の重みを同じにしうる。
            return if loose_at(text, at) || loose_at(wanted, to) { None } else { Some(false) };
        }
        previous = after(previous, a, b);
    }
}

mod letters;
pub use self::letters::{Weight, MarkGroup, Before, Letter, Previous, First, mark_group, before};
#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;
