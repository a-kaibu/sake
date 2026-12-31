//! 向きを変えた写し (IWICBitmapSourceTransform) を持つ源の上の物の CopyPixels。
//! 毎回源の形式を聞いてから写しのインターフェイスの CopyPixels を呼び、呼んだ側の矩形・行の幅・置き場をそのまま渡して、答えをそのまま返す。
//!
//! 全て Windows 実機 (guest/wicturned.golden) で測った。

use sake_core::end::Broken;
use sake_save::Save;
use sake_winapi::invoke::{Argument, Returned};
use sake_winapi::step::{Answer, Halt, Step};

use super::guest::Stepped;
use crate::guestly::called;
use super::{Next, State};
use crate::answering::given;
use crate::foreign::Direct;
use crate::guestly::failed;

/// IWICBitmapSource の GetPixelFormat の表の番号。
const GET_PIXEL_FORMAT: u32 = 4;
/// IWICBitmapSourceTransform::CopyPixels。
pub(super) const TURNED_COPY: u32 = 3;

/// 形式を聞いた後で行う写し。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Shown {
    /// 向きの変換。
    pub direct: Direct,
    /// 呼んだ側の矩形の番地 (NULL もそのまま渡す)。
    pub rect: u32,
    /// 行の幅。
    pub stride: u32,
    /// 置き場の大きさ。
    pub bytes: u32,
    /// 置き場。
    pub out: u32,
}

/// 置き場の NULL は E_INVALIDARG (矩形も行の幅も見ない)。他は源の形式を聞く。
pub(super) fn started(state: &mut State<'_>, shown: Shown) -> Stepped {
    given(shown.out)?;
    called(&mut state.guest, (shown.direct.source, state.word), GET_PIXEL_FORMAT, vec![Argument::Block(vec![0; 16])], Next::Shown(shown))
}

/// 形式を聞いた後: 源の失敗はそのまま返し、他は写しのインターフェイスの CopyPixels を呼ぶ。
pub(super) fn formatted(state: &mut State<'_>, shown: Shown, returned: &Returned) -> Stepped {
    if failed(returned.value) {
        return Ok(Step::Done(Answer::new(returned.value)));
    }
    let Shown { direct, rect, stride, bytes, out } = shown;
    let format = returned.blocks.first().ok_or(Halt::Broken(Broken::State("GetPixelFormat に渡した場所")))?;
    let args = vec![
        Argument::Value(rect),
        Argument::Value(direct.size.width),
        Argument::Value(direct.size.height),
        Argument::Block(format.clone()),
        Argument::Value(direct.options),
        Argument::Value(stride),
        Argument::Value(bytes),
        Argument::Value(out),
    ];
    called(&mut state.guest, (direct.transform, state.word), TURNED_COPY, args, Next::Passed)
}
