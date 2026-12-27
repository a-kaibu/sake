//! 今の表示モードと走査の問い合わせ。

use super::*;

/// 表示の周波数 (GetDisplayMode の答え)。
pub(in crate::ddraw) const NOW_RATE: u32 = 60;

/// モードの記述の形: DirectDraw 4 からの DDSURFACEDESC2 と、2 までの DDSURFACEDESC。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DescForm {
    /// 0x7c バイト。
    Second,
    /// 0x6c バイト。DDSURFACEDESC2 と同じ並びで、能力の最初の語で終わる。
    First,
}

impl DescForm {
    /// 記述の大きさ。
    ///
    /// # 契約
    /// - 拒む: 失敗しない
    /// - 後: DDSURFACEDESC2 なら 0x7c、DDSURFACEDESC なら 0x6c @test(sake::guests ddrate::the_default_host_matches_windows)
    pub(in crate::ddraw) const fn size(self) -> u32 {
        match self {
            Self::Second => 0x7c,
            Self::First => 0x6c,
        }
    }

    /// EnumDisplayModes の枠のうち、呼び返しへ渡す記述と引数と戻り先の他の分のバイト数。
    ///
    /// 呼び返しに入ったときのスタックポインタは、EnumDisplayModes に入ったときより版 1・2 で 0x280、版 4・7 で 0x1c0 だけ低い
    /// (Windows 実機 guest/ddresidue.golden)。呼び返しが書かずに読む語 (体験版 4025 の dmSize) は、この深さで決まる。
    ///
    /// # 契約
    /// - 拒む: 失敗しない
    /// - 後: 記述の大きさと、引数二つと戻り先 (12) を足すと、測った深さになる @kani(ddraw_callback_depth) @test(sake::guests ddresidue::the_default_host_matches_windows)
    pub(in crate::ddraw) const fn frame(self) -> u32 {
        match self {
            Self::Second => 0x138,
            Self::First => 0x208,
        }
    }
}

/// モード (幅・高さ・深さ) と書き換えの周波数 (0 は渡さない) の記述。
///
/// # 契約
/// - 拒む: 失敗しない (欄の位置は定数で構造に収まる)
/// - 後: [`mode_words`] を置いた、`form` の大きさの記述 @test(sake::guests ddrate::the_default_host_matches_windows)
pub(in crate::ddraw) fn mode_desc(mode: (u32, u32, u32), rate: u32, form: DescForm) -> Result<Vec<u8>, End> {
    let whole: [u8; 0x7c] = laid_out(&mode_words(mode, rate, form))?;
    let size = usize::try_from(form.size()).map_err(|_| sake::win::state("記述の大きさ"))?;
    Ok(whole.into_iter().take(size).collect())
}

/// # 契約
/// - 拒む: DirectDraw 本体でなければ `End`
/// - 後: いまの表示モードを、呼んだ版の形 ([`DescForm`]) の記述で書いて DD_OK @test(sake::guests ddcaps::the_default_host_matches_windows) @test(sake::guests ddver::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn get_display_mode(ctx: &mut Ctx<'_, '_, Ddraw>, (this, desc): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirectDraw7::GetDisplayMode";
    if not_initialized(ctx.dll(), this.0) {
        return Ok(Reply::Return(CO_E_NOTINITIALIZED));
    }
    // 実機の答え (ddcaps.golden): dwFlags=0x4100e。縦横と深さは SetDisplayMode で変わる (ddmode.golden)。
    let mode = device(ctx.dll(), API, this.0)?.display.mode.absent(Absent::Unset, crate::ddraw::screen::DEFAULT_MODE);
    let form = draw_version(ctx.dll(), API, this.0)?.surface().form();
    write_out(ctx, API, desc.get(), &mode_desc(mode, NOW_RATE, form)?)?;
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: DirectDraw 本体でなければ `End`
/// - 後: 実機の答え — 100 (0x64) Hz を書いて DD_OK @test(sake::guests ddquery::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn get_monitor_frequency(ctx: &mut Ctx<'_, '_, Ddraw>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirectDraw7::GetMonitorFrequency";
    device(ctx.dll(), API, this.0)?;
    write_out(ctx, API, out.get(), &0x64u32.to_le_bytes())?;
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: DirectDraw 本体でなければ `End`
/// - 後: 走査線の番号 (0 とする) を書いて DD_OK — 実機の値は時刻で変わるので戻り値だけ測定 @test(sake::guests ddenum::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn get_scan_line(ctx: &mut Ctx<'_, '_, Ddraw>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirectDraw7::GetScanLine";
    device(ctx.dll(), API, this.0)?;
    write_out(ctx, API, out.get(), &0u32.to_le_bytes())?;
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: DirectDraw 本体でなければ `End`
/// - 後: 垂直帰線の状態 (0 とする) を書いて DD_OK — 実機の値は時刻で変わるので戻り値だけ測定 @test(sake::guests ddenum::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn get_vertical_blank_status(ctx: &mut Ctx<'_, '_, Ddraw>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirectDraw7::GetVerticalBlankStatus";
    device(ctx.dll(), API, this.0)?;
    write_out(ctx, API, out.get(), &0u32.to_le_bytes())?;
    Ok(Reply::Return(DD_OK))
}
