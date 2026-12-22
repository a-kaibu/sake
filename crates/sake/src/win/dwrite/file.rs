//! 書体のファイル (IDWriteFontFile) と、道筋を答える読み手 (IDWriteLocalFontFileLoader)。
//!
//! ファイルの鍵は、ファイルの書き込みの時刻の FILETIME 8 バイトの後に、印 `*` と、書体の置き場所 (C:\\WINDOWS\\FONTS) の下の名前を
//! 終わりの 0 まで並べた UTF-16 (Windows 実機 guest/dwobj.golden の key)。

use super::api::{E_INVALIDARG, answered, created, works};
use super::cases::DwriteCase;
use super::first::Work;
use super::held::{face_of, kind_at, referenced};
use super::object::{Face, Kind};
use super::text::{SHORT_BUFFER, given, measured, name};
use super::{Dwrite, needs};
use crate::end::End;
use crate::guest::{Va, le_bytes};
use crate::win::Reply;
use crate::win::api::unsupported;
use crate::win::ctx::Ctx;
use crate::win::ole32::com::S_OK;

/// 置き場所の下の名前だけを持つ鍵の印。
const SYSTEM_PLACE: u16 = 0x2A;
/// 書体の置き場所。
const PLACE: &str = "C:\\WINDOWS\\FONTS\\";
/// 鍵の初めの、書き込みの時刻の大きさ。
const TIME_BYTES: usize = 8;
/// DWRITE_E_FILEFORMAT 系の、読めない鍵の失敗。
const BAD_KEY: u32 = 0x8898_5007;
/// DWRITE_FONT_FILE_TYPE_OPENTYPE_COLLECTION。
const COLLECTION_FILE: u32 = 3;
/// DWRITE_FONT_FACE_TYPE_OPENTYPE_COLLECTION。
const COLLECTION_FACE: u32 = 2;

/// 書き込みの時刻が `time` で、道筋が `path` のファイルの鍵。
///
/// # 契約
/// - 拒む: 書体の置き場所の下に無い道筋なら `None`
/// - 後: 時刻 8 バイト、印、名前、終わりの 0 @test(a_key_names_its_file) @test(sake::guests dwobj::the_default_host_matches_windows)
///
/// 篩型で絞らない: 時刻と道筋はどの並びでも (写すだけ)
#[flux_rs::spec(fn(u64, &str) -> Option<Vec<u8>>)]
fn key_of(time: u64, path: &str) -> Option<Vec<u8>> {
    let mut units = vec![SYSTEM_PLACE];
    units.extend(path.strip_prefix(PLACE)?.encode_utf16());
    units.push(0);
    let mut key = time.to_le_bytes().to_vec();
    key.extend(le_bytes(&units));
    Some(key)
}

/// 鍵 `key` の時刻と道筋。
///
/// # 契約
/// - 拒む: 時刻と印と、0 で終わる名前が揃わなければ `None`
/// - 後: 書き込みの時刻と、置き場所を足した道筋 @test(a_key_names_its_file) @test(sake::guests dwobj::the_default_host_matches_windows)
///
/// 篩型で絞らない: 鍵はどの並びでも (確かめて読む)
#[flux_rs::spec(fn(&[u8]) -> Option<(u64, Vec<u16>)>)]
fn read_key(key: &[u8]) -> Option<(u64, Vec<u16>)> {
    let (time, rest) = key.split_at_checked(TIME_BYTES)?;
    let units: Vec<u16> = rest.chunks_exact(2).filter_map(|pair| pair.try_into().ok().map(u16::from_le_bytes)).collect();
    let (mark, name) = units.split_first()?;
    let (end, name) = name.split_last()?;
    if *mark != SYSTEM_PLACE || *end != 0 {
        return None;
    }
    let mut path: Vec<u16> = PLACE.encode_utf16().collect();
    path.extend_from_slice(name);
    Some((u64::from_le_bytes(time.try_into().ok()?), path))
}

/// 道筋 `path` のファイルのオブジェクトを作る。
///
/// # 契約
/// - 拒む: 書体の置き場所の下に無い道筋か、メモリが尽きれば `End`
/// - 後: 鍵の区画を持つ、参照 1 のファイル @test(sake::guests dwobj::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 鍵の区画を取った後で書くか作る途中で止まる
///
/// 篩型で絞らない: 道筋はどの並びでも (写すだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, &str) -> Result<u32, End>)]
pub(super) fn file_made(ctx: &mut Ctx<'_, '_, Dwrite>, path: &'static str) -> Result<u32, End> {
    const API: &str = "IDWriteFont::CreateFontFace";
    let bytes = key_of(needs::font_time(ctx, path), path).ok_or(unsupported(API, DwriteCase::FontElsewhere))?;
    let key = ctx.surface_memory(measured(bytes.len())?)?;
    if ctx.write_or_raise(key, &bytes)?.is_err() {
        return Err(crate::win::state("書体のファイルの鍵の区画"));
    }
    created(ctx, Face::Main, Kind::File { key: key.get(), path })
}

