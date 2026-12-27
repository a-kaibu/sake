//! 書体のファイル (IDWriteFontFile) と、道筋を答える読み手 (IDWriteLocalFontFileLoader)。
//!
//! ファイルの鍵は、ファイルの書き込みの時刻の FILETIME 8 バイトの後に、道筋を終わりの 0 まで並べた UTF-16。書体の置き場所
//! (C:\\WINDOWS\\FONTS) の下の道筋は、印 `*` と名前に縮める (Windows 実機 guest/dwobj.golden・dwkey.golden の key)。

use sake::win::portable::WordOut;
use super::api::{E_INVALIDARG, answered, created, works};
use super::cases::DwriteCase;
use super::first::Work;
use super::held::{face_at, kind_at, referenced};
use super::fonts::FontRow;
use super::object::{Face, Kind};
use sake_dwrite_core::file::calls::{Files, Table};
use sake_dwrite_core::file::{file_kind, key_of};
use sake::win::step::Guest;
use super::text::{given, measured};
use super::{Dwrite, needs};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::args::ComObject;
use sake::win::ctx::Ctx;
use sake::win::ole32::com::S_OK;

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

/// ポインタ `this` のファイルの、鍵の番地と、中の書体の一つ。
///
/// # 契約
/// - 拒む: ファイルのポインタでなければ `End`
/// - 後: 鍵の区画と書体の行 @test(sake::guests dwobj::the_default_host_matches_windows)
fn file_at(ctx: &Ctx<'_, '_, Dwrite>, api: &'static str, this: u32) -> Result<(u32, &'static FontRow), End> {
    let Kind::File { key, row } = kind_at(ctx, api, this)? else { return Err(unsupported(api, DwriteCase::NotObject)) };
    Ok((*key, row))
}

/// IDWriteFontFace::GetFiles。
///
/// # 契約
/// - 拒む: 書体の実体でないポインタなら `End`。読み書きできない数と、書けない並びは access violation
/// - 後: 数が NULL なら E_INVALIDARG。並びが NULL なら数を 1 にして S_OK。数が 1 なら自分のファイルの参照を一つ増やして書いて S_OK、他の数は何も変えずに E_INVALIDARG。最後のエラーは変えない @test(sake::guests dwface::the_default_host_matches_windows) @test(sake::guests dwobj::the_default_host_matches_windows) @test(sake::guests dwhold::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, Va, WordOut)) -> Result<Reply, End>)]
pub(super) fn get_files(ctx: &mut Ctx<'_, '_, Dwrite>, (this, count, files): (ComObject, Va, WordOut)) -> Result<Reply, End> {
    const API: &str = "IDWriteFontFace::GetFiles";
    let file = face_at(ctx, API, this.0)?.file;
    if count.get() == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    if files.at().get() == 0 {
        return given(ctx, count, &[1]);
    }
    match ctx.read_or_raise::<u32>(count)? {
        Ok(1) => {}
        Ok(_) => return Ok(Reply::Return(E_INVALIDARG)),
        Err(reply) => return Ok(reply),
    }
    referenced(ctx, API, file)?;
    answered(ctx, files, file)
}

/// IDWriteFontFile::GetLoader。
///
/// # 契約
/// - 拒む: ファイルでないポインタなら `End`。書けない出力先なら access violation
/// - 後: プロセスで一つの読み手の参照を一つ増やして書いて S_OK。DLL 自身も参照を一つ持つ。最後のエラーは変えない @test(sake::guests dwobj::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, WordOut)) -> Result<Reply, End>)]
pub(super) fn get_loader(ctx: &mut Ctx<'_, '_, Dwrite>, (this, out): (ComObject, WordOut)) -> Result<Reply, End> {
    const API: &str = "IDWriteFontFile::GetLoader";
    file_at(ctx, API, this.0)?;
    if let Err(reply) = ctx.write_or_raise(out.at(), &out.encoded(0))? {
        return Ok(reply);
    }
    let loader = if let Some(loader) = ctx.dll().loader {
        loader
    } else {
        let loader = created(ctx, Face::Main, Kind::Loader)?;
        ctx.dll_mut().loader = Some(loader);
        loader
    };
    referenced(ctx, API, loader)?;
    answered(ctx, out, loader)
}

/// IDWriteFontFile::Analyze。
///
/// # 契約
/// - 拒む: ファイルでないポインタなら `End`。書けない出力先なら access violation
/// - 後: 受けるかに 1、ファイルと実体の種類に、書体の集まりなら 3 と 2、一つの書体なら 2 と 1、実体の数を書いて S_OK。初めての書体の実体の準備なら最後のエラーが 0 @test(sake::guests dwobj::the_default_host_matches_windows) @test(sake::guests dwkey::the_default_host_matches_windows) @test(sake::guests dwfirstfile::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, Va, Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn analyze(ctx: &mut Ctx<'_, '_, Dwrite>, (this, supported, kind_out, face, faces): (ComObject, Va, Va, Va, Va)) -> Result<Reply, End> {
    let (_, row) = file_at(ctx, "IDWriteFontFile::Analyze", this.0)?;
    works(ctx, Work::Table)?;
    for (out, word) in [(supported, 1), (kind_out, file_kind(row.kind)), (face, row.kind), (faces, row.faces)] {
        if let Err(reply) = ctx.write_or_raise(out, &word.to_le_bytes())? {
            return Ok(reply);
        }
    }
    Ok(Reply::Return(S_OK))
}

impl Table for Dwrite {
    fn file(&self, this: ComObject) -> Option<(u32, &'static FontRow)> {
        match self.objects.kind_ref(this.0)? {
            Kind::File { key, row } => Some((*key, row)),
            Kind::Factory(_) | Kind::Format(_) | Kind::Layout(_) | Kind::Params(_) | Kind::Substitution | Kind::Fallback { .. } | Kind::Collection { .. } | Kind::Family { .. } | Kind::List { .. } | Kind::Font { .. } | Kind::FontFace { .. } | Kind::Loader | Kind::Strings(_) => None,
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
