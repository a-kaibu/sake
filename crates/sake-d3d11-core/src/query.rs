//! 問い合わせの種類・進み方・答え。

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;

/// 問い合わせ。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Query {
    /// 種類 (D3D11_QUERY)。
    #[save(1)]
    pub kind: u32,
    /// その他の旗 (D3D11_QUERY_MISC_FLAG)。
    #[save(2)]
    pub misc: u32,
    /// 進み方。
    #[save(3)]
    progress: Progress,
    /// 使う文脈の種類 (D3D11_CONTEXT_TYPE)。
    #[save(4, absent = 0)]
    pub context: u32,
}

/// 問い合わせの進み方。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Progress {
    /// End の前か、Begin と End の間。
    #[save(1)]
    Open,
    /// End の後 (End の時の 100 ns の時計)。
    #[save(2)]
    Ended(#[save(1)] u64),
}

/// 種類 `kind` の答えのバイト数。
///
/// # 契約
/// - 拒む: 無い種類は `None`
/// - 後: D3D11_QUERY の 16 種の大きさ @test(sake::guests d3d11make::the_default_host_matches_windows) @kani(d3d11_query_sizes)
///
/// 篩型で絞らない: 番号はどの値でも (全ての語で定まる)
#[must_use]
pub const fn size(kind: u32) -> Option<u32> {
    match kind {
        0 | 5 | 7 | 9 | 11 | 13 | 15 => Some(4),
        1 | 2 => Some(8),
        3 | 6 | 8 | 10 | 12 | 14 => Some(16),
        4 => Some(88),
        _ => None,
    }
}

/// 問い合わせの説明の種類と旗。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Asked {
    /// D3D11_QUERY (D3D10_QUERY)。
    pub kind: u32,
    /// 説明の旗。
    pub misc: u32,
}

/// GetData に渡す旗と大きさ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ask {
    /// D3D11_ASYNC_GETDATA_FLAG。
    pub flags: u32,
    /// 受け取るバイト数。
    pub len: u32,
}

/// 種類 `kind`・旗 `misc`・文脈の種類 `context` の問い合わせ (D3D11_QUERY_DESC1) を作れるか。
///
/// # 契約
/// - 後: 種類があり、旗は 0 か隠れの条件の 1 (条件の手がかり) で、文脈の種類は D3D11_CONTEXT_TYPE の 0 から 4 なら真 @test(sake::guests d3d11later::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (全ての語で定まる)
#[must_use]
pub const fn creatable(Asked { kind, misc }: Asked, context: u32) -> bool {
    size(kind).is_some() && (misc == 0 || (misc == 1 && kind == 5)) && context <= 4
}

/// ID3D10Device の問い合わせの答えのバイト数。
///
/// # 契約
/// - 拒む: D3D10_QUERY の 8 種に無い種類は `None`
/// - 後: 流れの数の答えは D3D10 の 8 語 (64 バイト)、他は [`size`] と同じ @test(sake::guests d3d10objects::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (全ての語で定まる)
#[must_use]
pub const fn size10(kind: u32) -> Option<u32> {
    match kind {
        4 => Some(64),
        0..=7 => size(kind),
        _ => None,
    }
}

/// ID3D10Device の CreateQuery が受ける説明か。
///
/// # 契約
/// - 後: 種類は D3D10_QUERY の 8 種で、旗は 0 か隠れの条件の 1 (条件の手がかり) なら真 @test(sake::guests d3d10objects::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (全ての語で定まる)
#[must_use]
pub const fn creatable10(Asked { kind, misc }: Asked) -> bool {
    size10(kind).is_some() && (misc == 0 || (misc == 1 && kind == 5))
}

/// ID3D10Device の CreatePredicate が受ける説明か。
///
/// # 契約
/// - 後: [`creatable10`] の受ける、隠れの条件と流しのあふれの条件なら真 @test(sake::guests d3d10objects::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (全ての語で定まる)
#[must_use]
pub const fn predicable10(asked: Asked) -> bool {
    matches!(asked.kind, 5 | 7) && creatable10(asked)
}

/// ID3D10Device の CreateCounter が、知っていて持たない数え上げ (DXGI_ERROR_UNSUPPORTED) か。他は E_INVALIDARG。
///
/// # 契約
/// - 後: D3D10_COUNTER の 18 種なら真 @test(sake::guests d3d10objects::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (全ての語で定まる)
#[must_use]
pub const fn known_counter10(counter: u32) -> bool {
    counter < 18
}

/// GetData の答え。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Data {
    /// 誤った旗か大きさ (E_INVALIDARG)。
    Bad,
    /// End の前 (DXGI_ERROR_INVALID_CALL)。
    Unready,
    /// 答えのバイト列。
    Ready(Vec<u8>),
}

impl Query {
    /// 作ったばかりの問い合わせ。
    #[must_use]
    pub const fn new(Asked { kind, misc }: Asked) -> Self {
        Query { kind, misc, progress: Progress::Open, context: 0 }
    }

    /// 文脈の種類 `context` を使う問い合わせ。
    #[must_use]
    pub const fn on(mut self, context: u32) -> Self {
        self.context = context;
        self
    }

    /// Begin か End の後の進み方にする。
    pub const fn advance(&mut self, progress: Progress) {
        self.progress = progress;
    }

    /// 描いた数を数える問い合わせか (出来事と時刻と途切れの他)。
    ///
    /// # 契約
    /// - 後: 種類が 0・2・3 でなければ真 @test(sake::guests d3d11draw::the_default_host_matches_windows)
    #[must_use]
    pub const fn counts(&self) -> bool {
        !matches!(self.kind, 0 | 2 | 3)
    }

    /// 条件にも使える問い合わせ (ID3D11Predicate) か。
    ///
    /// # 契約
    /// - 後: 隠れの条件と、流しのあふれの条件なら真 @test(sake::guests d3d11make::the_default_host_matches_windows)
    #[must_use]
    pub const fn predicate(&self) -> bool {
        matches!(self.kind, 5 | 7 | 9 | 11 | 13 | 15)
    }

    /// 旗 `flags` と大きさ `len` で尋ねた答え。`frequency` は時計の一秒の数。
    ///
    /// # 契約
    /// - 後: 旗は 0 か DONOTFLUSH (1)、大きさは 0 か種類の大きさ (`legacy` なら [`size10`]) だけを受け、条件の手がかりの旗があれば全て拒む @test(sake::guests d3d10objects::the_default_host_matches_windows)
    /// - 後: 答えは、出来事は 1、時刻は End の時の値、途切れは `frequency` と 0 (後ろの詰め物は書かない)、描いた物を数えるものは 0 @test(sake::guests d3d11use::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 旗と大きさはどの値でも (合わないものは拒む)
    #[must_use]
    pub fn data(&self, Ask { flags, len }: Ask, frequency: u64, legacy: bool) -> Data {
        let size = if legacy { size10(self.kind) } else { size(self.kind) };
        if self.misc & 1 != 0 || flags > 1 || (len != 0 && size != Some(len)) {
            return Data::Bad;
        }
        let Progress::Ended(ended) = self.progress else {
            return Data::Unready;
        };
        Data::Ready(match self.kind {
            0 => 1u32.to_le_bytes().to_vec(),
            2 => ended.to_le_bytes().to_vec(),
            3 => frequency.to_le_bytes().into_iter().chain([0; 4]).collect(),
            _ => (0..size.absent(Absent::Omitted, 0)).map(|_| 0).collect(),
        })
    }
}

#[cfg(test)]
mod tests;
