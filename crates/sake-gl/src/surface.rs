//! 描く先と文脈の答え: 画素の形式の選び、面の入れ替え、重ねの面、文脈の作り方と扱い。描く先の番号はホストの型で、引数にする。
//!
//! 全て Windows 実機 (guest/pixopen.golden・guest/pixfmt.golden・guest/wglctx.golden) で測った。docs/measured/opengl32.md。

use sake_save::Save;

use crate::format::{Buffers, DESCRIPTOR_LEN, List, Number, Wanted};

mod seen;

pub use seen::Seen;

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// 入れ替える面のビットのうち、主の面。
pub const MAIN_PLANE: u32 = 1;
/// PIXELFORMATDESCRIPTOR の大きさ。
const DESCRIPTOR_BYTES: u32 = 40;
const _: () = assert!(DESCRIPTOR_LEN == 40, "DESCRIPTOR_BYTES と同じ大きさ");

/// 失敗した呼び出しが最後のエラーにするもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// ERROR_INVALID_HANDLE。
    InvalidHandle,
    /// ERROR_NOT_SUPPORTED。
    NotSupported,
    /// ERROR_INVALID_PARAMETER。
    InvalidParameter,
    /// ERROR_INVALID_PIXEL_FORMAT。
    InvalidPixelFormat,
    /// ERROR_INVALID_FLAGS。
    InvalidFlags,
    /// ERROR_INVALID_FUNCTION。
    InvalidFunction,
    /// ERROR_BUSY。
    Busy,
    /// 消した DC に文脈をつなぐときの番号。
    EndedDc,
}

/// Windows で測っていないので答えを決められない使い方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unmeasured {
    /// 消した DC か、破棄したウィンドウの DC。
    EndedDc,
    /// ドライバーの複数の標本か 8 ビットより深い色の形式を描く先に選ぶこと。
    UndrawnFormat,
    /// 別のスレッドの今の文脈からの wglCopyContext。
    CopyFromOtherThread,
    /// 同じ文脈どうしの wglShareLists (Windows は落ちる)。
    ShareWithItself,
}

/// ウィンドウのハンドル。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Save)]
pub struct WindowHandle(pub u32);

/// メモリ DC のハンドル。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Save)]
pub struct DcHandle(pub u32);

/// 描く先。形式は、ウィンドウならウィンドウごと、メモリ DC なら DC ごと (選ぶビットマップを替えても残る) に覚える。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Save)]
pub enum Target {
    /// ウィンドウ。
    Window(WindowHandle),
    /// メモリ DC。
    Memory(DcHandle),
    /// 画面。
    Screen,
}

/// 渡された DC が何か。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Aim {
    /// 使える DC。`depth` はメモリ DC の DIB の色のビット数 (DIB でなければ 1)、`size` は描く先の幅と高さ。
    Live {
        /// 描く先。
        target: Target,
        /// 色のビット数。
        depth: u32,
        /// 描く先の幅と高さ。
        size: sake_geom::Size<u32>,
    },
    /// DeleteDC で消した DC か、破棄したウィンドウの DC。
    Ended,
    /// DC でないハンドル (NULL も)。
    NotDc,
}

/// 関数の値と最後のエラー (`None` なら変えない)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Answer {
    /// 関数の値。
    pub value: u32,
    /// 最後のエラー。
    pub error: Option<Refused>,
}

impl Answer {
    /// 最後のエラーを変えずに `value` を返す答え。
    ///
    /// # 契約
    /// - 後: 値は `value`、エラーは `None` @test(sake::guests pixopen::the_default_host_matches_windows)
    #[must_use]
    pub const fn quiet(value: u32) -> Answer {
        Answer { value, error: None }
    }

    /// 最後のエラーを `error` にして 0 を返す答え。
    ///
    /// # 契約
    /// - 後: 値は 0、エラーは `error` @test(sake::guests pixopen::the_default_host_matches_windows)
    #[must_use]
    pub const fn fail(error: Refused) -> Answer {
        Answer { value: 0, error: Some(error) }
    }
}

