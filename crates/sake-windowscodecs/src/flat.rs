//! 工場を通さずに呼ぶ関数: 画素の形式の変換、工場の作り手、共有メモリの上のビットマップ。
//!
//! 全て Windows 実機 (guest/wicflat.golden・guest/wicsection.golden) で測った。

use super::Windowscodecs;
use super::info::greeting;
use sake_windowscodecs_core::factory::components;
use sake_windowscodecs_core::factory::section;
use super::factory::created::bitmaps;
use super::converter::{self, Converter};
use super::objects::{Object, drop_reference, made, settled, write};
use super::hresult::code;
use sake_windowscodecs_core::refusal::Refusal;
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, api};
use sake::win::args::ComObject;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;

/// 関数の表。
pub static APIS: [Api; 4] = [
    api!(Windowscodecs, "WICConvertBitmapSource", convert_bitmap_source),
    api!(Windowscodecs, "WICCreateBitmapFromSection", narrow step(bitmaps) section::CreateBitmapFromSection),
    api!(Windowscodecs, "WICCreateBitmapFromSectionEx", narrow step(bitmaps) section::CreateBitmapFromSectionEx),
    api!(Windowscodecs, "WICCreateImagingFactory_Proxy", narrow step(greeting) components::CreateImagingFactory),
];

/// WICConvertBitmapSource。
///
/// # 契約
/// - 拒む: WIC の物でない源と、扱わない変換なら `End`。形式を読めないか書けなければ access violation
/// - 後: WICCreateImagingFactory_Proxy が工場を作った後なら、いつも最後のエラーを 0 にする。源の NULL は E_INVALIDARG。他は、同じ形式でも新しい変換器を参照 1 で作り、ディザ無しで初期化した答え。索引の形式へは絵の色から選んだパレットを使う。断れば出力先は触らない @test(sake::guests wicflat::the_default_host_matches_windows) @test(sake::guests wicflaterr::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 変換器を作った後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (Va, ComObject, Va)) -> Result<Reply, End>)]
fn convert_bitmap_source(ctx: &mut Ctx<'_, '_, Windowscodecs>, (format, under, out): (Va, ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "WICConvertBitmapSource";
    if ctx.dll().greeted {
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    if under.0 == 0 {
        return Ok(Reply::Return(code(Refusal::InvalidArgument)));
    }
    let made = made(ctx, Object::Converter(Converter::New))?;
    let initialized = converter::initialized(ctx, API, made, under.0, format, converter::CHOSEN);
    if initialized.is_err() {
        drop_reference(ctx, API, made)?;
    }
    settled(initialized.and_then(|()| write(ctx, out, &made.to_le_bytes())))
}

