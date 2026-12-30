//! ゲストの作った源が向きを変えた写し (IWICBitmapSourceTransform) を持つときの向きの変換。
//!
//! 全て Windows 実機 (guest/wicturned.golden) で測った。
//! - 初期化は、源とその写しのインターフェイスに参照を足し、向きの指定の語をそのまま渡して DoesSupportTransform を尋ねる。できると
//!   答えれば大きさを聞き、形式は聞かずに終える。断られるか大きさが取れなければ、画素を読む道 ([`super`]) に移る。
//! - 画素の写しは、毎回源の形式を聞いてから写しのインターフェイスの CopyPixels を呼び、呼んだ側の矩形・行の幅・置き場を
//!   そのまま渡して、答えをそのまま返す。

pub use sake_windowscodecs_core::foreign::Direct;
use sake_save::Save;

use sake::guest::Va;
use sake::win::Reply;
use sake::win::callback::Arg;
use sake::win::ctx::Ctx;
use sake::win::state;

use super::super::Windowscodecs;
use super::super::objects::{Halt, given};
use super::{
    Call, COPY_PALETTE, GET_PIXEL_FORMAT, asked, failed, passed,
};

/// IWICBitmapSourceTransform::CopyPixels。
pub(super) const TURNED_COPY: u32 = 3;

/// 源を呼んだ後の続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Step {
    /// 写しの前に形式を聞いた。
    Format(Copying),
}

/// 形式を聞いた後で行う写し。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Copying {
    /// 向きの変換。
    direct: Direct,
    /// 呼んだ側の矩形の番地 (NULL もそのまま渡す)。
    rect: u32,
    /// 行の幅。
    stride: u32,
    /// 置き場の大きさ。
    bytes: u32,
    /// 置き場。
    out: u32,
}

/// 続き `step` を付けて `source` の `slot` 番目の方法を呼ぶ。
///
/// # 契約
/// - 拒む: [`asked`] の拒むもの
/// - 後: 方法の呼び出し @test(sake::guests wicturned::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 表を読むために借りる
fn then(ctx: &mut Ctx<'_, '_, Windowscodecs>, source: u32, slot: u32, args: Vec<Arg>, step: Step) -> Result<Reply, Halt> {
    asked(ctx, source, slot, args, super::Step::Direct(step))
}

/// 源を呼んで戻った続き。
///
/// # 契約
/// - 前: `contents` は渡した場所の今の中身 @caller
/// - 拒む: 源の形式の答えの失敗はそのまま返す
/// - 後: 写しのインターフェイスの CopyPixels の呼び出し @test(sake::guests wicturned::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 表を読むために借りる
pub(super) fn returned(ctx: &mut Ctx<'_, '_, Windowscodecs>, step: Step, result: u32, contents: &[Vec<u8>]) -> Result<Reply, Halt> {
    match step {
        Step::Format(copying) => {
            if failed(result) {
                return Ok(Reply::Return(result));
            }
            copied(ctx, copying, contents)
        }
    }
}

/// 写しのインターフェイスの CopyPixels を呼び、その答えをそのまま返す。
///
/// # 契約
/// - 拒む: 源の表を読めなければ access violation、形式を渡した場所が無ければ `End`
/// - 後: 呼び出し @test(sake::guests wicturned::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 表を読むために借りる
fn copied(ctx: &mut Ctx<'_, '_, Windowscodecs>, copying: Copying, contents: &[Vec<u8>]) -> Result<Reply, Halt> {
    let Copying { direct, rect, stride, bytes, out } = copying;
    let Some(format) = contents.first() else { return Err(state("GetPixelFormat に渡した場所").into()) };
    let args = vec![
        Arg::Value(rect),
        Arg::Value(direct.size.width),
        Arg::Value(direct.size.height),
        Arg::Block(format.clone()),
        Arg::Value(direct.options),
        Arg::Value(stride),
        Arg::Value(bytes),
        Arg::Value(out),
    ];
    passed(ctx, direct.transform, TURNED_COPY, args)
}

/// 絵の源の方法の答え。
///
/// # 契約
/// - 拒む: CopyPixels の置き場の NULL は E_INVALIDARG (矩形も行の幅も見ない)。他の方法の出力先とパレットの NULL も E_INVALIDARG
/// - 後: 大きさは初期化のときのもの。形式・パレットは源の方法そのもの、解像度は縦横を入れ替えるなら出力先も入れ替える @test(sake::guests wicturned::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 表を読むために借りる
pub(super) fn answered(ctx: &mut Ctx<'_, '_, Windowscodecs>, direct: Direct, call: Call) -> Result<Reply, Halt> {
    let source = direct.source;
    match call {
        Call::Palette(palette) => {
            given(palette)?;
            passed(ctx, source, COPY_PALETTE, vec![Arg::Value(palette.get())])
        }
        Call::Pixels(rect, stride, bytes, out) => {
            given(Va::new(out))?;
            let copying = Copying { direct, rect: rect.get(), stride, bytes, out };
            then(ctx, source, GET_PIXEL_FORMAT, vec![Arg::Block(vec![0; 16])], Step::Format(copying))
        }
    }
}