/// 形式の並びを使った成功の答えに残る最後のエラー。`listed` は、もう並びを使ったか。
///
/// # 契約
/// - 拒む: もう並びを使ってあれば `None`
/// - 後: 使っていなければ ERROR_INVALID_PARAMETER @kani(gl_format_answers) @test(sake::guests pixopen::the_default_host_matches_windows)
#[must_use]
pub const fn listing_error(listed: bool) -> Option<Refused> {
    if listed { None } else { Some(Refused::InvalidParameter) }
}

/// DescribePixelFormat に渡す番号と入れ物の大きさ。
#[derive(Clone, Copy, Debug)]
pub struct Described {
    /// 形式の番号。
    pub index: u32,
    /// 入れ物のバイト数。
    pub size: u32,
    /// 番号の一覧。
    pub list: List,
}

/// 使わせる相手の様子。
#[derive(Clone, Copy, Debug)]
pub struct Sharing {
    /// 両方が文脈のハンドルか。
    pub known: bool,
    /// 同じ文脈か。
    pub same: bool,
    /// 写し先がもう他の文脈と組になっているか、名前の付いたテクスチャを持つか。
    pub joined: bool,
}

/// 形式の番号 `index` を調べる (DescribePixelFormat)。答えと、入れ物に書くバイト。
///
/// # 契約
/// - 後: 形式の数と、大きさが 40 以上なら書く 40 バイト。大きさ 0 は書かない。入れ物が無ければ番号を見ずに形式の数。DC でなければ ERROR_INVALID_HANDLE、消した DC は ERROR_NOT_SUPPORTED、番号の外と 1 から 39 の大きさは ERROR_INVALID_PARAMETER で 0 @kani(gl_format_answers) @test(sake::guests pixopen::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut bool, &Aim, Described, bool) -> (Answer, Option<[u8; _]>))]
#[must_use]
pub const fn describe(listed: &mut bool, aim: &Aim, Described { index, size, list }: Described, out: bool) -> (Answer, Option<[u8; DESCRIPTOR_LEN]>) {
    match aim {
        Aim::NotDc => return (Answer::fail(Refused::InvalidHandle), None),
        Aim::Ended => return (Answer::fail(Refused::NotSupported), None),
        Aim::Live { .. } => {}
    }
    let counted = Answer { value: list.count(), error: listing_error(*listed) };
    *listed = true;
    if !out {
        return (counted, None);
    }
    match Number::listed(list, index) {
        Some(number) if size >= DESCRIPTOR_BYTES => (counted, Some(number.descriptor())),
        Some(_) if size == 0 => (counted, None),
        Some(_) | None => (Answer::fail(Refused::InvalidParameter), None),
    }
}

/// 求め `wanted` に最も近い形式を選ぶ (ChoosePixelFormat)。
///
/// # 契約
/// - 拒む: 消した DC は測っていないので [`Unmeasured::EndedDc`]
/// - 後: 形式の番号。DC でなければ 0 と ERROR_INVALID_HANDLE @kani(gl_format_chosen) @test(sake::guests pixfmt::the_default_host_matches_windows)
pub fn choose(listed: &mut bool, aim: &Aim, (wanted, list): (Wanted, List)) -> Result<Answer, Unmeasured> {
    match aim {
        Aim::NotDc => Ok(Answer::fail(Refused::InvalidHandle)),
        Aim::Ended => Err(Unmeasured::EndedDc),
        Aim::Live { .. } => {
            let answer = Answer { value: wanted.chosen_from(list).get(), error: listing_error(*listed) };
            *listed = true;
            Ok(answer)
        }
    }
}

/// 呼び出したスレッドから見た、文脈の使われ方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Usage {
    /// どのスレッドの今の文脈でもない。
    Free,
    /// 呼び出したスレッドの今の文脈。
    Here,
    /// 別のスレッドの今の文脈。
    Elsewhere,
}

/// wglMakeCurrent のつなぎ方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Link {
    /// 描く先につなぐ (描く先と、その幅と高さ)。
    To(Target, sake_geom::Size<u32>),
    /// つながずに答える。
    Refused(Answer),
    /// 測っていない組 (ウィンドウの文脈とメモリ DC、またはその逆)。
    OtherSurface,
}

