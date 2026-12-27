//! 同じとみなす仲間と働きの表を引く。表は build.rs が作る。

use super::*;

/// 字の働きの表の値。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    /// 重みが無い。
    Ignored,
    /// 前の字に結合するか、二つ以上の重みに広がる。
    Loose,
    /// 前の字で変わる長音と繰り返しの印 (組は [`mark_group`])。
    Mark,
}

/// 同じとみなす仲間の続き: `from` から `to` の単位の仲間は `class` (`rising` なら 1 ずつ増える)。
pub(super) struct ClassRun {
    /// 初めの単位。
    pub(super) from: u16,
    /// 終わりの単位。
    pub(super) to: u16,
    /// 初めの単位の仲間。
    class: u16,
    /// 単位と共に増えるか。
    rising: bool,
}

/// 働きの続き: `from` から `to` の単位。
pub(super) struct KindRun {
    /// 初めの単位。
    pub(super) from: u16,
    /// 終わりの単位。
    pub(super) to: u16,
    /// 働き。
    kind: Kind,
}

include!(concat!(env!("OUT_DIR"), "/fold_table.rs"));

/// 表 `runs` の、単位 `unit` の仲間。
///
/// # 契約
/// - 拒む: 表に無い単位は `None`
/// - 後: 単位を含む続きの仲間 @test(the_tables_hold_the_measured_classes)
pub(super) fn listed(runs: &[ClassRun], unit: u16) -> Option<u16> {
    let run = runs.get(runs.partition_point(|run| run.to < unit))?;
    let step = unit.checked_sub(run.from)?;
    Some(run.class.saturating_add(if run.rising { step } else { 0 }))
}

/// 並べ方の設定 `locale` の、単位 `unit` の仲間 (`first` が StrStr のものなら大小を区別する仲間)。
///
/// # 契約
/// - 後: 日本語の設定は guest/strfoldja.txt と strsameja.txt、英語の設定は guest/strfold0.golden から strfold7.golden と strsame.golden の表の値 (無ければ自分) @test(the_tables_hold_the_measured_classes)
pub(super) fn class(locale: CodePage, first: First, unit: u16) -> u16 {
    let japanese = locale == CodePage::Japanese;
    let same = match first {
        First::Unit => listed(if japanese { &SAME_JAPANESE } else { &SAME_WESTERN }, unit),
        First::Class => None,
    };
    let own = if japanese { same.or_else(|| listed(&FOLDED_JAPANESE, unit)) } else { same };
    own.or_else(|| listed(&FOLDED_WESTERN, unit)).absent(Absent::NotFound, unit)
}

/// 並べ方の設定 `locale` の、単位 `unit` の働き。
///
/// # 契約
/// - 後: 日本語の設定は guest/strkindja.txt、英語の設定は guest/strkind.golden の表の働き (印は [`mark_group`] の組)、無ければ平ら @test(the_tables_hold_the_measured_classes)
pub(super) fn weight(locale: CodePage, unit: u16) -> Weight {
    let kinds: &[KindRun] = match locale {
        CodePage::Japanese => &KINDS_JAPANESE,
        CodePage::Western => &KINDS_WESTERN,
    };
    let kind = kinds.get(kinds.partition_point(|run| run.to < unit)).filter(|run| run.from <= unit).map(|run| run.kind);
    match kind {
        None => Weight::Plain,
        Some(Kind::Ignored) => Weight::Ignored,
        Some(Kind::Loose) => Weight::Loose,
        Some(Kind::Mark) => mark_group(unit).map(Weight::Mark).absent(Absent::NotFound, Weight::Loose),
    }
}

/// 比べる字にする。
///
/// # 契約
/// - 後: 書いた字 `code` の、単位 `unit` の [`class`]・[`weight`] と、印の前にあるときの種類 [`before`] (日本語の設定だけが漢字を受け継ぐ。値は仲間に直す) @test(marks_follow_the_measured_previous_letters)
pub(super) fn letter(locale: CodePage, first: First, code: u16, unit: u16) -> Letter {
    let before = match before(unit, locale == CodePage::Japanese) {
        Before::Base(written) => Before::Base(class(locale, first, written)),
        kind @ (Before::Kana | Before::Sign | Before::Unmeasured) => kind,
    };
    Letter { code, unit, class: class(locale, first, unit), weight: weight(locale, unit), before }
}
