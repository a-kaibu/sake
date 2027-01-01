//! 特別なフォルダーの ITEMIDLIST の形。
//!
//! 項目の中身 (SHITEMID の abID) は Windows では機械と利用者ごとに違い、決まった形を持たない (shell の名前空間の拡張ごとの形)。
//! sake は利用者 `sake` の道筋を、項目の数を Windows で測った数に合わせて [`encode`] の形で書き、[`append_item`] はその形だけを
//! 読む。項目の数は guest/shpaths.golden の loc.items: 文書とドライブの一覧は 1 つ、他はコンピューター、ドライブ、根からの部分ごとに 1 つ。

use sake_winapi::error::WinError;
use sake_winapi::word::Word;
use sake_num::{Absent, OrAbsent as _};

/// ゲストのメモリの上の ITEMIDLIST の、番地 `at` にある長さ `size` の項目。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Item {
    /// 中身の番地。
    pub body: u32,
    /// 中身のバイト数。
    pub len: usize,
    /// 次の項目の番地。
    pub next: u32,
}

/// 番地 `at` の、長さの欄が `size` の項目の中身と次の項目。番地は CPU と同じく回る。
///
/// # 契約
/// - 後: 中身は長さの欄の 2 バイト後で、次の項目は `size` バイト後 @test(sake::guests shpaths::the_default_host_matches_windows)
#[must_use]
pub fn item_at(at: u32, size: u16) -> Item {
    Item { body: at.wrapping_add(2), len: usize::from(size).saturating_sub(2), next: at.wrapping_add(u32::from(size)) }
}

pub mod calls;
#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// sake の項目の印 (SHITEMID の大きさの後の 2 バイト)。
const MARK: [u8; 2] = *b"sk";

/// sake の項目の種類 (印の後の 1 バイト)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// 道筋の全体 (CSIDL_PERSONAL の 1 つの項目)。
    Whole = 1,
    /// コンピューター (文字を持たない)。
    Computer = 2,
    /// ドライブ (`C:`)。
    Drive = 3,
    /// ディレクトリの名前。
    Name = 4,
    /// ネットワーク (文字を持たない)。
    Network = 5,
    /// インターネットやコントロール パネルなどの、道筋の無い仮想のフォルダーの項目 (文字を持たない)。
    Virtual = 6,
}

impl Kind {
    /// 種類のバイト ([`kind_of`] の逆)。
    ///
    /// # 契約
    /// - 後: `kind_of(k.byte()) == Some(k)` @kani(shell_item_kinds)
    #[must_use]
    pub const fn byte(self) -> u8 {
        match self {
            Kind::Whole => 1,
            Kind::Computer => 2,
            Kind::Drive => 3,
            Kind::Name => 4,
            Kind::Network => 5,
            Kind::Virtual => 6,
        }
    }
}

/// 種類のバイト `byte` の種類。
///
/// # 契約
/// - 拒む: 1 から 6 でなければ `None`
/// - 後: その種類 @kani(shell_item_kinds)
#[must_use]
pub const fn kind_of(byte: u8) -> Option<Kind> {
    match byte {
        1 => Some(Kind::Whole),
        2 => Some(Kind::Computer),
        3 => Some(Kind::Drive),
        4 => Some(Kind::Name),
        5 => Some(Kind::Network),
        6 => Some(Kind::Virtual),
        _ => None,
    }
}

/// フォルダーの名前空間での在り方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shown<'a> {
    /// 道筋の全体を持つ 1 つの項目 (文書)。
    Whole(&'a str),
    /// コンピューターそのもの (ドライブの一覧)。道筋は無い。
    Computer,
    /// ネットワークそのもの。道筋は無い。
    Network,
    /// コンピューターの下の C: の根からの部分。
    Under(&'a [&'a str]),
    /// デスクトップの根。項目が無く、道筋は利用者のデスクトップ (guest/knownfolders.golden)。
    Root,
    /// 道筋の無い仮想のフォルダー。項目の数は Windows のもの。
    Virtual(u8),
}

/// `shown` の項目の並び (種類と文字)。
///
/// # 契約
/// - 後: 全体・コンピューター・ネットワークは 1 つ、根は無し、仮想のフォルダーはその数、根からの部分はコンピューター・`C:`・部分ごと @test(itemlist::tests::a_listed_folder_reads_back_as_its_path) @test(sake::guests shpaths::the_default_host_matches_windows)
#[must_use]
pub fn items(shown: Shown<'_>) -> Vec<(Kind, &[u8])> {
    match shown {
        Shown::Whole(path) => vec![(Kind::Whole, path.as_bytes())],
        Shown::Computer => vec![(Kind::Computer, b"".as_slice())],
        Shown::Network => vec![(Kind::Network, b"".as_slice())],
        Shown::Root => Vec::new(),
        Shown::Virtual(count) => (0..count).map(|_| (Kind::Virtual, b"".as_slice())).collect(),
        Shown::Under(parts) => {
            let mut items = vec![(Kind::Computer, b"".as_slice()), (Kind::Drive, b"C:".as_slice())];
            for part in parts {
                items.push((Kind::Name, part.as_bytes()));
            }
            items
        }
    }
}