/// 描く先 `aim` と、文脈の `held` (形式と、メモリ DC の文脈か) をつなげるか。`chosen` は描く先の形式、`busy` は別のスレッドの
/// 今の文脈か。
///
/// # 契約
/// - 後: 形式と描く先の種類の合う文脈だけをつなぐ。使われている文脈は ERROR_BUSY、DC か文脈でなければ ERROR_INVALID_HANDLE、形式が違えば ERROR_INVALID_PIXEL_FORMAT @kani(gl_context_links) @test(sake::guests wglctx::the_default_host_matches_windows)
#[must_use]
pub fn link(aim: Aim, held: Option<(Number, bool)>, chosen: Option<Number>, busy: bool) -> Link {
    match (aim, held) {
        (Aim::Live { .. } | Aim::Ended, _) if busy => Link::Refused(Answer::fail(Refused::Busy)),
        (Aim::Live { target, size, .. }, Some((format, memory))) => {
            if chosen != Some(format) {
                Link::Refused(Answer::fail(Refused::InvalidPixelFormat))
            } else if memory == matches!(target, Target::Memory(_)) {
                Link::To(target, size)
            } else {
                Link::OtherSurface
            }
        }
        (Aim::Live { .. } | Aim::Ended | Aim::NotDc, _) => Link::Refused(Answer::fail(Refused::InvalidHandle)),
    }
}

/// 使われ方が `usage` の文脈 (`known` は文脈のハンドルか) を消す答え。
///
/// # 契約
/// - 後: 別のスレッドの今の文脈は ERROR_BUSY、文脈でないハンドルは ERROR_INVALID_HANDLE で 0、他は 1 @kani(gl_context_ends) @test(sake::guests wglctx::the_default_host_matches_windows)
#[must_use]
pub const fn deleted(usage: Usage, known: bool) -> Answer {
    match usage {
        Usage::Elsewhere => Answer::fail(Refused::Busy),
        Usage::Free | Usage::Here => {
            if known { Answer::quiet(1) } else { Answer::fail(Refused::InvalidHandle) }
        }
    }
}

/// 文脈から文脈へ写す答え。文脈でないハンドルは `None`。
///
/// # 契約
/// - 拒む: 別のスレッドの今の文脈から写すことは測っていないので [`Unmeasured`]
/// - 後: 写せるなら 1。文脈でないハンドルと、使われている写し先は 0 と ERROR_INVALID_HANDLE @kani(gl_context_ends) @test(sake::guests wglctx::the_default_host_matches_windows)
pub const fn copied(from: Option<Usage>, to: Option<Usage>) -> Result<Answer, Unmeasured> {
    match (from, to) {
        (Some(Usage::Free | Usage::Here), Some(Usage::Free)) => Ok(Answer::quiet(1)),
        (Some(Usage::Elsewhere), Some(Usage::Free)) => Err(Unmeasured::CopyFromOtherThread),
        (Some(_) | None, Some(Usage::Here | Usage::Elsewhere) | None) | (None, Some(Usage::Free)) => Ok(Answer::fail(Refused::InvalidHandle)),
    }
}

/// リストとテクスチャを使わせる答え。`known` は両方が文脈のハンドルか、`same` は同じ文脈か、`joined` は写し先がもう他の文脈と
/// 組になっているか、名前の付いたテクスチャを持つか。
///
/// # 契約
/// - 拒む: 同じ文脈どうしは Windows が落ちるので [`Unmeasured`]
/// - 後: 使わせられるなら 1。文脈でないハンドルは ERROR_INVALID_HANDLE、組になっている写し先は ERROR_INVALID_PARAMETER で 0 @kani(gl_context_ends) @test(sake::guests wglctx::the_default_host_matches_windows)
pub const fn shared(Sharing { known, same, joined }: Sharing) -> Result<Answer, Unmeasured> {
    if !known {
        Ok(Answer::fail(Refused::InvalidHandle))
    } else if same {
        Err(Unmeasured::ShareWithItself)
    } else if joined {
        Ok(Answer::fail(Refused::InvalidParameter))
    } else {
        Ok(Answer::quiet(1))
    }
}
