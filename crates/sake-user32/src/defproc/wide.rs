//! `DefWindowProcA`・`DefWindowProcW` の、32 ビットと x64 で同じ行と、幅で形の変わる構造体の読み書き ([`super`])。

use sake::end::{End, Unsupported};
use sake::guest::Va;
use sake::win::args::{Hwnd, Lparam, MessageNumber, Wparam};
use sake::win::ctx::Ctx;
use sake::win::portable::{MessageWparam, ProcedureLparam};
use sake::win::word::Word;
use sake::win::{Reply, state};
use sake_user32_core::message::narrow;
use sake_user32_core::message::passing::{Raw, Shape, read_by_user32, shape};

use super::{WM_USER, def_window_proc};
use crate::{Encoding, User};

/// x64 のプログラムが渡した構造体の、番地の 64 ビットの中身と、それを 32 ビットの形にした中身。
pub(crate) struct Copied {
    shape: Shape,
    wide: Vec<u8>,
    narrow: Vec<u8>,
}

impl Copied {
    /// 関数が 32 ビットの形で作った中身 `bytes` を、番地へ書く形にする。写しが無ければそのまま。
    ///
    /// # 契約
    /// - 拒む: 長さが違えば `End`
    /// - 後: 写しがあれば 64 ビットの形の欄へ広げたもの @test(sake::guests x64user::the_default_host_matches_windows)
    pub(crate) fn written(copied: Option<&Self>, bytes: Vec<u8>) -> Result<Vec<u8>, End> {
        let Some(copied) = copied else { return Ok(bytes) };
        let mut wide = copied.wide.clone();
        copied.shape.widened(&bytes, &mut wide).map_err(|_| state("x64 の構造体へ書き戻せない"))?;
        Ok(wide)
    }
}

/// 構造体の先頭の `N` 語。x64 のプログラムのもの (`copied`) は写しから、他は番地 `at` から読む。
///
/// # 契約
/// - 拒む: 写しが短ければ `End`。番地を読めなければ access violation の返事
/// - 後: 欄の語 @test(sake::guests window::the_default_host_matches_windows) @test(sake::guests x64user::the_default_host_matches_windows)
pub(crate) fn words<const N: usize>(ctx: &mut Ctx<'_, '_, User>, at: u32, copied: Option<&Copied>) -> Result<Result<[u32; N], Reply>, End> {
    let Some(copied) = copied else { return ctx.read_or_raise::<[u32; N]>(Va::new(at)) };
    let chunks = copied.narrow.as_chunks::<4>().0;
    let chunks = chunks.first_chunk::<N>().ok_or(state("構造体の写しが短い"))?;
    Ok(Ok(chunks.map(u32::from_le_bytes)))
}

/// WINDOWPOS の旗を読む。
pub(super) fn window_pos_flags(ctx: &mut Ctx<'_, '_, User>, lparam: u32, copied: Option<&Copied>) -> Result<Result<u32, Reply>, End> {
    Ok(words::<{ super::WINDOWPOS_WORDS }>(ctx, lparam, copied)?.map(|[.., flags]| flags))
}

/// DefWindowProc の引数。
type Args = (Hwnd, MessageNumber, MessageWparam, ProcedureLparam);

/// # 契約
/// - 拒む: [`row`] の拒むもの
/// - 後: [`row`] の A 版 @test(sake::guests wintext::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`row`] の失敗
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, MessageNumber, MessageWparam, ProcedureLparam)) -> Result<Reply, End>)]
pub(crate) fn def_window_proc_row_a(ctx: &mut Ctx<'_, '_, User>, args: Args) -> Result<Reply, End> {
    row(ctx, Encoding::Ansi, args)
}

/// # 契約
/// - 拒む: [`row`] の拒むもの
/// - 後: [`row`] の W 版 @test(sake::guests x64user::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`row`] の失敗
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, MessageNumber, MessageWparam, ProcedureLparam)) -> Result<Reply, End>)]
pub(crate) fn def_window_proc_row_w(ctx: &mut Ctx<'_, '_, User>, args: Args) -> Result<Reply, End> {
    row(ctx, Encoding::Wide, args)
}

/// 呼んだ幅の引数を 32 ビットの処理の語にして、既定の処理をする。
///
/// # 契約
/// - 拒む: [`def_window_proc`] の拒むものと、WM_USER より下のメッセージの 32 ビットに収まらない値
/// - 後: x64 の WM_USER 以上は 0。他は [`def_window_proc`]。幅で形の変わる構造体は写しを読む
///   @test(sake::guests x64user::the_default_host_matches_windows) @test(sake::guests x64window::the_default_host_matches_windows)
fn row(ctx: &mut Ctx<'_, '_, User>, encoding: Encoding, (hwnd, message, wparam, lparam): Args) -> Result<Reply, End> {
    let api = encoding.def_proc();
    let word = |value| narrow(value).map_err(|lost| End::Unsupported(Unsupported::Wide { api, lost }));
    if lparam.width == Word::Narrow {
        return def_window_proc(ctx, encoding, (hwnd, message, Wparam(word(wparam.0)?), Lparam(word(lparam.value)?)), None);
    }
    // 持ち主の定めるメッセージは、どの値でも既定の処理が読まずに 0 を返す。
    if message.0 >= WM_USER {
        return Ok(Reply::Return(0));
    }
    let raw = Raw { message: message.0, wparam: wparam.0, lparam: lparam.value };
    let themed = read_by_user32(raw).map_err(|_| state("x64 から渡すメッセージの中身の形"))?;
    let (wparam, at) = (Wparam(word(themed.wparam)?), Lparam(word(themed.lparam)?));
    let copied = match shape(raw) {
        Some(shape) => {
            let len = shape.wide_len().ok_or(state("型の表に無い構造体"))?;
            let wide = match ctx.read_vec_or_raise(Va::new(at.0), len)? {
                Ok(wide) => wide,
                Err(reply) => return Ok(reply),
            };
            let narrow = shape.narrowed(&wide).map_err(|lost| End::Unsupported(Unsupported::Wide { api, lost }))?;
            Some(Copied { shape, wide, narrow })
        }
        None => None,
    };
    def_window_proc(ctx, encoding, (hwnd, message, wparam, at), copied.as_ref())
}