/// 項目の並び `items` の ITEMIDLIST のバイト (各項目は大きさの 2 バイト・印・種類・文字、終わりに 0 の 2 バイト)。
///
/// # 契約
/// - 拒む: 5 + 文字の長さが 65535 を越える項目があれば `None`
/// - 後: 各項目の大きさは 5 + 文字の長さ、終わりは 0 の 2 バイト @test(itemlist::tests::a_listed_folder_reads_back_as_its_path)
#[must_use]
pub fn encode(items: &[(Kind, &[u8])]) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    for &(kind, text) in items {
        let size = u16::try_from(text.len().checked_add(5)?).ok()?;
        bytes.extend_from_slice(&size.to_le_bytes());
        bytes.extend_from_slice(&MARK);
        bytes.push(kind.byte());
        bytes.extend_from_slice(text);
    }
    bytes.extend_from_slice(&[0, 0]);
    Some(bytes)
}

/// 項目 `item` (大きさの 2 バイトを除く) の道筋への足し方を `path` に施す。
///
/// # 契約
/// - 拒む: sake の印と種類で始まらなければ `None` (`path` は変えない)
/// - 後: 全体はその道筋、ドライブはその名前と `\`、名前は (前が `\` で終わらなければ `\` を挟んで) その名前を足す。コンピューターとネットワークと仮想の項目は何も足さない @kani(shell_item_kinds)
#[flux_rs::spec(fn(&mut Vec<u8>, &[u8]) -> Option<()>)]
pub fn append_item(path: &mut Vec<u8>, item: &[u8]) -> Option<()> {
    let (Some(&m0), Some(&m1), Some(&kind), Some(text)) = (item.first(), item.get(1), item.get(2), item.get(3..)) else { return None };
    if [m0, m1] != MARK {
        return None;
    }
    match kind_of(kind)? {
        Kind::Whole => path.extend_from_slice(text),
        Kind::Computer | Kind::Network | Kind::Virtual => {}
        Kind::Drive => {
            path.extend_from_slice(text);
            path.push(b'\\');
        }
        Kind::Name => {
            if path.last().is_some_and(|last| *last != b'\\') {
                path.push(b'\\');
            }
            path.extend_from_slice(text);
        }
    }
    Some(())
}

/// 項目 `item` (大きさの 2 バイトを除く) の種類。
///
/// # 契約
/// - 拒む: sake の印と種類で始まらなければ `None`
/// - 後: その種類 @test(itemlist::tests::an_item_names_its_kind)
#[must_use]
pub fn kind_in(item: &[u8]) -> Option<Kind> {
    let (Some(&m0), Some(&m1), Some(&kind)) = (item.first(), item.get(1), item.get(2)) else { return None };
    if [m0, m1] == MARK { kind_of(kind) } else { None }
}

/// 番号 `number` のフォルダーの ITEMIDLIST を求めるのは、このプロセスで初めてか。`seen` はこれまでに求めた番号の集合で、
/// 64 以上の番号は覚えない (いつも初めて)。
///
/// # 契約
/// - 後: 初めてなら真で、`seen` に番号を足す @test(itemlist::tests::a_number_is_first_only_once)
pub fn first_located(seen: &mut u64, number: u32) -> bool {
    let bit = 1_u64.checked_shl(number).absent(Absent::PastEnd, 0);
    let first = *seen & bit == 0;
    *seen |= bit;
    first
}

/// ITEMIDLIST を求めた呼び出し。
#[derive(Clone, Copy, Debug)]
pub struct Located {
    /// CSIDL_FLAG_CREATE を付けた。
    pub creating: bool,
    /// このプロセスで番号の初めての問い合わせ。
    pub first: bool,
    /// ネットワークのフォルダー。
    pub network: bool,
    /// デスクトップの根 (CSIDL_DESKTOP)。
    pub desktop: bool,
}

impl Located {
    /// 番地の幅 `word` のプロセスに残る最後のエラー。デスクトップの根の初めての問い合わせは ERROR_MOD_NOT_FOUND を残す
    /// (guest/knownfolders.golden)。CSIDL_FLAG_CREATE は初めての問い合わせでは 0 (guest/folderflags.golden)、以後と
    /// デスクトップの根とネットワークのフォルダーでは ERROR_ALREADY_EXISTS。x64 の Windows はネットワークのフォルダーでは初めての
    /// 問い合わせでも ERROR_NO_TOKEN を残す (Windows Server 2025 の guest/x64sysicons.golden)。
    #[must_use]
    pub const fn error(self, word: Word) -> WinError {
        if self.desktop && self.first && !self.creating {
            return WinError::MOD_NOT_FOUND;
        }
        if self.creating && (!self.first || self.desktop || self.network) {
            return WinError::ALREADY_EXISTS;
        }
        match (self.creating, self.first, self.network, word) {
            (_, true, false, _) | (false, true, true, Word::Narrow) => WinError::SUCCESS,
            _ => WinError::NO_TOKEN,
        }
    }
}

/// CSIDL の引数を番号 (下の 8 ビット) と旗 (他) に分ける。
///
/// # 契約
/// - 後: 番号と旗は重ならず、合わせると引数 @test(itemlist::tests::a_csidl_splits_into_number_and_flags)
#[must_use]
pub const fn split_csidl(csidl: u32) -> (u32, u32) {
    (csidl & 0xFF, csidl & !0xFF)
}
