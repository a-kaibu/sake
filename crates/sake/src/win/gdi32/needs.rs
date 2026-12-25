//! gdi32 が他の DLL とプロセス全体に頼むこと。gdi32 の処理の関数が自分の状態 ([`super::Gdi`]) と
//! プロセスの核の外へ手を伸ばすのは、ここの関数を通すときだけ。


use crate::end::End;
use crate::guest::{PageLen, Va};
use crate::host::HostPath;
use crate::win::ctx::Ctx;
use crate::win::kernel32::global;
use crate::win::kernel32::folders::{Chars, Named};
use crate::win::kernel32::vm::Origin;

use super::Gdi;

/// DIB の画素を置く `len` バイトの領域をゲストのメモリに確保する (kernel32 の仮想メモリ)。
///
/// # 契約
/// - 拒む: 確保できなければ `End` (尽きれば `Limit`)
/// - 後: 確保した 0 の領域の先頭 @test(sake::guests gdibits::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 確保する途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, PageLen) -> Result<Va, End>)]
pub(super) fn allocate_dib_bits(ctx: &mut Ctx<'_, '_, Gdi>, len: PageLen) -> Result<Va, End> {
    let (win, env) = ctx.whole();
    win.allocate(env, len, Origin::DibBits)?.map_err(End::Limit)
}

/// [`allocate_dib_bits`] で確保した領域を返す。
///
/// # 契約
/// - 前: `base` は [`allocate_dib_bits`] の領域の先頭 @caller
/// - 拒む: 返せなければ `End`
/// - 後: 領域が無い @test(sake::guests gdibits::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 返す途中で止まる
pub(super) fn release_dib_bits(ctx: &mut Ctx<'_, '_, Gdi>, base: Va) -> Result<(), End> {
    let (win, env) = ctx.whole();
    win.release(env, base)
}

/// 動かせるメモリ `handle` を kernel32 の GlobalLock で固定する。
///
/// # 契約
/// - 拒む: GlobalLock の拒む手なら `End`
/// - 後: 中身の場所 (捨てたブロックは 0) @test(sake::guests bmpmake::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — GlobalLock に従う
///
/// 篩型で絞らない: ハンドルはどの値でも (kernel32 が確かめる)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, u32) -> Result<u32, End>)]
pub(super) fn lock_global(ctx: &mut Ctx<'_, '_, Gdi>, handle: u32) -> Result<u32, End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    global::locked(&mut Ctx::new(win, env, at), handle)
}

/// 動かせるメモリ `handle` を kernel32 の GlobalUnlock で放す。
///
/// # 契約
/// - 拒む: GlobalUnlock の拒む手なら `End`
/// - 後: 鍵を一つ外し、最後のエラーは GlobalUnlock のとおり @test(sake::guests bmpmake::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — GlobalUnlock に従う
///
/// 篩型で絞らない: ハンドルはどの値でも (kernel32 が確かめる)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, u32) -> Result<(), End>)]
pub(super) fn unlock_global(ctx: &mut Ctx<'_, '_, Gdi>, handle: u32) -> Result<(), End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    global::unlocked(&mut Ctx::new(win, env, at), handle)
}

/// ファイルのフォントの関数 `api` の名前の引数 `name` (`chars` の文字) を読み、kernel32 の今のディレクトリから記憶域の道筋にする。
///
/// # 契約
/// - 拒む: kernel32 の `read_path_in` の拒む名前、ゲストへ誤りを返す名前 (Windows で測っていない) なら `End`
/// - 後: 道筋。読めない名前は呼び出し元のスレッドの access violation の答え @test(sake::guests fontfile::the_default_host_matches_windows) @test(sake::guests fontfilew_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読む途中の kome の失敗
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, u32, Chars) -> Result<Result<HostPath, crate::win::Reply>, End>)]
pub(super) fn font_path(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, name: u32, chars: Chars) -> Result<Result<HostPath, crate::win::Reply>, End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    match crate::win::kernel32::folders::read_path_in(&mut Ctx::new(win, env, at), api, name, chars)? {
        Named::Path(path) => Ok(Ok(path)),
        Named::Raise(reply) => Ok(Err(reply)),
        Named::Fail(_) => Err(crate::win::api::unsupported(api, crate::win::cases::Gdi32Case::UnmeasuredFontFileName)),
    }
}