/// ポインタ `this` のファイルの、鍵の番地と道筋。
///
/// # 契約
/// - 拒む: ファイルのポインタでなければ `End`
/// - 後: 鍵の区画と道筋 @test(sake::guests dwobj::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Ctx<Dwrite>, &str, u32) -> Result<(u32, &str), End>)]
fn file_of(ctx: &Ctx<'_, '_, Dwrite>, api: &'static str, this: u32) -> Result<(u32, &'static str), End> {
    let Kind::File { key, path } = kind_at(ctx, api, this)? else { return Err(unsupported(api, DwriteCase::NotObject)) };
    Ok((*key, path))
}

/// ゲストの鍵 (番地と大きさ) の時刻と道筋。
///
/// # 契約
/// - 拒む: 読み手でないポインタなら `End`
/// - 後: [`read_key`] の答え。読めない番地なら access violation の答え @test(sake::guests dwobj::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, &str, (u32, Va, u32)) -> Result<Result<Option<(u64, Vec<u16>)>, Reply>, End>)]
fn given_key(ctx: &mut Ctx<'_, '_, Dwrite>, api: &'static str, (this, key, size): (u32, Va, u32)) -> Result<Result<Option<(u64, Vec<u16>)>, Reply>, End> {
    let Kind::Loader = kind_at(ctx, api, this)? else { return Err(unsupported(api, DwriteCase::NotObject)) };
    Ok(super::text::read_items(ctx, key, (size, 1))?.map(|bytes| read_key(&bytes)))
}

