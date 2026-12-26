//! 描く先と文脈の答え: 画素の形式の選び、面の入れ替え、重ねの面、文脈の作り方と扱い。描く先の番号はホストの型で、引数にする。
//!
//! 全て Windows 実機 (guest/pixopen.golden・guest/pixfmt.golden・guest/wglctx.golden) で測った。docs/measured/opengl32.md。

use sake_save::Save;

use crate::format::{Buffers, COUNT, DESCRIPTOR_LEN, Number, Wanted};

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
    /// 別のスレッドの今の文脈からの wglCopyContext。
    CopyFromOtherThread,
    /// 同じ文脈どうしの wglShareLists (Windows は落ちる)。
    ShareWithItself,
}

/// ウィンドウのハンドル。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Save)]
#[save(transparent)]
pub struct WindowHandle(pub u32);

/// メモリ DC のハンドル。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Save)]
#[save(transparent)]
pub struct DcHandle(pub u32);

/// 描く先。形式は、ウィンドウならウィンドウごと、メモリ DC なら DC ごと (選ぶビットマップを替えても残る) に覚える。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Save)]
pub enum Target {
    /// ウィンドウ。
    #[save(1)]
    Window(#[save(1)] WindowHandle),
    /// メモリ DC。
    #[save(2)]
    Memory(#[save(1)] DcHandle),
    /// 画面。
    #[save(3)]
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
        size: (u32, u32),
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
    ///
    /// 篩型で絞らない: 値はどの値でも (写すだけ)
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
/// - 変える: listed
///
/// 篩型で絞らない: ゲストの渡すどの値でも (範囲の外は 0 で答える)
#[flux_rs::spec(fn(&mut bool, &Aim, Described, bool) -> (Answer, Option<[u8; _]>))]
#[must_use]
pub const fn describe(listed: &mut bool, aim: &Aim, Described { index, size }: Described, out: bool) -> (Answer, Option<[u8; DESCRIPTOR_LEN]>) {
    match aim {
        Aim::NotDc => return (Answer::fail(Refused::InvalidHandle), None),
        Aim::Ended => return (Answer::fail(Refused::NotSupported), None),
        Aim::Live { .. } => {}
    }
    let counted = Answer { value: COUNT, error: listing_error(*listed) };
    *listed = true;
    if !out {
        return (counted, None);
    }
    match Number::new(index) {
        Some(number) if size >= DESCRIPTOR_BYTES => (counted, Some(number.format().descriptor())),
        Some(_) if size == 0 => (counted, None),
        Some(_) | None => (Answer::fail(Refused::InvalidParameter), None),
    }
}

/// 求め `wanted` に最も近い形式を選ぶ (ChoosePixelFormat)。
///
/// # 契約
/// - 拒む: 消した DC は測っていないので [`Unmeasured::EndedDc`]
/// - 後: 形式の番号。DC でなければ 0 と ERROR_INVALID_HANDLE @kani(gl_format_chosen) @test(sake::guests pixfmt::the_default_host_matches_windows)
/// - 変える: listed
/// - 失敗: 何も変えない
pub fn choose(listed: &mut bool, aim: &Aim, wanted: Wanted) -> Result<Answer, Unmeasured> {
    match aim {
        Aim::NotDc => Ok(Answer::fail(Refused::InvalidHandle)),
        Aim::Ended => Err(Unmeasured::EndedDc),
        Aim::Live { .. } => {
            let answer = Answer { value: wanted.choose().get(), error: listing_error(*listed) };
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
    To(Target, (u32, u32)),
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

/// 描く先の今の様子。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Seen {
    /// 生きている描く先。
    Live {
        /// 描く先。
        target: Target,
        /// 色のビット数。
        depth: u32,
        /// 選んだ形式。
        chosen: Option<Number>,
        /// 文脈を今のものにしたことがあるか (面を作ってあるか)。
        linked: bool,
    },
    /// 消した DC。
    Ended,
    /// DC でない。
    NotDc,
}

impl Seen {
    /// 描く先の形式を選ぶ答えと、新しく残す形式。`error` は、番号を調べる前の最後のエラー。
    ///
    /// # 契約
    /// - 拒む: 消した DC は測っていないので [`Unmeasured::EndedDc`]
    /// - 後: 選べたら 1。同じ形式をもう一度選んでも 1。DC でなければ ERROR_INVALID_HANDLE、番号の外は ERROR_INVALID_PARAMETER、違う形式を選んだ後は ERROR_INVALID_PIXEL_FORMAT、ウィンドウに描けない形式は ERROR_INVALID_FLAGS、色のビット数の違うビットマップは ERROR_INVALID_FUNCTION で 0。ビットマップに描けない形式は `error` のまま 0 @kani(gl_format_kept) @test(sake::guests pixopen::the_default_host_matches_windows) @test(sake::guests pixfmt::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: ゲストの渡すどの番号でも (範囲の外は 0 で答える)
        pub fn settle(self, index: u32, error: Option<Refused>) -> Result<(Answer, Option<(Target, Number)>), Unmeasured> {
        let (target, depth, chosen) = match self {
            Seen::NotDc => return Ok((Answer::fail(Refused::InvalidHandle), None)),
            Seen::Ended => return Err(Unmeasured::EndedDc),
            Seen::Live { target, depth, chosen, .. } => (target, depth, chosen),
        };
        let Some(number) = Number::new(index) else { return Ok((Answer::fail(Refused::InvalidParameter), None)) };
        if let Some(chosen) = chosen {
            return Ok((if chosen == number { Answer { value: 1, error } } else { Answer::fail(Refused::InvalidPixelFormat) }, None));
        }
        let format = number.format();
        Ok(match target {
            Target::Window(_) | Target::Screen if !format.draws_to_window() => (Answer::fail(Refused::InvalidFlags), None),
            Target::Memory(_) if !format.draws_to_bitmap() => (Answer { value: 0, error }, None),
            Target::Memory(_) if u32::from(format.color.bits()) != depth => (Answer::fail(Refused::InvalidFunction), None),
            Target::Window(_) | Target::Screen | Target::Memory(_) => (Answer { value: 1, error }, Some((target, number))),
        })
    }

    /// 表と裏の面を入れ替える (SwapBuffers)。裏の面があるのは、二枚の面の形式で文脈を今のものにしたことのあるウィンドウ。
    ///
    /// # 契約
    /// - 拒む: 消した DC は測っていないので `None`
    /// - 後: メモリ DC は 1、裏の面のあるウィンドウは入れ替えて 1、無いウィンドウは 0。形式を選んでいないウィンドウと DC でないハンドルは 0 と ERROR_INVALID_HANDLE @kani(gl_format_swaps) @test(sake::guests pixopen::the_default_host_matches_windows) @test(sake::guests wglctx::the_default_host_matches_windows)
    #[must_use]
    pub const fn swap(self) -> Option<Answer> {
        match self {
            Seen::Live { target: Target::Memory(_), .. } => Some(Answer::quiet(1)),
            Seen::Live { chosen: Some(number), linked, .. } => Some(Answer::quiet(if linked && matches!(number.format().buffers, Buffers::Double) { 1 } else { 0 })),
            Seen::Live { chosen: None, .. } | Seen::NotDc => Some(Answer::fail(Refused::InvalidHandle)),
            Seen::Ended => None,
        }
    }

    /// 主の面を入れ替えると、裏の面を写すことになる描く先。
    ///
    /// # 契約
    /// - 拒む: 主の面を求めないか、裏の面のあるウィンドウか画面でなければ `None`
    /// - 後: 描く先。このとき [`Seen::swap`] も [`Seen::swap_layers`] も 1 @kani(gl_format_swaps) @test(sake::guests glshare::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: ゲストの渡すどのビットでも (主の面だけを見る)
    #[must_use]
    pub const fn turned(self, planes: u32) -> Option<Target> {
        match self {
            Seen::Live { target: target @ (Target::Window(_) | Target::Screen), chosen: Some(number), linked: true, .. } if planes & MAIN_PLANE != 0 && matches!(number.format().buffers, Buffers::Double) => Some(target),
            Seen::Live { .. } | Seen::Ended | Seen::NotDc => None,
        }
    }

    /// 重ねの面 `planes` の入れ替え (wglSwapLayerBuffers)。重ねの面は無いので、主の面を求めなければ何もしない。
    ///
    /// # 契約
    /// - 拒む: 消した DC は測っていないので `None`
    /// - 後: 主の面 (1 のビット) を求めなければ 1、求めれば [`Seen::swap`] の値。形式を選んでいなければ (メモリ DC も DC でないハンドルも) 最後のエラーを変えずに 0 @kani(gl_format_swaps) @test(sake::guests wglctx::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: ゲストの渡すどのビットでも (主の面だけを見る)
    #[must_use]
    pub const fn swap_layers(self, planes: u32) -> Option<Answer> {
        match self {
            Seen::Live { chosen: Some(_), .. } if planes & MAIN_PLANE == 0 => Some(Answer::quiet(1)),
            Seen::Live { chosen: Some(_), .. } | Seen::Ended => self.swap(),
            Seen::Live { chosen: None, .. } | Seen::NotDc => Some(Answer::quiet(0)),
        }
    }

    /// wglSwapMultipleBuffers の一つの DC の入れ替え。
    ///
    /// # 契約
    /// - 拒む: 消した DC は測っていないので `None`
    /// - 後: メモリ DC は 1、形式を選んだウィンドウは [`Seen::swap_layers`] の値、選んでいなければ 0。DC でないハンドルは 0 と ERROR_INVALID_HANDLE @kani(gl_format_swaps) @test(sake::guests wglctx::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: ゲストの渡すどのビットでも (主の面だけを見る)
    #[must_use]
    pub const fn swap_one(self, planes: u32) -> Option<Answer> {
        match self {
            Seen::Live { target: Target::Memory(_), .. } | Seen::NotDc => self.swap(),
            Seen::Live { .. } | Seen::Ended => self.swap_layers(planes),
        }
    }

    /// 重ねの面 `plane` の説明 (wglDescribeLayerPlane) の答え。
    ///
    /// # 契約
    /// - 後: いつも 0。DC でなければ ERROR_INVALID_HANDLE、形式の番号の外と主の面でない番号は ERROR_INVALID_PARAMETER、主の面なら最後のエラーは変えない @kani(gl_layer_planes) @test(sake::guests wglctx::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: ゲストの渡すどの番号でも
    #[must_use]
    pub const fn described(self, index: u32, plane: i32) -> Answer {
        match self {
            Seen::NotDc => Answer::fail(Refused::InvalidHandle),
            Seen::Live { .. } | Seen::Ended if Number::new(index).is_some() && plane == 0 => Answer::quiet(0),
            Seen::Live { .. } | Seen::Ended => Answer::fail(Refused::InvalidParameter),
        }
    }

    /// 作る文脈の描く先と形式。作れなければ最後のエラー。
    ///
    /// # 契約
    /// - 拒む: 消した DC は測っていないので `None`
    /// - 後: 選んだ形式の文脈を作る。DC でなければ ERROR_INVALID_HANDLE、形式を選んでいなければ ERROR_INVALID_PIXEL_FORMAT @kani(gl_context_starts) @test(sake::guests wglctx::the_default_host_matches_windows)
    #[must_use]
    pub const fn start(self) -> Option<Result<(Target, Number), Refused>> {
        match self {
            Seen::Live { target, chosen: Some(number), .. } => Some(Ok((target, number))),
            Seen::Live { chosen: None, .. } => Some(Err(Refused::InvalidPixelFormat)),
            Seen::NotDc => Some(Err(Refused::InvalidHandle)),
            Seen::Ended => None,
        }
    }

    /// 重ねの面 `plane` の文脈を作る (wglCreateLayerContext) 答え。
    ///
    /// # 契約
    /// - 拒む: 主の面か、形式を選んでいない描く先なら `None` (wglCreateContext と同じ)
    /// - 後: いつも 0 で、上の面だけが ERROR_INVALID_PARAMETER を残す @kani(gl_layer_planes) @test(sake::guests wglctx::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: ゲストの渡すどの番号でも
    #[must_use]
    pub const fn layer(self, plane: i32) -> Option<Answer> {
        match self {
            Seen::Live { chosen: Some(_), .. } if plane < 0 => Some(Answer::quiet(0)),
            Seen::Live { chosen: Some(_), .. } if plane > 0 => Some(Answer::fail(Refused::InvalidParameter)),
            Seen::Live { .. } | Seen::Ended | Seen::NotDc => None,
        }
    }

    /// 重ねの面 `plane` の色表の関数の答え。
    ///
    /// # 契約
    /// - 後: いつも 0。形式を選んだ DC の主の面でない番号だけが、最後のエラーを ERROR_INVALID_PARAMETER にする @kani(gl_layer_planes) @test(sake::guests wglctx::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: ゲストの渡すどの番号でも
    #[must_use]
    pub const fn palette(self, plane: i32) -> Answer {
        match self {
            Seen::Live { chosen: Some(_), .. } if plane != 0 => Answer::fail(Refused::InvalidParameter),
            Seen::Live { .. } | Seen::Ended | Seen::NotDc => Answer::quiet(0),
        }
    }
}
