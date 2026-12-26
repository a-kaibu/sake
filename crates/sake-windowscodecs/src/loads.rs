//! WIC が初めて使うときに読み込む DLL と、そのときに残る最後のエラー。
//!
//! 全て Windows (CI の windows-2025) で、読み込みの通知と一緒に測った (guest/wicdeeds.golden・guest/wicmods.golden・guest/wicloaded.golden・
//! guest/wicinked.golden・guest/wiccan.golden・guest/wicturns.golden・guest/wicthread.golden)。
//! - 覚え書きの塊・GIF のデコーダー・CMYK・XMP・ビットマップの画素は、初めて使うときに別の DLL を読み込む。「プロセスで初めて」だけ変わる
//!   最後のエラーは、その読み込みか、読み手のクラスを初めて作ることの名残。
//! - プロセスの最後の CoUninitialize は、名前で読み込んでおらず、windowscodecs に頼る DLL も読み込んでいなければ、工場が残っていても windowscodecs を
//!   降ろす。次に作る工場は、初めての状態から始まる。

use sake_save::Save;
use sake::end::End;
use sake::win::companions::Deed;
use sake::win::api::At;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::leaf::{Loans, enter};
use sake::win::{Env, Windows};

use super::{Listed, Windowscodecs, needs};

/// windowscodecs の中で初めてのことをしたか。windowscodecs が降りると忘れる。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub(super) struct Once {
    /// oleaut32 の関数を引いた (GIF のデコーダーを作ったか、覚え書きの塊を渡した)。
    #[save(1)]
    automation: bool,
    /// CMYK と他の形式の間の変換器を作った。
    #[save(2)]
    ink: bool,
}

/// COM を初期化してから、覚え書きの塊の読み手のどのクラスを作ったか。windowscodecs が残っても、プロセスの最後の CoUninitialize で忘れる。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub(super) struct Readers {
    /// どれかの塊。
    #[save(1)]
    block: bool,
    /// XMP の塊。
    #[save(2)]
    xmp: bool,
}

/// GIF のデコーダー ([`Deed::ImagingGif`]) か覚え書きの塊 ([`Deed::ImagingBlock`]) のために、oleaut32 を読み込む。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: 初めてなら最後のエラーは、oleaut32 がプロセスに無ければその初期化の残す ERROR_ENVVAR_NOT_FOUND、有れば 0。二度目からは変えない @test(sake::guests wicloaded::the_default_host_matches_windows) @test(sake::guests wicturns::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 列挙の値だけ
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, Deed) -> Result<(), End>)]
pub(super) fn automation(ctx: &mut Ctx<'_, '_, Windowscodecs>, deed: Deed) -> Result<(), End> {
    let error = if needs::present(ctx, "oleaut32") { WinError::SUCCESS } else { WinError::ENVVAR_NOT_FOUND };
    let first = !core::mem::replace(&mut ctx.dll_mut().once.automation, true);
    ctx.parts().1.deeds.mark(deed);
    if first { ctx.set_last_error(error) } else { Ok(()) }
}

/// 見つけた覚え書きの塊のクラスを作る。`xmp` は、XMP の塊を開く読み手も作るか (受け取り口を渡さずに在るかだけを尋ねると作らない)。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: COM を初期化してから初めての塊か、初めての XMP なら最後のエラーは 0。他は変えない @test(sake::guests wicturns::the_default_host_matches_windows) @test(sake::guests wicinked::the_default_host_matches_windows) @test(sake::guests wicmetaone::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 真偽だけ
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, bool) -> Result<(), End>)]
pub(super) fn reader(ctx: &mut Ctx<'_, '_, Windowscodecs>, xmp: bool) -> Result<(), End> {
    let readers = &mut ctx.dll_mut().readers;
    let mut first = !core::mem::replace(&mut readers.block, true);
    if xmp {
        first |= !core::mem::replace(&mut readers.xmp, true);
        ctx.parts().1.deeds.mark(Deed::ImagingExtension);
    }
    if first { ctx.set_last_error(WinError::SUCCESS) } else { Ok(()) }
}

