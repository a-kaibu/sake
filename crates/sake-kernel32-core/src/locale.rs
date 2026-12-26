//! 地域の番号と名前の対応と、名前の形 (guest/localetab.golden・guest/localeform.golden)。

#[cfg(kani)]
mod proofs;
pub mod names;

use sake_ordered::BTreeSet;
use sake_save::Save;

use self::names::is_listed;

include!(concat!(env!("OUT_DIR"), "/locale_ids_table.rs"));
include!(concat!(env!("OUT_DIR"), "/locale_alias_table.rs"));

/// 番号のある地域。
pub struct Numbered {
    /// 番号。
    pub id: u32,
    /// 名前。
    pub name: &'static str,
    /// 国のある地域の名前 (国のある地域なら自分)。
    pub specific_name: &'static str,
    /// [`Numbered::name`] の、国のある地域の番号。
    pub specific_id: u32,
}

/// 番号のある地域の、[`NUMBERED`] に無い書き方 (文字の種類を足した名前や、並べ方を区切りの後に書いた名前)。
pub struct Alias {
    /// 名前。
    pub name: &'static str,
    /// 国のある地域の番号。
    pub specific_id: u32,
    /// 国の無い名前を許すときの番号。
    pub id: u32,
}

/// 番号の無い地域 (LOCALE_CUSTOM_UNSPECIFIED)。
pub const UNNUMBERED: u32 = 0x1000;

/// 名前の部分の長さの上限 (RFC 5646)。
const SUBTAG_LIMIT: usize = 8;

/// 名前の長さの上限 (終わりの 0 を含めて LOCALE_NAME_MAX_LENGTH の 85。guest/localeform.golden の limit)。
const NAME_LIMIT: usize = 84;

/// 番号 `id` が既定の地域を指すか。
///
/// # 契約
/// - 後: LOCALE_NEUTRAL・LOCALE_USER_DEFAULT・LOCALE_SYSTEM_DEFAULT・LOCALE_CUSTOM_DEFAULT・LOCALE_CUSTOM_UNSPECIFIED と、0x2000 から 0x4C00 までの 0x400 ごとの番号なら真 @kani(default_locale_ids) @test(sake::guests localetab::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (比べるだけ)
#[must_use]
pub const fn is_default(id: u32) -> bool {
    id.is_multiple_of(0x400) && (id <= UNNUMBERED || (0x2000 <= id && id <= 0x4C00))
}

/// 番号 `id` の地域。
///
/// # 契約
/// - 拒む: 表に無ければ `None`
/// - 後: 表の、番号の同じ地域 @test(sake::guests localetab::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[must_use]
pub fn numbered(id: u32) -> Option<&'static Numbered> {
    let index = NUMBERED.binary_search_by_key(&id, |known| known.id).ok()?;
    NUMBERED.get(index)
}

/// 名前の一つの単位を、比べる形にしたもの。
///
/// # 契約
/// - 後: ASCII の大文字は小文字、`_` は `-`、他はそのまま @kani(folded_name_units)
///
/// 篩型で絞らない: 字はどの値でも (写すだけ)
const fn folded(unit: u16) -> u16 {
    match unit {
        0x41..=0x5A => unit | 0x20,
        0x5F => 0x2D,
        _ => unit,
    }
}

/// 名前 `name` が ASCII の名前 `known` と同じか。
///
/// # 契約
/// - 後: 長さと、[`folded`] にした各単位が同じなら真 @test(names_ignore_case_and_joiner)
///
/// 篩型で絞らない: 切れ端はどの長さでも (比べるだけ)
#[must_use]
pub fn same_name(name: &[u16], known: &str) -> bool {
    name.len() == known.len() && name.iter().zip(known.bytes()).all(|(unit, byte)| folded(*unit) == folded(u16::from(byte)))
}

/// 地域の名前を部分ごとに読んでいる所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Place {
    /// 名前の始め。
    Start,
    /// 言語の後。
    Language,
    /// 文字の種類の後。
    Script,
    /// 一文字の部分の後で、続きが要る。
    Single,
    /// 地域か、一文字の部分に続く部分の後で、どの部分も続けられる。
    Open,
}

/// `place` で、文字だけの (`letters`)、数字だけの (`digits`)、`len` 単位の部分を読んだ後の所。
///
/// # 契約
/// - 拒む: そこに置けない部分は `None` @kani(locale_name_places)
/// - 後: 始めは 1 文字か、2 か 3 文字の言語。言語の後は 4 文字の種類、言語か種類の後は 2 文字か 3 数字の地域か 1 文字。地域か 1 文字の後は 1 から [`SUBTAG_LIMIT`] 単位のどの部分でも (guest/localeform.golden の shape・longer) @kani(locale_name_places) @test(sake::guests localeform::the_default_host_matches_windows)
///
/// 篩型で絞らない: 長さはどの値でも (比べるだけ)
const fn next_place(place: Place, len: usize, letters: bool, digits: bool) -> Option<Place> {
    match (place, len) {
        (Place::Start | Place::Language | Place::Script, 1) if letters => Some(Place::Single),
        (Place::Start, 2 | 3) if letters => Some(Place::Language),
        (Place::Language, 4) if letters => Some(Place::Script),
        (Place::Language | Place::Script, 2) if letters => Some(Place::Open),
        (Place::Language | Place::Script, 3) if digits => Some(Place::Open),
        (Place::Single | Place::Open, 1..=SUBTAG_LIMIT) => Some(Place::Open),
        (Place::Start | Place::Language | Place::Script | Place::Single | Place::Open, _) => None,
    }
}

