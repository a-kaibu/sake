//! D3DXCreateTextureFromResource と D3DXGetImageInfoFromResource が引く資源 (guest/d3dxtexres.golden)。
//!
//! RT_BITMAP を引き、無ければ RT_RCDATA を引く。中身はそのままメモリの画像として読む (RT_BITMAP は見出し (BITMAPFILEHEADER) の無い DIB)。
//! 引けなかったときの最後のエラーは、引いた順に FindResource が残すもの。

use sake::end::End;
use sake::guest::Va;
use sake::pe::Key;
use sake::win::Reply;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake_kernel32::findres::lookup_neutral;
use sake_kernel32::folders::Chars;
use sake_kernel32::resname::readable_key;

use super::D3dx9;
use super::file::ResourceName;

/// D3DXERR_INVALIDDATA。
const INVALIDDATA: u32 = 0x8876_0B59;
/// RT_BITMAP と RT_RCDATA。引く順。
const KINDS: [Key; 2] = [Key::Id(2), Key::Id(10)];

/// 資源の中身の番地と大きさ。引けなければ呼び出しの答え (D3DXERR_INVALIDDATA と、FindResource の最後のエラー)。
///
/// # 契約
/// - 拒む: 読めない名前と、[`lookup`] の拒むモジュールと言語なら `End`
/// - 後: RT_BITMAP か、無ければ RT_RCDATA の資源の中身 @test(sake::guests d3dxtexres::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, &str, (Chars, ResourceName)) -> Result<Result<(Va, u32), Reply>, End>)]
pub(super) fn picture(ctx: &mut Ctx<'_, '_, D3dx9>, api: &'static str, source: (Chars, ResourceName)) -> Result<Result<(Va, u32), Reply>, End> {
    match find(ctx, api, source)? {
        Ok(found) => Ok(Ok(found)),
        Err(error) => ctx.fail(error, INVALIDDATA).map(Err),
    }
}

/// 資源の中身の番地と大きさ。引けなければ FindResource の最後のエラー。
///
/// # 契約
/// - 拒む: [`picture`] と同じ
/// - 後: RT_BITMAP か、無ければ RT_RCDATA の資源の中身。引けなかった種類ごとに最後のエラーを置く @test(sake::guests d3dxtexres::the_default_host_matches_windows)
pub(super) fn find(ctx: &mut Ctx<'_, '_, D3dx9>, api: &'static str, (chars, named): (Chars, ResourceName)) -> Result<Result<(Va, u32), WinError>, End> {
    let name = readable_key(ctx.process(), ctx.env(), api, (chars, named.name.get()))?;
    let mut missed = None;
    for kind in &KINDS {
        match lookup_neutral(ctx.core(), api, named.module, (kind, &name))? {
            Ok(found) => return Ok(Ok((Va::new(found.content()), found.data.size))),
            Err(error) => {
                ctx.set_last_error(error)?;
                missed = Some(error);
            }
        }
    }
    missed.ok_or(sake::win::state("引く資源の種類が無い")).map(Err)
}
