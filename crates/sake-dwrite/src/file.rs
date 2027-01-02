//! 書体のファイル (IDWriteFontFile) と、道筋を答える読み手 (IDWriteLocalFontFileLoader)。
//!
//! ファイルの鍵は、ファイルの書き込みの時刻の FILETIME 8 バイトの後に、道筋を終わりの 0 まで並べた UTF-16。書体の置き場所
//! (C:\\WINDOWS\\FONTS) の下の道筋は、印 `*` と名前に縮める (Windows 実機 guest/dwobj.golden・dwkey.golden の key)。

use super::api::created;
use super::fonts::FontRow;
use super::object::{Face, Kind};
use sake_dwrite_core::file::calls::{Files, Table};
use sake_dwrite_core::file::key_of;
use sake::win::step::Guest;
use super::text::measured;
use super::{Dwrite, needs};
use sake::end::End;
use sake::win::args::ComObject;
use sake::win::ctx::Ctx;

/// 書体 `row` のファイルのオブジェクトを作る。
///
/// # 契約
/// - 拒む: メモリが尽きれば `End`
/// - 後: 鍵の区画を持つ、参照 1 のファイル @test(sake::guests dwobj::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, &FontRow) -> Result<u32, End>)]
pub(super) fn file_made(ctx: &mut Ctx<'_, '_, Dwrite>, row: &'static FontRow) -> Result<u32, End> {
    let bytes = key_of(needs::font_time(ctx, row.path), row.path);
    let key = ctx.surface_memory(measured(bytes.len())?)?;
    if ctx.write_or_raise(key, &bytes)?.is_err() {
        return Err(sake::win::state("書体のファイルの鍵の区画"));
    }
    created(ctx, Face::Main, Kind::File { key: key.get(), row })
}

impl Table for Dwrite {
    fn file(&self, this: ComObject) -> Option<(u32, &'static FontRow)> {
        match self.objects.kind_ref(this.0)? {
            Kind::File { key, row } => Some((*key, row)),
            Kind::Factory(_) | Kind::Format(_) | Kind::Layout(_) | Kind::Sign(_) | Kind::Params(_) | Kind::Substitution(_) | Kind::Interop { .. } | Kind::Fallback { .. } | Kind::Collection { .. } | Kind::Family { .. } | Kind::List { .. } | Kind::Font { .. } | Kind::FontFace { .. } | Kind::Loader | Kind::Analyzer | Kind::Strings(_) => None,
        }
    }

    fn loader(&self, this: ComObject) -> bool {
        matches!(self.objects.kind_ref(this.0), Some(Kind::Loader))
    }
}

/// 方法に貸すオブジェクトの表と呼び出し元のメモリ。
pub(super) fn files<'a>(ctx: &'a mut Ctx<'_, '_, Dwrite>) -> Files<'a> {
    let process = ctx.process();
    let (dwrite, _, _, env) = ctx.layers();
    Files { table: dwrite, guest: Guest::new(env, process) }
}