/// `place` までの部分の後に、区切り `joiner` を置けるか。
///
/// # 契約
/// - 後: `-` はどこにでも、`_` は一文字の部分か、国か、その後の部分の後にだけ置ける @kani(locale_name_joiners) @test(sake::guests localecache::the_default_host_matches_windows)
///
/// 篩型で絞らない: 区切りはどの値でも (比べるだけ)
const fn joined(place: Place, joiner: u16) -> bool {
    joiner == 0x2D || joiner == 0x5F && matches!(place, Place::Single | Place::Open)
}

/// 表に無い名前 `name` が、地域の名前の形をしているか。
///
/// # 契約
/// - 後: [`NAME_LIMIT`] 単位以下で、[`joined`] の区切りで分けた ASCII の英数字の部分を始めから [`next_place`] で全て読め、一文字の部分で終わらなければ真 @test(unknown_names_need_the_tag_shape) @test(sake::guests localecache::the_default_host_matches_windows) @test(sake::guests localeform::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
fn well_formed(name: &[u16]) -> bool {
    if name.len() > NAME_LIMIT {
        return false;
    }
    let mut place = Place::Start;
    let mut at = 0_usize;
    for part in name.split(|unit| folded(*unit) == 0x2D) {
        let letters = part.iter().all(|unit| matches!(folded(*unit), 0x61..=0x7A));
        let digits = part.iter().all(|unit| matches!(*unit, 0x30..=0x39));
        if !part.iter().all(|unit| matches!(folded(*unit), 0x30..=0x39 | 0x61..=0x7A)) {
            return false;
        }
        let Some(next) = next_place(place, part.len(), letters, digits) else { return false };
        place = next;
        at = at.saturating_add(part.len());
        if name.get(at).is_some_and(|joiner| !joined(place, *joiner)) {
            return false;
        }
        at = at.saturating_add(1);
    }
    place != Place::Single
}

/// 正しい形と答えた、表に無い名前 ([`folded`] にした単位)。
#[derive(Debug, Default, Save)]
#[save(transparent)]
pub struct Accepted(BTreeSet<Vec<u16>>);

impl Accepted {
    /// 表に無い名前 `name` が正しいか。
    ///
    /// # 契約
    /// - 後: 形が正しい ([`well_formed`]) か、[`folded`] で同じ名前を前に正しいと答えていれば真で、名前を覚える @test(accepted_names_are_remembered) @test(sake::guests localecache::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (写すだけ)
    #[flux_rs::spec(fn(&mut Accepted, &[u16]) -> bool)]
    fn accepts(&mut self, name: &[u16]) -> bool {
        let key: Vec<u16> = name.iter().map(|unit| folded(*unit)).collect();
        if self.0.contains(&key) {
            return true;
        }
        let good = well_formed(name);
        if good {
            self.0.insert(key);
        }
        good
    }
}

