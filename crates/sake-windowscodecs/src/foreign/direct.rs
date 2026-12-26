//! ゲストの作った源が向きを変えた写し (IWICBitmapSourceTransform) を持つときの向きの変換。
//!
//! 全て Windows 実機 (guest/wicturned.golden) で測った。
//! - 初期化は、源とその写しのインターフェイスに参照を足し、向きの指定の語をそのまま渡して DoesSupportTransform を尋ねる。できると
//!   答えれば大きさを聞き、形式は聞かずに終える。断られるか大きさが取れなければ、画素を読む道 ([`super`]) に移る。
//! - 画素の写しは、毎回源の形式を聞いてから写しのインターフェイスの CopyPixels を呼び、呼んだ側の矩形・行の幅・置き場を
//!   そのまま渡して、答えをそのまま返す。

use sake_image::{Size, Turn};
use sake_save::Save;

use sake::guest::Va;
use sake::win::Reply;
use sake::win::callback::Arg;
use sake::win::ctx::Ctx;
use sake::win::ole32::com::S_OK;
use sake::win::series::{self, Method};
use sake::win::state;

use super::super::Windowscodecs;
use super::super::objects::{Halt, Object, given};
use super::{
    ADD_REF, Call, COPY_PALETTE, GET_PIXEL_FORMAT, Start, asked, failed, passed, size_in, sized, told_size,
};

/// IWICBitmapSourceTransform::CopyPixels。
pub(super) const TURNED_COPY: u32 = 3;
/// IWICBitmapSourceTransform::DoesSupportTransform。
const SUPPORTS: u32 = 6;

/// ゲストの作った源の、向きを変えた写しの上の向きの変換。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Direct {
    /// 源 (参照を一つ持つ)。
    #[save(1)]
    source: u32,
    /// 源の向きを変えた写しのインターフェイス (参照を一つ持つ)。
    #[save(2)]
    transform: u32,
    /// 向きの指定の語 (写しのたびにそのまま渡す)。
    #[save(3)]
    options: u32,
    /// 向き。
    #[save(4)]
    turn: Turn,
    /// 向きを変えた大きさ。
    #[save(5)]
    size: Size,
}

impl Direct {
    /// 大きさの変換が、頼んだ大きさ `size` を写しのインターフェイスに任せる物 (向きは変えない)。
    ///
    /// # 契約
    /// - 後: 向きの指定は 0 @test(sake::guests wicshrunk::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: どの値でも (写すだけ)
    pub(super) const fn fitted(source: u32, transform: u32, size: Size) -> Direct {
        Direct { source, transform, options: 0, turn: Turn::of_options(0), size }
    }

    /// 物を消すときに参照を返すポインタを、返す順に。
    ///
    /// # 契約
    /// - 後: 源、写しのインターフェイスの順 @test(sake::guests wicturned::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 物はどれでも (写すだけ)
    pub(super) const fn held(&self) -> [u32; 2] {
        [self.source, self.transform]
    }
}

