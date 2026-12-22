//! msacm32 が他の DLL に頼むこと。

use super::Msacm32;
use crate::end::End;
use crate::guest::le_bytes;
use crate::run::CodePage;
use crate::win::callback::After;
use crate::win::ctx::Ctx;
use crate::win::kernel32::codepage::{ansi, wide};
use crate::win::kernel32::ctype;
use crate::win::kernel32::heap;
use crate::win::user32::icons;
use crate::win::{Reply, TlsReason};

/// 絵を持つ駆動部の HICON。仮想の駆動部の絵は、user32 の共有のアプリケーションの絵。
///
/// # 契約
/// - 後: 0 でない共有の HICON @test(sake::guests dxsound::the_default_host_matches_windows)
///
/// 篩型で絞らない: ハンドルは user32 の表の値 (渡すだけ)
#[flux_rs::spec(fn() -> u32)]
pub(super) fn driver_icon() -> u32 {
    icons::application_icon()
}

/// 構造体の文字列の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Text {
    /// 既定の ANSI のコードページ。
    Ansi,
    /// UTF-16。
    Wide,
}

/// 駆動部の表の文字列 `bytes` (1252) を、`room` 文字の欄のバイトにする。
///
/// # 契約
/// - 拒む: 既定のコードページに直せなければ `None`
/// - 後: 後ろを 0 で埋めた欄 @test(sake::guests acmadmin::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (写すだけ)
#[flux_rs::spec(fn(&Ctx<Msacm32>, &[u8], Text, usize) -> Option<Vec<u8>>)]
pub(super) fn text(ctx: &Ctx<'_, '_, Msacm32>, bytes: &[u8], text: Text, room: usize) -> Option<Vec<u8>> {
    let mut units = wide(bytes, CodePage::Western)?;
    match text {
        Text::Ansi => {
            let mut bytes = ansi(&units, ctx.view().core.code_page)?;
            bytes.resize(room, 0);
            Some(bytes)
        }
        Text::Wide => {
            units.resize(room, 0);
            Some(units.into_iter().flat_map(u16::to_le_bytes).collect())
        }
    }
}

/// UTF-16 の構造体 `block` の、初めの `words` バイトの後ろに並ぶ `rooms` 文字ずつの欄を、既定の ANSI のコードページにする。
///
/// # 契約
/// - 拒む: 直せない文字列か、直すと欄に入らない文字列なら `None`
/// - 後: 初めの語はそのまま。文字の欄は初めの 0 までを直し、後ろは 0 @test(sake::guests acmuser::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (短ければ 0)
#[flux_rs::spec(fn(&Ctx<Msacm32>, &[u8], usize, &[u32]) -> Option<Vec<u8>>)]
pub(super) fn narrowed(ctx: &Ctx<'_, '_, Msacm32>, block: &[u8], words: usize, rooms: &[u32]) -> Option<Vec<u8>> {
    let mut bytes = block.get(..words)?.to_vec();
    let mut units = block.get(words..)?.as_chunks::<2>().0.iter().map(|pair| u16::from_le_bytes(*pair));
    for room in rooms {
        let room = crate::guest::host_len(*room);
        let mut text = Vec::new();
        for _ in 0..room {
            text.push(units.next()?);
        }
        let end = text.iter().position(|unit| *unit == 0).unwrap_or(room);
        text.truncate(end);
        let mut narrow = ansi(&text, ctx.view().core.code_page)?;
        if narrow.len() > room {
            return None;
        }
        narrow.resize(room, 0);
        bytes.extend(narrow);
    }
    Some(bytes)
}

/// プロセスのヒープから `size` バイトのブロックを取る。
///
/// # 契約
/// - 拒む: 取れなければ `None` (ヒープは前のまま)
/// - 後: 頼まれた大きさのブロックの先頭 @test(sake::guests acmuser::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 領域を足す途中で止まる
///
/// 篩型で絞らない: 大きさはどの値でも (取れなければ `None`)
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, u32) -> Result<Option<u32>, End>)]
pub(super) fn heap_alloc(ctx: &mut Ctx<'_, '_, Msacm32>, size: u32) -> Result<Option<u32>, End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    heap::alloc_bytes(&mut Ctx::new(win, env, at), size, false)
}

/// プロセスのヒープの使っているブロック `start` を解放する。
///
/// # 契約
/// - 拒む: 使っているブロックの先頭でなければ `false` で何も変えない
/// - 後: ブロックを解放して `true` @test(sake::guests acmuser::the_default_host_matches_windows)
/// - 変える: ctx
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, u32) -> bool)]
pub(super) fn heap_free(ctx: &mut Ctx<'_, '_, Msacm32>, start: u32) -> bool {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    heap::free_bytes(&mut Ctx::new(win, env, at), start)
}

/// 基底が `module` のモジュールの道筋の、小文字の UTF-16 の並び。
///
/// # 契約
/// - 拒む: 読み込んだモジュールでないか、道筋を UTF-16 に直せなければ `None`
/// - 後: 終わりの 0 までのバイト @test(sake::guests acmuser::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地はどの値でも (表に無ければ拒む)
#[flux_rs::spec(fn(&Ctx<Msacm32>, u32) -> Option<Vec<u8>>)]
pub(super) fn module_alias(ctx: &Ctx<'_, '_, Msacm32>, module: u32) -> Option<Vec<u8>> {
    let win = ctx.view();
    let mut units = wide(win.module_path(module)?, win.core.code_page)?;
    for unit in &mut units {
        *unit = ctype::lower(*unit);
    }
    units.push(0);
    Some(le_bytes(&units))
}

/// 終わるプロセスの駆動部を片付けた後の、DLL への知らせの続き。
///
/// # 契約
/// - 拒む: 知らせる関数を読めないか、プロセスを終えられなければ `End`
/// - 後: `next` 番目の知らせから続ける @test(sake::guests acmuser::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 終える途中で止まる
///
/// 篩型で絞らない: 番号と終了コードはどの値でも (渡すだけ)
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, u32, u32) -> Result<Reply, End>)]
pub(super) fn leave_on(ctx: &mut Ctx<'_, '_, Msacm32>, next: u32, code: u32) -> Result<Reply, End> {
    let thread = ctx.thread();
    let (win, env) = ctx.whole();
    win.notify(env, thread, TlsReason::ProcessDetach, next, After::Exit(code))
}