/// IDWriteFontFace::GetFiles。
///
/// # 契約
/// - 拒む: 書体の実体でないポインタなら `End`。読み書きできない数と、書けない並びは access violation
/// - 後: 数が NULL なら E_INVALIDARG。並びが NULL なら数を 1 にして S_OK。数が 1 なら自分のファイルの参照を一つ増やして書いて S_OK、他の数は何も変えずに E_INVALIDARG。最後のエラーは変えない @test(sake::guests dwface::the_default_host_matches_windows) @test(sake::guests dwobj::the_default_host_matches_windows) @test(sake::guests dwhold::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (u32, Va, Va)) -> Result<Reply, End>)]
pub(super) fn get_files(ctx: &mut Ctx<'_, '_, Dwrite>, (this, count, files): (u32, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IDWriteFontFace::GetFiles";
    let file = face_of(ctx, API, this)?.file;
    if count.get() == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    if files.get() == 0 {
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

/// IDWriteFontFile::GetReferenceKey。
///
/// # 契約
/// - 拒む: ファイルでないポインタなら `End`。書けない出力先なら access violation
/// - 後: 鍵の番地 (同じファイルなら同じ) と大きさを書いて S_OK。最後のエラーは変えない @test(sake::guests dwobj::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (u32, Va, Va)) -> Result<Reply, End>)]
pub(super) fn get_reference_key(ctx: &mut Ctx<'_, '_, Dwrite>, (this, out, size): (u32, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IDWriteFontFile::GetReferenceKey";
    let (key, path) = file_of(ctx, API, this)?;
    let bytes = key_of(0, path).ok_or(unsupported(API, DwriteCase::FontElsewhere))?;
    if let Err(reply) = ctx.write_or_raise(out, &key.to_le_bytes())? {
        return Ok(reply);
    }
    given(ctx, size, &[measured(bytes.len())?])
}

/// IDWriteFontFile::GetLoader。
///
/// # 契約
/// - 拒む: ファイルでないポインタなら `End`。書けない出力先なら access violation
/// - 後: プロセスで一つの読み手の参照を一つ増やして書いて S_OK。DLL 自身も参照を一つ持つ。最後のエラーは変えない @test(sake::guests dwobj::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読み手を作った後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (u32, Va)) -> Result<Reply, End>)]
pub(super) fn get_loader(ctx: &mut Ctx<'_, '_, Dwrite>, (this, out): (u32, Va)) -> Result<Reply, End> {
    const API: &str = "IDWriteFontFile::GetLoader";
    file_of(ctx, API, this)?;
    if let Err(reply) = ctx.write_or_raise(out, &[0; 4])? {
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
/// - 拒む: ファイルでないポインタか、機械に無いか、集まりでない書体のファイルなら `End`。書けない出力先なら access violation
/// - 後: 受けるかに 1、ファイルの種類に 3 (書体の集まり)、実体の種類に 2 (書体の集まり)、実体の数を書いて S_OK。初めての書体の実体の準備なら最後のエラーが 0 @test(sake::guests dwobj::the_default_host_matches_windows) @test(sake::guests dwfirstfile::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (u32, Va, Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn analyze(ctx: &mut Ctx<'_, '_, Dwrite>, (this, supported, kind_out, face, faces): (u32, Va, Va, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IDWriteFontFile::Analyze";
    let (_, path) = file_of(ctx, API, this)?;
    let count = measured(needs::collection_faces(ctx, API, path)?)?;
    works(ctx, Work::Table)?;
    for (out, word) in [(supported, 1), (kind_out, COLLECTION_FILE), (face, COLLECTION_FACE), (faces, count)] {
        if let Err(reply) = ctx.write_or_raise(out, &word.to_le_bytes())? {
            return Ok(reply);
        }
    }
    Ok(Reply::Return(S_OK))
}

/// IDWriteLocalFontFileLoader::GetFilePathLengthFromKey。
///
/// # 契約
/// - 拒む: 読み手でないポインタなら `End`。読めない鍵の番地と書けない出力先は access violation
/// - 後: 道筋の長さを書いて S_OK。読めない鍵は 0xFFFFFFFF を書いて 0x88985007。最後のエラーは変えない @test(sake::guests dwobj::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (u32, Va, u32, Va)) -> Result<Reply, End>)]
pub(super) fn get_file_path_length_from_key(ctx: &mut Ctx<'_, '_, Dwrite>, (this, key, size, out): (u32, Va, u32, Va)) -> Result<Reply, End> {
    let read = match given_key(ctx, "IDWriteLocalFontFileLoader::GetFilePathLengthFromKey", (this, key, size))? {
        Ok(read) => read,
        Err(reply) => return Ok(reply),
    };
    let Some((_, path)) = read else {
        return Ok(ctx.write_or_raise(out, &u32::MAX.to_le_bytes())?.err().unwrap_or(Reply::Return(BAD_KEY)));
    };
    given(ctx, out, &[measured(path.len())?])
}

/// IDWriteLocalFontFileLoader::GetFilePathFromKey。
///
/// # 契約
/// - 拒む: 読み手でないポインタか、読めない鍵か、NULL の入れ物なら `End`。読めない鍵の番地と書けない入れ物は access violation
/// - 後: 道筋を終わりの 0 まで写して S_OK。足りなければ 0 だけを書いて (大きさ 0 なら何も書かずに) HRESULT_FROM_WIN32(ERROR_INSUFFICIENT_BUFFER)。最後のエラーは変えない @test(sake::guests dwobj::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (u32, Va, u32, Va, u32)) -> Result<Reply, End>)]
pub(super) fn get_file_path_from_key(ctx: &mut Ctx<'_, '_, Dwrite>, (this, key, size, out, room): (u32, Va, u32, Va, u32)) -> Result<Reply, End> {
    const API: &str = "IDWriteLocalFontFileLoader::GetFilePathFromKey";
    let read = match given_key(ctx, API, (this, key, size))? {
        Ok(read) => read,
        Err(reply) => return Ok(reply),
    };
    let (_, path) = read.ok_or(unsupported(API, DwriteCase::StrangeKey))?;
    if room != 0 && room <= measured(path.len())? {
        return Ok(ctx.write_or_raise(out, &[0; 2])?.err().unwrap_or(Reply::Return(SHORT_BUFFER)));
    }
    name(ctx, API, path, (out, room))
}

/// IDWriteLocalFontFileLoader::GetLastWriteTimeFromKey。
///
/// # 契約
/// - 拒む: 読み手でないポインタか、読めない鍵なら `End`。読めない鍵の番地と書けない出力先は access violation
/// - 後: 鍵の初めの 8 バイトの時刻を書いて S_OK。最後のエラーは変えない @test(sake::guests dwobj::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (u32, Va, u32, Va)) -> Result<Reply, End>)]
pub(super) fn get_last_write_time_from_key(ctx: &mut Ctx<'_, '_, Dwrite>, (this, key, size, out): (u32, Va, u32, Va)) -> Result<Reply, End> {
    const API: &str = "IDWriteLocalFontFileLoader::GetLastWriteTimeFromKey";
    let read = match given_key(ctx, API, (this, key, size))? {
        Ok(read) => read,
        Err(reply) => return Ok(reply),
    };
    let (time, _) = read.ok_or(unsupported(API, DwriteCase::StrangeKey))?;
    Ok(ctx.write_or_raise(out, &time.to_le_bytes())?.err().unwrap_or(Reply::Return(S_OK)))
}

#[cfg(test)]
mod tests {
    use super::{key_of, read_key};

    /// 鍵は時刻と道筋を往復し、短い鍵と印の違う鍵は読めない。
    #[test]
    fn a_key_names_its_file() {
        let path = "C:\\WINDOWS\\FONTS\\MSGOTHIC.TTC";
        let key = key_of(0x0123_4567_89AB_CDEF, path).unwrap_or_default();
        assert_eq!(key.len(), 36);
        assert_eq!(read_key(&key), Some((0x0123_4567_89AB_CDEF, path.encode_utf16().collect())));
        assert_eq!(read_key(key.get(..4).unwrap_or_default()), None);
        assert_eq!(read_key(key.get(..34).unwrap_or_default()), None);
        let mut other = key;
        if let Some(mark) = other.get_mut(8) {
            *mark = 0;
        }
        assert_eq!(read_key(&other), None);
        assert_eq!(key_of(0, "D:\\OTHER.TTF"), None);
    }
}