/// 源を呼んだ後の続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Step {
    /// 源に参照を足した。
    #[save(1)]
    SourceHeld(#[save(1)] Start),
    /// 写しのインターフェイスに参照を足した。
    #[save(2)]
    TransformHeld(#[save(1)] Start),
    /// DoesSupportTransform を尋ねた。
    #[save(3)]
    Supports(#[save(1)] Start),
    /// 大きさを聞いた。
    #[save(4)]
    Sized(#[save(1)] Start),
    /// 写しの前に形式を聞いた。
    #[save(5)]
    Format(#[save(1)] Copying),
}

/// 形式を聞いた後で行う写し。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Copying {
    /// 向きの変換。
    #[save(1)]
    direct: Direct,
    /// 呼んだ側の矩形の番地 (NULL もそのまま渡す)。
    #[save(2)]
    rect: u32,
    /// 行の幅。
    #[save(3)]
    stride: u32,
    /// 置き場の大きさ。
    #[save(4)]
    bytes: u32,
    /// 置き場。
    #[save(5)]
    out: u32,
}

/// 続き `step` を付けて `source` の `slot` 番目の方法を呼ぶ。
///
/// # 契約
/// - 拒む: [`asked`] の拒むもの
/// - 後: 方法の呼び出し @test(sake::guests wicturned::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 表を読むために借りる
///
/// 篩型で絞らない: 番地はどの値でも
fn then(ctx: &mut Ctx<'_, '_, Windowscodecs>, source: u32, slot: u32, args: Vec<Arg>, step: Step) -> Result<Reply, Halt> {
    asked(ctx, source, slot, args, super::Step::Direct(step))
}

/// 源が写しのインターフェイス `transform` を答えた: まず源に参照を足す。
///
/// # 契約
/// - 拒む: [`asked`] の拒むもの
/// - 後: 源の AddRef の呼び出し @test(sake::guests wicturned::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 表を読むために借りる
///
/// 篩型で絞らない: 番地はどの値でも
pub(super) fn found(ctx: &mut Ctx<'_, '_, Windowscodecs>, start: Start, transform: u32) -> Result<Reply, Halt> {
    let start = Start { transform, ..start };
    then(ctx, start.source, ADD_REF, Vec::new(), Step::SourceHeld(start))
}

/// 画素を読む道に移った後で、[`found`] の足した参照を返してから `code` を返す。写しのインターフェイスが無ければ `code` だけ。
///
/// # 契約
/// - 拒む: スレッドが無ければ `End`
/// - 後: 写しのインターフェイス、源、写しのインターフェイスの順の Release。`kept` なら先に源の AddRef @test(sake::guests wicturned::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 呼び出しの並びを作るために借りる
///
/// 篩型で絞らない: どの値でも (並べるだけ)
pub(super) fn settled(ctx: &mut Ctx<'_, '_, Windowscodecs>, start: Start, kept: bool, code: u32) -> Result<Reply, Halt> {
    let mut methods = Vec::new();
    if kept {
        methods.push(Method::add_ref(start.source));
    }
    if start.transform != 0 {
        methods.extend([Method::release(start.transform), Method::release(start.source), Method::release(start.transform)]);
    }
    Ok(series::methods(ctx, methods, code)?)
}

/// 源を呼んで戻った続き。
///
/// # 契約
/// - 前: `contents` は渡した場所の今の中身 @caller
/// - 拒む: 源の形式の答えの失敗はそのまま返す
/// - 後: 次の呼び出しか、始めの方法の答え @test(sake::guests wicturned::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 表を読むために借りる
///
/// 篩型で絞らない: ゲストの答えはどの値でも
pub(super) fn returned(ctx: &mut Ctx<'_, '_, Windowscodecs>, step: Step, result: u32, contents: &[Vec<u8>]) -> Result<Reply, Halt> {
    match step {
        Step::SourceHeld(start) => then(ctx, start.transform, ADD_REF, Vec::new(), Step::TransformHeld(start)),
        Step::TransformHeld(start) => {
            let args = vec![Arg::Value(start.options), Arg::Block(vec![0; 4])];
            then(ctx, start.transform, SUPPORTS, args, Step::Supports(start))
        }
        Step::Supports(start) => {
            let yes = contents.first().is_some_and(|answer| answer.iter().any(|byte| *byte != 0));
            if failed(result) || !yes {
                return super::formatted(ctx, start);
            }
            sized(ctx, start.source, super::Step::Direct(Step::Sized(start)))
        }
        Step::Sized(start) => {
            if failed(result) {
                return super::formatted(ctx, start);
            }
            let size = start.turn.size(size_in(contents)?);
            let Start { this, source, transform, options, turn } = start;
            super::became(ctx, this, Object::GuestDirect(Direct { source, transform, options, turn, size }))?;
            Ok(series::methods(ctx, vec![Method::release(transform)], S_OK)?)
        }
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 表を読むために借りる
///
/// 篩型で絞らない: 引数はどの値でも (渡すだけ)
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 表を読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
pub(super) fn answered(ctx: &mut Ctx<'_, '_, Windowscodecs>, direct: Direct, call: Call) -> Result<Reply, Halt> {
    let source = direct.source;
    match call {
        Call::Size(width, height) => {
            told_size(ctx, direct.size, width, height)?;
            Ok(Reply::Return(S_OK))
        }
        Call::PixelFormat(out) => {
            given(out)?;
            passed(ctx, source, GET_PIXEL_FORMAT, vec![Arg::Value(out.get())])
        }
        Call::Resolution(across, down) => super::resolved(ctx, source, direct.turn.swaps(), (across, down)),
        Call::Palette(palette) => {
            given(Va::new(palette))?;
            passed(ctx, source, COPY_PALETTE, vec![Arg::Value(palette)])
        }
        Call::Pixels(rect, stride, bytes, out) => {
            given(Va::new(out))?;
            let copying = Copying { direct, rect: rect.get(), stride, bytes, out };
            then(ctx, source, GET_PIXEL_FORMAT, vec![Arg::Block(vec![0; 16])], Step::Format(copying))
        }
    }
}