/// `/` で始まらない名前を探すために、写真の覚え書きの DLL を読み込む。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: プロセスで初めてなら最後のエラーは ERROR_ACCESS_DENIED。二度目からは変えない @test(sake::guests wicmetaone::the_default_host_matches_windows) @test(sake::guests wicturns::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 引数は無い
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>) -> Result<(), End>)]
pub(super) fn photo(ctx: &mut Ctx<'_, '_, Windowscodecs>) -> Result<(), End> {
    let deeds = &mut ctx.parts().1.deeds;
    if deeds.done(Deed::ImagingPhoto) {
        return Ok(());
    }
    deeds.mark(Deed::ImagingPhoto);
    ctx.set_last_error(WinError::ACCESS_DENIED)
}

/// CMYK と他の形式の変換ができるかを尋ねられて、その変換器を作る。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: windowscodecs で初めてなら最後のエラーは 0。二度目からは変えない @test(sake::guests wiccan::the_default_host_matches_windows) @test(sake::guests wicinked::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 引数は無い
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>) -> Result<(), End>)]
pub(super) fn ink_asked(ctx: &mut Ctx<'_, '_, Windowscodecs>) -> Result<(), End> {
    let first = !core::mem::replace(&mut ctx.dll_mut().once.ink, true);
    ctx.parts().1.deeds.mark(Deed::ImagingExtension);
    if first { ctx.set_last_error(WinError::SUCCESS) } else { Ok(()) }
}

/// CMYK と他の色の間を変換する前に、Windows が色のプロファイルの登録を開く。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: 最後のエラーは、何度目でも ERROR_ACCESS_DENIED @test(sake::guests wiccmyk::the_default_host_matches_windows) @test(sake::guests wicinklist::the_default_host_matches_windows) @test(sake::guests wicinked::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 引数は無い
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>) -> Result<(), End>)]
pub(super) fn inked(ctx: &mut Ctx<'_, '_, Windowscodecs>) -> Result<(), End> {
    let dll = ctx.dll_mut();
    dll.once.ink = true;
    // 変換器は部品の表から探す。その最後のエラーは、後のプロファイルの登録が上書きする。
    dll.listed = dll.listed.max(Listed::Converters);
    ctx.parts().1.deeds.mark(Deed::ImagingInk);
    ctx.set_last_error(WinError::ACCESS_DENIED)
}

/// IWICBitmap の画素を読むか据え付けるために、gdi32 と user32 を読み込む。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: user32 が先に読み込まれていなければ、最後のエラーはその初期化の残す値。他は変えない @test(sake::guests wicdeeds::the_default_host_matches_windows) @test(sake::guests wicmods::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 引数は無い
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>) -> Result<(), End>)]
pub(super) fn bitmap(ctx: &mut Ctx<'_, '_, Windowscodecs>) -> Result<(), End> {
    match needs::bitmap_pixels(ctx)? {
        Some(left) => ctx.set_last_error(left),
        None => Ok(()),
    }
}

/// プロセスの最後の CoUninitialize の後の windowscodecs。
///
/// # 契約
/// - 後: 次の覚え書きの塊はまた初めてになる。windowscodecs が降りるなら ([`sake::win::companions::Deeds::unload_codecs`])、作った物も、初めてのことをした
///   かも全て忘れる @test(sake::guests wicloaded::the_default_host_matches_windows) @test(sake::guests wicturns::the_default_host_matches_windows)
/// - 変える: loans, win
/// - 失敗: 変えうる loans, win — 状態を渡されていなければ止まる
pub(super) fn apartments_ended(loans: &mut Loans<'_>, (win, env): (&mut Windows, &mut Env<'_>), at: At) -> Result<(), End> {
    let named = win.table_loaded("windowscodecs");
    let leaves = win.core.deeds.unload_codecs(named);
    let mut ctx = enter::<Windowscodecs>(loans, (win, env), at)?;
    let codecs = ctx.dll_mut();
    codecs.readers = Readers::default();
    if leaves {
        *codecs = Windowscodecs { stirred: codecs.stirred, sniffing: codecs.sniffing.unloaded(), ..Windowscodecs::default() };
    }
    Ok(())
}
