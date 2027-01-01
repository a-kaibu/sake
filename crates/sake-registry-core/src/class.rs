//! キーのクラスの名前と、それを受け取る呼び出しの答え方。
//!
//! 答え方はクラスの長さで変わる。advapi32 の中の入れ物に入らない長さでは、受け取り先に何も書かずに断る (guest/regclass.golden)。

mod guest;
#[cfg(test)]
mod tests;

use sake_save::Save;
use sake_winapi::encoding::Encoding;
use sake_winapi::error::WinError;

/// クラスの長さ (UTF-16 の単位) の上限。これより長いクラスのキーは作れない。
pub(crate) const LONGEST: usize = 32_766;
/// A 版の RegQueryInfoKey が切って渡せる長さの上限。
const LONGEST_CUT_QUERY: u32 = 259;
/// A 版の RegEnumKeyEx が名前とクラスを渡せる長さの上限。
const LONGEST_LISTED: u32 = 129;
/// W 版の RegQueryInfoKey が、文字数ちょうどの入れ物を ERROR_INSUFFICIENT_BUFFER で断る長さの上限。
const LONGEST_INSUFFICIENT: u32 = 66;

/// キーのクラス (UTF-16 の単位、終わりの 0 なし)。[`LONGEST`] より長いものは作れない。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub(crate) struct Class(Vec<u16>);

impl Class {
    /// 単位 `units` のクラス。[`LONGEST`] より長ければ無い。
    pub(crate) fn new(units: Vec<u16>) -> Option<Class> {
        (units.len() <= LONGEST).then_some(Class(units))
    }

    /// 単位の並び。
    pub(crate) fn units(&self) -> &[u16] {
        &self.0
    }
}

/// クラスの入れ物に書くもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Written {
    /// 何も書かない。
    Nothing,
    /// クラスの全部と 0。
    Whole,
    /// クラスの先頭のこの単位数と 0。
    Cut(u32),
}

/// RegQueryInfoKey がクラスの入れ物に返すもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Queried {
    /// 呼び出しの答え。
    pub status: Result<(), WinError>,
    /// クラスの長さの受け取り先に書く値。
    pub length: u32,
    /// 入れ物に書くもの。
    pub written: Written,
}

/// 長さ `class` のクラスを `room` 文字の入れ物で受け取る RegQueryInfoKey の答え。
///
/// # 契約
/// - 後: 大きさ 0 の入れ物は長さだけで成功する。A 版は [`LONGEST_CUT_QUERY`] より長いクラスを入れ物の大きさに関わらず断り、短ければ
///   入る分に切る。W 版は入らなければ何も書かない @test(a_query_writes_only_what_fits) @test(sake::guests regclass::the_default_host_matches_windows)
pub(crate) const fn queried(chars: Encoding, class: u32, room: u32) -> Queried {
    let whole = Queried { status: Ok(()), length: class, written: Written::Whole };
    let refused = Queried { status: Err(WinError::MORE_DATA), length: class, written: Written::Nothing };
    if room == 0 {
        return Queried { status: Ok(()), length: class, written: Written::Nothing };
    }
    match chars {
        Encoding::Ansi if class > LONGEST_CUT_QUERY => refused,
        Encoding::Ansi | Encoding::Wide if room > class => whole,
        Encoding::Ansi => {
            let kept = room.saturating_sub(1);
            Queried { status: Err(WinError::MORE_DATA), length: kept, written: Written::Cut(kept) }
        }
        Encoding::Wide if room == class && class <= LONGEST_INSUFFICIENT => {
            Queried { status: Err(WinError::INSUFFICIENT_BUFFER), length: class.saturating_sub(1), written: Written::Nothing }
        }
        Encoding::Wide => refused,
    }
}

/// RegEnumKeyEx がクラスの入れ物に返すもの (名前が入れ物に入るとき)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Listed {
    /// ERROR_MORE_DATA で終わるか、成功か。
    pub status: Result<(), WinError>,
    /// 名前とその長さを書くか。
    pub named: bool,
    /// クラスの長さの受け取り先に書く値。
    pub length: u32,
    /// クラスの入れ物に書くもの。
    pub written: Written,
}

/// 長さ `class` のクラスを `room` 文字の入れ物で受け取る RegEnumKeyEx の答え。
///
/// # 契約
/// - 後: W 版は入らなければ名前も書かずに長さ 0。A 版は [`LONGEST_LISTED`] より長いクラスを入れ物の大きさに関わらず名前も書かずに
///   断り、短ければ名前を書いてクラスを入る分に切る @test(a_listing_writes_only_what_fits) @test(sake::guests regclass::the_default_host_matches_windows)
pub(crate) const fn listed(chars: Encoding, class: u32, room: u32) -> Listed {
    let whole = Listed { status: Ok(()), named: true, length: class, written: Written::Whole };
    let more = Err(WinError::MORE_DATA);
    match chars {
        Encoding::Ansi if class > LONGEST_LISTED => Listed { status: more, named: false, length: room, written: Written::Nothing },
        Encoding::Ansi | Encoding::Wide if room > class => whole,
        Encoding::Ansi => {
            let written = if room == 0 { Written::Nothing } else { Written::Cut(room.saturating_sub(1)) };
            Listed { status: more, named: true, length: room, written }
        }
        Encoding::Wide => Listed { status: more, named: false, length: 0, written: Written::Nothing },
    }
}
