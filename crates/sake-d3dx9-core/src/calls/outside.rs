//! ゲストの名前で指すファイルと資源。開く所と引く所は kernel32 の規則なので、ここは頼み ([`super::Need`]) の形と答えの読み方だけを持つ。

use sake_core::end::Broken;
use sake_save::Save;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::invoke::Returned;
use sake_winapi::step::{Answer, Halt};

/// D3DERR_INVALIDCALL。
pub(crate) const INVALIDCALL: u32 = 0x8876_086C;
/// D3DXERR_INVALIDDATA。
pub(crate) const INVALIDDATA: u32 = 0x8876_0B59;

/// ゲストの名前の文字列の番地と、その文字の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Text {
    /// A 版の名前。
    Ansi(Va),
    /// W 版の名前。
    Wide(Va),
}

impl Text {
    /// 名前の番地。
    ///
    /// # 契約
    /// - 後: 作ったときの番地 @test(tests::a_name_keeps_its_place)
    #[must_use]
    pub const fn at(self) -> Va {
        match self {
            Text::Ansi(at) | Text::Wide(at) => at,
        }
    }
}

/// A 版の名前を受ける関数の印。
pub struct Ansi;

/// W 版の名前を受ける関数の印。
pub struct Wide;

/// 関数の名前の引数の文字の形。
pub trait Letters {
    /// 番地 `at` の名前。
    fn text(at: Va) -> Text;
}

impl Letters for Ansi {
    fn text(at: Va) -> Text {
        Text::Ansi(at)
    }
}

impl Letters for Wide {
    fn text(at: Va) -> Text {
        Text::Wide(at)
    }
}

/// ファイル全体を読めなかった理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unopened {
    /// 名前が道筋にならない。最後のエラーは道筋を作る側が置いた。
    Unnamed,
    /// 中身が無い。
    Empty,
    /// ファイルが無い。
    Missing,
    /// 途中のフォルダが無い。
    NoDirectory,
    /// 他が共有を許さずに開いている。
    Shared,
    /// 開けないもの。
    Denied,
}

impl Unopened {
    const ALL: [Unopened; 6] = [Unopened::Unnamed, Unopened::Empty, Unopened::Missing, Unopened::NoDirectory, Unopened::Shared, Unopened::Denied];

    /// [`super::Need::Read`] の答えの値。読めた答えの 0 と重ならない。
    ///
    /// # 契約
    /// - 後: 0 でなく、理由ごとに違う @test(tests::each_failure_keeps_its_reason)
    #[must_use]
    pub const fn code(self) -> u32 {
        match self {
            Unopened::Unnamed => 1,
            Unopened::Empty => 2,
            Unopened::Missing => 3,
            Unopened::NoDirectory => 4,
            Unopened::Shared => 5,
            Unopened::Denied => 6,
        }
    }

    /// 呼び出しの答え。
    ///
    /// d3dx は空のファイルを割り付けられず、ERROR_INVALID_HANDLE を残して D3DERR_INVALIDCALL を返す。他は D3DXERR_INVALIDDATA。
    ///
    /// # 契約
    /// - 後: 理由の最後のエラーと HRESULT @test(tests::each_failure_keeps_its_reason)
    #[must_use]
    pub const fn answer(self) -> Answer {
        match self {
            Unopened::Unnamed => Answer::new(INVALIDDATA),
            Unopened::Empty => Answer::fail(WinError::INVALID_HANDLE, INVALIDCALL),
            Unopened::Missing => Answer::fail(WinError::FILE_NOT_FOUND, INVALIDDATA),
            Unopened::NoDirectory => Answer::fail(WinError::PATH_NOT_FOUND, INVALIDDATA),
            Unopened::Shared => Answer::fail(WinError::SHARING_VIOLATION, INVALIDDATA),
            Unopened::Denied => Answer::fail(WinError::ACCESS_DENIED, INVALIDDATA),
        }
    }
}

/// [`super::Need::Read`] の答え。読めたら中身、読めなければ呼び出しの答え。
///
/// # 契約
/// - 拒む: 頼みに無い値と、中身の無い成功は `Broken`
/// - 後: 中身か、理由の答え @test(tests::each_failure_keeps_its_reason)
pub(crate) fn opened(reply: Returned) -> Result<Result<Vec<u8>, Answer>, Halt> {
    if reply.value == 0 {
        return reply.blocks.into_iter().next().map(Ok).ok_or(Halt::Broken(Broken::State("読んだファイルの中身が戻っていない")));
    }
    let why = Unopened::ALL.into_iter().find(|why| why.code() == reply.value);
    why.map(|why| Err(why.answer())).ok_or(Halt::Broken(Broken::State("知らないファイルの読み込みの答え")))
}

/// [`super::Need::Resource`] の答えの、資源の中身の番地と大きさ。引けなければ `None`。
///
/// # 契約
/// - 拒む: 大きさの戻っていない番地は `Broken`
/// - 後: 番地 0 は `None` @test(tests::a_resource_has_a_place_and_a_size)
pub(crate) fn found(reply: &Returned) -> Result<Option<(Va, u32)>, Halt> {
    if reply.value == 0 {
        return Ok(None);
    }
    let size = reply.blocks.first().and_then(|block| <[u8; 4]>::try_from(block.as_slice()).ok());
    let size = size.ok_or(Halt::Broken(Broken::State("引いた資源の大きさが戻っていない")))?;
    Ok(Some((Va::new(reply.value), u32::from_le_bytes(size))))
}

#[cfg(test)]
mod tests;