/// 名前 `name` の地域の番号。
///
/// # 契約
/// - 拒む: どの表にも無く、[`Accepted::accepts`] でない名前は `None`
/// - 後: 表の名前 (別の書き方を含む) は、`neutral` ならその番号、でなければ国のある地域の番号。番号の無い列挙される地域 ([`is_listed`]) と、表に無い正しい形の名前は [`UNNUMBERED`] @test(sake::guests localeids::the_default_host_matches_windows) @test(sake::guests localetab::the_default_host_matches_windows)
/// - 変える: accepted
///
/// 篩型で絞らない: 切れ端はどの長さでも (表を引くだけ)
#[flux_rs::spec(fn(&mut Accepted, &[u16], bool) -> Option<u32>)]
pub fn id_of(accepted: &mut Accepted, name: &[u16], neutral: bool) -> Option<u32> {
    if let Some(known) = NUMBERED.iter().find(|known| same_name(name, known.name)) {
        return Some(if neutral { known.id } else { known.specific_id });
    }
    match ALIASES.iter().find(|alias| same_name(name, alias.name)) {
        Some(alias) => Some(if neutral { alias.id } else { alias.specific_id }),
        // 番号の無い、列挙される地域は、表の名前なので `_` をどこにでも置ける。
        None if is_listed(name) => Some(UNNUMBERED),
        None => accepted.accepts(name).then_some(UNNUMBERED),
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::names::{NAMED, is_listed};
    use super::{ALIASES, Accepted, NUMBERED, UNNUMBERED, id_of, is_default, numbered, same_name, well_formed};

    fn units(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    #[test]
    fn names_ignore_case_and_joiner() {
        assert!(same_name(&units("EN_us"), "en-US"));
        assert!(same_name(&units("de-de-PHONEB"), "de-DE_phoneb"));
        assert!(!same_name(&units("en-U"), "en-US"));
        assert!(!same_name(&units("en US"), "en-US"));
    }

    /// 表の番号は増える順で、国のある地域の番号は表にあるか、番号の無い地域。名前からは番号へ戻る。
    #[test]
    fn numbered_locales_round_trip() {
        for pair in NUMBERED.windows(2) {
            assert!(pair[0].id < pair[1].id);
        }
        for known in &NUMBERED {
            assert_eq!(numbered(known.id).map(|found| found.name), Some(known.name));
            let own = id_of(&mut Accepted::default(), &units(known.name), true).unwrap();
            assert_eq!(numbered(own).map(|found| found.name), Some(known.name));
            assert_eq!(id_of(&mut Accepted::default(), &units(known.name), false), Some(known.specific_id));
        }
        // 番号の無い列挙される地域は、初めてでも `_` で書ける。
        assert_eq!(id_of(&mut Accepted::default(), &units("zh_Hans_HK"), false), Some(super::UNNUMBERED));
    }

    #[test]
    fn unknown_names_need_the_tag_shape() {
        for (name, good) in [("xx", true), ("xx-YY", true), ("a-b-c-d", true), ("", false), ("a", false), ("en-", false), ("-US", false), ("abcdefgh", false), ("en-US ", false), ("abcd", false), ("qq-abcd", true), ("qq-abcd-123", true), ("qq-1234", false), ("qq-abc", false), ("qq-1", false), ("qq-u", false), ("qq-u-1", true), ("1-ab", false), ("x-abcdefgh", true), ("x-abcdefghi", false), ("en-US-posix", true), ("en-US_posix", true), ("en_US_POSIX", false), ("en_US_posix", false), ("q_AB_posix", true), ("en-US-a_b_c", true), ("en-Latn_US", false), ("en-US-posix-a", true)] {
            assert_eq!(well_formed(&units(name)), good, "{name:?}");
        }
        for (count, good) in [(84, true), (85, false)] {
            let long: String = "qq-xz".chars().chain("-aaaaaaa".chars().cycle()).take(count).collect();
            assert_eq!(well_formed(&units(&long)), good, "{count}");
        }
    }

    proptest! {
        /// 番号の表は二分探索でも端から探しても同じ答え。既定の地域を指す番号は 0x400 の倍数だけ。
        #[test]
        fn numbers_are_found_in_the_table(id in prop_oneof![any::<u32>(), 0u32..0x1_0000, proptest::sample::select(NUMBERED.iter().map(|known| known.id).collect::<Vec<_>>())]) {
            prop_assert_eq!(numbered(id).map(|found| found.name), NUMBERED.iter().find(|known| known.id == id).map(|known| known.name));
            prop_assert!(!is_default(id) || id.trailing_zeros() >= 10);
        }

        /// 名前の答えは大文字と小文字に依らない。表に無い名前は、形が正しいときだけ番号の無い地域で、正しいと答えた後は `_` で書いても
        /// 正しい。列挙される名前は初めから `_` で書ける。
        #[test]
        fn answers_ignore_case_and_remember(name in prop_oneof!["[a-z]{1,4}(-[a-zA-Z0-9]{1,9}){0,3}", proptest::sample::select(NAMED.iter().map(|named| named.name.to_owned()).collect::<Vec<_>>())], neutral in any::<bool>()) {
            let known = NUMBERED.iter().any(|known| same_name(&units(&name), known.name)) || ALIASES.iter().any(|alias| same_name(&units(&name), alias.name));
            let listed = is_listed(&units(&name));
            let first = id_of(&mut Accepted::default(), &units(&name), neutral);
            prop_assert_eq!(id_of(&mut Accepted::default(), &units(&name.to_ascii_uppercase()), neutral), first);
            if !known {
                prop_assert_eq!(first, (listed || well_formed(&units(&name))).then_some(UNNUMBERED));
            }
            let mut accepted = Accepted::default();
            prop_assert_eq!(id_of(&mut accepted, &units(&name), neutral), first);
            prop_assert_eq!(id_of(&mut accepted, &units(&name.replace('-', "_")), neutral), first);
            if listed {
                prop_assert_eq!(id_of(&mut Accepted::default(), &units(&name.replace('-', "_")), neutral), first);
            }
        }
    }

    #[test]
    fn accepted_names_are_remembered() {
        let mut accepted = Accepted::default();
        for (name, good) in [("qq_AB_posix", false), ("qq-AB-posix", true), ("QQ_ab_POSIX", true), ("qq_AC_posix", false), ("qq_AB", false), ("qq_AB_posix", true)] {
            assert_eq!(accepted.accepts(&units(name)), good, "{name:?}");
        }
    }
}
