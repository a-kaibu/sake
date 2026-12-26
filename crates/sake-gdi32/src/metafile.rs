//! メタファイル (WMF と EMF): メタファイルの DC を作って閉じ、できたメタファイルのバイト列を読む (guest/gdimeta.golden)。
//!
//! メタファイルの DC に記録できるのは MoveToEx と LineTo ([`sake_gdi32_core::metafile`])。描く先の DC を受け取る他の関数は、実行の土台が
//! この DC を断る ([`sake::win::args::FromArg::drawing_dc`])。
//!
//! 名前を渡すと、作る時にファイルを作り直して共有なしで開き、閉じる時に中身を書いて、メタファイルを消すまで読むだけで開いたまま持つ
//! (guest/gdimetafile.golden)。

use sake::end::End;
use sake::guest::Va;
use sake::win::api::{Api, Dll, FALSE, TRUE, api, unsupported};
use sake::win::args::{DataLength, Hdc, RecordableDc};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::svc::files::FileKey;
use sake::win::kernel32::codepage::wide;
use sake::win::kernel32::folders::Chars;
use sake::win::kernel32::output::{self, Created};
use sake::win::leaf::called;
use sake::win::{Answered, Pending, Reply, Whole, state};
use sake_gdi32_core::metafile::{self, Drawing, Heading};
use sake_geom::{Point, Rect};
use sake_num::host_len;
use sake_save::Save;
use kome::{IoId, IoOutcome, Resource};

use crate::cases::Gdi32Case;
use crate::{Gdi, Hgdi, Object, Surface, TABLES};

/// 説明の長さの上限。これより長い説明は測っていない。
const DESCRIPTION_LIMIT: usize = 0x1_0000;

pub(crate) static APIS: [Api; 11] = [
    api!(Gdi32, "CloseEnhMetaFile", close_enh_meta_file),
    api!(Gdi32, "CloseMetaFile", close_meta_file),
    api!(Gdi32, "CreateEnhMetaFileA", create_enh_meta_file_a),
    api!(Gdi32, "CreateEnhMetaFileW", create_enh_meta_file_w),
    api!(Gdi32, "CreateMetaFileA", create_meta_file_a),
    api!(Gdi32, "CreateMetaFileW", create_meta_file_w),
    api!(Gdi32, "DeleteEnhMetaFile", delete_enh_meta_file),
    api!(Gdi32, "DeleteMetaFile", delete_meta_file),
    api!(Gdi32, "GetEnhMetaFileBits", get_enh_meta_file_bits),
    api!(Gdi32, "GetEnhMetaFileHeader", get_enh_meta_file_header),
    api!(Gdi32, "GetMetaFileBitsEx", get_meta_file_bits_ex),
];

/// メタファイルの形。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Format {
    /// WMF (Windows のメタファイル)。
    #[save(1)]
    Windows,
    /// EMF (拡張メタファイル)。
    #[save(2)]
    Enhanced,
}

impl Format {
    /// 閉じる関数の名前。
    const fn closing(self) -> &'static str {
        match self {
            Format::Windows => "CloseMetaFile",
            Format::Enhanced => "CloseEnhMetaFile",
        }
    }
}

/// 開いているメタファイルの DC の中身。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Recording {
    /// CreateMetaFile の DC。
    #[save(1)]
    Windows(#[save(1)] Drawing),
    /// CreateEnhMetaFile の DC。
    #[save(2)]
    Enhanced(#[save(1)] Drawing, #[save(2)] Heading),
}

impl Recording {
    /// 形。
    pub(crate) const fn format(&self) -> Format {
        match self {
            Recording::Windows(_) => Format::Windows,
            Recording::Enhanced(..) => Format::Enhanced,
        }
    }

    /// 記録。
    const fn drawing_mut(&mut self) -> &mut Drawing {
        match self {
            Recording::Windows(drawing) | Recording::Enhanced(drawing, _) => drawing,
        }
    }

    /// 閉じてできるバイト列。
    fn bytes(&self) -> Vec<u8> {
        match self {
            Recording::Windows(drawing) => drawing.windows_bytes(),
            Recording::Enhanced(drawing, heading) => drawing.enhanced_bytes(heading),
        }
    }
}

/// 閉じたメタファイル。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Metafile {
    /// 形。
    #[save(1)]
    pub(crate) format: Format,
    /// バイト列。
    #[save(2)]
    bytes: Vec<u8>,
}

/// ハンドル `handle` がメタファイルの DC なら、その中身。
fn recording_mut(gdi: &mut Gdi, handle: u32) -> Option<&mut Recording> {
    match gdi.get_mut(Hgdi(handle)) {
        Some(Object::MetaDc(recording)) => Some(recording),
        _ => None,
    }
}

/// メタファイルの DC `dc` の形。メタファイルの DC でなければ `None`。
pub(crate) fn recording_format(gdi: &Gdi, dc: u32) -> Option<Format> {
    match gdi.get(Hgdi(dc)) {
        Some(Object::MetaDc(recording)) => Some(recording.format()),
        _ => None,
    }
}

/// DC `dc` がメタファイルの DC なら真。
pub(crate) fn is_recording(gdi: &Gdi, dc: u32) -> bool {
    recording_format(gdi, dc).is_some()
}

/// 拡張メタファイルの DC を DeleteDC する。記録は捨て、書くファイルは閉じずに持ったままになる (guest/gdimetafile.golden の abandoned)。
pub(crate) fn abandon(ctx: &mut Ctx<'_, '_, Gdi>, dc: u32) {
    ctx.dll_mut().meta_files.remove(&Hgdi(dc));
    ctx.dll_mut().remove(Hgdi(dc));
    ctx.dll_mut().abandoned_dcs.insert(Hgdi(dc));
    ctx.parts().1.recording_dcs.remove(&dc);
}

/// 名前を渡して作るメタファイルのファイル。
enum Target {
    /// 名前が無い (メモリに作る)。
    Memory,
    /// 作り直して共有なしで開いたファイル。
    File(FileKey),
    /// 作れなかったか名前を読めない。この応答を返す。
    Answered(Reply),
}

/// 形 `format` のメタファイルの名前 `name` (NULL ならメモリ) を開く。最後のエラーは CreateFile の CREATE_ALWAYS と同じに書く (guest/gdimetafile.golden)。
fn target(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, name: Va, (wide_name, format): (bool, Format)) -> Result<Target, End> {
    if name.get() == 0 {
        return Ok(Target::Memory);
    }
    let empty = if wide_name {
        ctx.read_or_raise::<[u8; 2]>(name)?.map(|unit| unit == [0, 0])
    } else {
        ctx.read_or_raise::<[u8; 1]>(name)?.map(|unit| unit == [0])
    };
    match empty {
        Ok(true) => return ctx.fail(WinError::INVALID_NAME, 0).map(Target::Answered),
        Ok(false) => {}
        Err(reply) => return Ok(Target::Answered(reply)),
    }
    let chars = if wide_name { Chars::Wide } else { Chars::Ansi };
    // WMF は、他が読む共有で開いているファイルを共有なしでなく作り直すが、そのときの GDI の共有は測っていない。
    if format == Format::Windows && output::held_by_reader(ctx, api, chars, name)? {
        return Err(unsupported(api, Gdi32Case::MetafileHeldElsewhere));
    }
    Ok(match output::create_output(ctx, api, chars, name)? {
        Created::File(file) => Target::File(file),
        Created::Failed => Target::Answered(Reply::Return(0)),
        Created::Raised(reply) => Target::Answered(reply),
        Created::NotAFile => return Err(unsupported(api, Gdi32Case::MetafileOnDevice)),
    })
}

/// `recording` を DC にして、ファイルへ書くなら `target` のファイルを覚える。
fn open_on(ctx: &mut Ctx<'_, '_, Gdi>, recording: Recording, target: Target) -> Result<Reply, End> {
    let file = match target {
        Target::Memory => None,
        Target::File(file) => Some(file),
        Target::Answered(reply) => return Ok(reply),
    };
    let handle = ctx.dll_mut().insert(Object::MetaDc(Box::new(recording))).ok_or(End::Limit(Resource::Objects))?;
    ctx.parts().1.recording_dcs.insert(handle.0);
    if let Some(file) = file {
        ctx.dll_mut().meta_files.insert(handle, file);
    }
    Ok(Reply::Return(handle.0))
}

/// CreateMetaFileA と CreateMetaFileW。
fn create_windows(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, file: Va, wide_name: bool) -> Result<Reply, End> {
    let target = target(ctx, api, file, (wide_name, Format::Windows))?;
    open_on(ctx, Recording::Windows(Drawing::default()), target)
}

/// # 契約
/// - 拒む: 装置かパイプの名前と、他が読む共有で開いているファイルは `End`。オブジェクトが尽きれば `Limit`
/// - 後: メタファイルの DC。空の名前は ERROR_INVALID_NAME で NULL @test(sake::guests gdimeta::the_default_host_matches_windows)。名前があればファイルを作り直して持ち、作れなければ CreateFile のエラーで NULL @test(sake::guests gdimetafile::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Va,)) -> Result<Reply, End>)]
fn create_meta_file_a(ctx: &mut Ctx<'_, '_, Gdi>, (file,): (Va,)) -> Result<Reply, End> {
    create_windows(ctx, "CreateMetaFileA", file, false)
}

/// # 契約
/// - 拒む: [`create_meta_file_a`] と同じ
/// - 後: [`create_meta_file_a`] と同じ @test(sake::guests gdimeta::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Va,)) -> Result<Reply, End>)]
fn create_meta_file_w(ctx: &mut Ctx<'_, '_, Gdi>, (file,): (Va,)) -> Result<Reply, End> {
    create_windows(ctx, "CreateMetaFileW", file, true)
}

/// 説明の番地 `at` を、初めて NUL が 2 つ続く所まで読む。W 版は単位が 2 バイト。
fn description(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, at: Va, wide_text: bool) -> Result<Result<Vec<u16>, Reply>, End> {
    let mut at = at;
    let mut bytes = Vec::new();
    let mut units = Vec::new();
    while units.len() < DESCRIPTION_LIMIT {
        if wide_text {
            match ctx.read_or_raise::<[u8; 2]>(at)? {
                Ok(unit) => units.push(u16::from_le_bytes(unit)),
                Err(reply) => return Ok(Err(reply)),
            }
            at = at.wrapping_add(2);
        } else {
            match ctx.read_or_raise::<[u8; 1]>(at)? {
                Ok([byte]) => {
                    bytes.push(byte);
                    units.push(u16::from(byte));
                }
                Err(reply) => return Ok(Err(reply)),
            }
            at = at.wrapping_add(1);
        }
        if let Some(length) = metafile::description_length(&units) {
            if wide_text {
                units.truncate(length);
                return Ok(Ok(units));
            }
            bytes.truncate(length);
            let page = ctx.core().code_page;
            return Ok(Ok(wide(&bytes, page).ok_or(unsupported(api, Gdi32Case::UntranslatableDescription))?));
        }
    }
    Err(unsupported(api, Gdi32Case::DescriptionTooLong))
}

/// 参照の DC の値 `reference` を使えるか。DC でも GDI のオブジェクトでもない値は偽。画面とウィンドウの DC の他は断る。
fn usable_reference(gdi: &Gdi, api: &'static str, reference: u32) -> Result<bool, End> {
    match gdi.dc_ref(Hgdi(reference)) {
        Some(dc) if matches!(dc.surface, Surface::Screen | Surface::Window(_)) => Ok(true),
        Some(_) => Err(unsupported(api, Gdi32Case::OtherReferenceDc)),
        None if gdi.get(Hgdi(reference)).is_some() => Err(unsupported(api, Gdi32Case::OtherReferenceDc)),
        None => Ok(false),
    }
}

/// CreateEnhMetaFile に渡した枠 (NULL なら無し)。
fn asked_frame(ctx: &mut Ctx<'_, '_, Gdi>, at: Va) -> Result<Result<Option<Rect<i32>>, Reply>, End> {
    if at.get() == 0 {
        return Ok(Ok(None));
    }
    match ctx.read_or_raise::<[u32; 4]>(at)? {
        Ok(words) => {
            let [left, top, right, bottom] = words.map(u32::cast_signed);
            Ok(Ok(Some(Rect { left, top, right, bottom })))
        }
        Err(reply) => Ok(Err(reply)),
    }
}

/// CreateEnhMetaFileA と CreateEnhMetaFileW。
fn create_enhanced(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, [reference, file, frame, text]: [u32; 4], wide_text: bool) -> Result<Reply, End> {
    if reference != 0 && !usable_reference(ctx.dll(), api, reference)? {
        // DC でない値を参照に渡すと、最後のエラーを変えずに NULL (guest/gdimeta.golden の badreference)。
        return Ok(Reply::Return(0));
    }
    let frame = match asked_frame(ctx, Va::new(frame))? {
        Ok(frame) => frame,
        Err(reply) => return Ok(reply),
    };
    if frame.is_some_and(|frame| !metafile::accepts(frame)) {
        return ctx.fail(WinError::INVALID_PARAMETER, 0);
    }
    let described = if text == 0 {
        Vec::new()
    } else {
        match description(ctx, api, Va::new(text), wide_text)? {
            Ok(units) => units,
            Err(reply) => return Ok(reply),
        }
    };
    if ctx.dll().windows.screen().size() != (metafile::MEASURED.pixels.width, metafile::MEASURED.pixels.height) {
        return Err(unsupported(api, Gdi32Case::MetafileOtherScreen));
    }
    let heading = Heading { frame, description: described, device: metafile::MEASURED };
    let target = target(ctx, api, Va::new(file), (wide_text, Format::Enhanced))?;
    open_on(ctx, Recording::Enhanced(Drawing::default(), heading), target)
}

/// # 契約
/// - 拒む: 画面とウィンドウの DC の他の参照の DC、装置かパイプの名前、長い説明、1024x768 でない画面は `End`。オブジェクトが尽きれば `Limit`
/// - 後: 拡張メタファイルの DC。DC でない参照は NULL、空のファイル名は ERROR_INVALID_NAME、逆向きの枠は ERROR_INVALID_PARAMETER で NULL @test(sake::guests gdimeta::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Va, Va, Va)) -> Result<Reply, End>)]
fn create_enh_meta_file_a(ctx: &mut Ctx<'_, '_, Gdi>, (reference, file, frame, text): (Hdc, Va, Va, Va)) -> Result<Reply, End> {
    create_enhanced(ctx, "CreateEnhMetaFileA", [reference.0, file.get(), frame.get(), text.get()], false)
}

/// # 契約
/// - 拒む: [`create_enh_meta_file_a`] と同じ
/// - 後: [`create_enh_meta_file_a`] と同じ @test(sake::guests gdimeta::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Va, Va, Va)) -> Result<Reply, End>)]
fn create_enh_meta_file_w(ctx: &mut Ctx<'_, '_, Gdi>, (reference, file, frame, text): (Hdc, Va, Va, Va)) -> Result<Reply, End> {
    create_enhanced(ctx, "CreateEnhMetaFileW", [reference.0, file.get(), frame.get(), text.get()], true)
}

/// 形 `format` のメタファイルの DC `dc` を閉じて、メタファイルにする。
fn close(ctx: &mut Ctx<'_, '_, Gdi>, dc: u32, format: Format) -> Result<Reply, End> {
    let bytes = match ctx.dll().get(Hgdi(dc)) {
        Some(Object::MetaDc(recording)) if recording.format() == format => recording.bytes(),
        _ => return ctx.fail(WinError::INVALID_HANDLE, 0),
    };
    let file = ctx.dll_mut().meta_files.remove(&Hgdi(dc));
    ctx.dll_mut().remove(Hgdi(dc));
    ctx.parts().1.recording_dcs.remove(&dc);
    let written = file.map(|file| (file, bytes.clone()));
    let handle = ctx.dll_mut().insert(Object::Metafile(Metafile { format, bytes })).ok_or(End::Limit(Resource::Objects))?;
    let Some((file, bytes)) = written else { return Ok(Reply::Return(handle.0)) };
    let api = called(TABLES, format.closing())?;
    let len = sake_num::Clamped::clamped(bytes.len());
    let Some(io) = output::write_output(ctx, file, bytes)? else { return Err(unsupported(api.name, Gdi32Case::MetafileNotWritten)) };
    ctx.dll_mut().meta_writes.insert(io, MetaWrite { api, handle, len });
    Ok(Reply::Block(Pending::Whole { io, file, reader: Whole::Leaf(Dll::Gdi32), answer: None }))
}

/// 閉じるメタファイルのファイルへの書き込み。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct MetaWrite {
    /// 閉じた関数。
    #[save(1)]
    api: &'static Api,
    /// できたメタファイル。
    #[save(2)]
    handle: Hgdi,
    /// 書くバイト数。
    #[save(3)]
    len: u32,
}

/// 閉じるメタファイルの書き込みが終端した。ファイルを読むだけで開き直して持ち、メタファイルを返す。
///
/// # 契約
/// - 拒む: 覚えていない要求は `End`。失敗か取消の終端と短い書き込みは閉じた関数の `Unsupported`
/// - 後: メタファイルのハンドルと最後のエラー 0 @test(sake::guests gdimetafile::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 要求を外した後で止まる
///
/// 篩型で絞らない: 終端はどれでも (調べるだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, IoId, FileKey, IoOutcome) -> Result<Answered, End>)]
pub(crate) fn written(ctx: &mut Ctx<'_, '_, Gdi>, io: IoId, file: FileKey, outcome: IoOutcome) -> Result<Answered, End> {
    let write = ctx.dll_mut().meta_writes.remove(&io).ok_or(state("登録の無いメタファイルの書き込み"))?;
    let name = write.api.name;
    if outcome != (IoOutcome::Done { transferred: u64::from(write.len) }) {
        return Err(unsupported(name, Gdi32Case::MetafileNotWritten));
    }
    let held = output::finish_output(ctx, name, file, u64::from(write.len))?;
    ctx.dll_mut().meta_files.insert(write.handle, held);
    Ok(Answered { value: write.handle.0, error: WinError::SUCCESS })
}

/// # 契約
/// - 拒む: オブジェクトが尽きれば `Limit`
/// - 後: WMF の DC を閉じてメタファイルを返す。他は ERROR_INVALID_HANDLE で NULL @test(sake::guests gdimeta::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 閉じた後で登録できなければ止まる
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (RecordableDc,)) -> Result<Reply, End>)]
fn close_meta_file(ctx: &mut Ctx<'_, '_, Gdi>, (dc,): (RecordableDc,)) -> Result<Reply, End> {
    close(ctx, dc.0, Format::Windows)
}

/// # 契約
/// - 拒む: [`close_meta_file`] と同じ
/// - 後: EMF の DC を閉じてメタファイルを返す。他は ERROR_INVALID_HANDLE で NULL @test(sake::guests gdimeta::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 閉じた後で登録できなければ止まる
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (RecordableDc,)) -> Result<Reply, End>)]
fn close_enh_meta_file(ctx: &mut Ctx<'_, '_, Gdi>, (dc,): (RecordableDc,)) -> Result<Reply, End> {
    close(ctx, dc.0, Format::Enhanced)
}

/// 形 `format` のメタファイル `handle` を消す。
fn delete(ctx: &mut Ctx<'_, '_, Gdi>, handle: u32, format: Format) -> Result<Reply, End> {
    if !matches!(ctx.dll().get(Hgdi(handle)), Some(Object::Metafile(held)) if held.format == format) {
        return ctx.fail(WinError::INVALID_HANDLE, FALSE);
    }
    release(ctx, Hgdi(handle));
    ctx.dll_mut().remove(Hgdi(handle));
    Ok(Reply::Return(TRUE))
}

/// メタファイル `handle` がファイルを持っていれば閉じる。
fn release(ctx: &mut Ctx<'_, '_, Gdi>, handle: Hgdi) {
    if let Some(file) = ctx.dll_mut().meta_files.remove(&handle) {
        output::release_output(ctx, file);
    }
}

/// # 契約
/// - 後: WMF を消して TRUE。他は ERROR_INVALID_HANDLE で FALSE @test(sake::guests gdimeta::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (crate::Hgdi,)) -> Result<Reply, End>)]
fn delete_meta_file(ctx: &mut Ctx<'_, '_, Gdi>, (handle,): (Hgdi,)) -> Result<Reply, End> {
    delete(ctx, handle.0, Format::Windows)
}

/// # 契約
/// - 後: EMF を消して TRUE。他は ERROR_INVALID_HANDLE で FALSE @test(sake::guests gdimeta::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (crate::Hgdi,)) -> Result<Reply, End>)]
fn delete_enh_meta_file(ctx: &mut Ctx<'_, '_, Gdi>, (handle,): (Hgdi,)) -> Result<Reply, End> {
    delete(ctx, handle.0, Format::Enhanced)
}

/// 形 `format` のメタファイル `handle` のバイト列。
fn bytes_of(gdi: &Gdi, handle: u32, format: Format) -> Option<&[u8]> {
    match gdi.get(Hgdi(handle)) {
        Some(Object::Metafile(held)) if held.format == format => Some(&held.bytes),
        _ => None,
    }
}

/// GetMetaFileBitsEx と GetEnhMetaFileBits。短い入れ物の最後のエラーは `short`。
fn copy_bits(ctx: &mut Ctx<'_, '_, Gdi>, [handle, size, out]: [u32; 3], format: Format, short: Option<WinError>) -> Result<Reply, End> {
    let Some(bytes) = bytes_of(ctx.dll(), handle, format).map(<[u8]>::to_vec) else {
        return ctx.fail(WinError::INVALID_HANDLE, 0);
    };
    let length = sake_num::Clamped::clamped(bytes.len());
    if out == 0 {
        return Ok(Reply::Return(length));
    }
    if host_len(size) < bytes.len() {
        return match short {
            Some(error) => ctx.fail(error, 0),
            None => Ok(Reply::Return(0)),
        };
    }
    Ok(Reply::after(ctx.write_or_raise(Va::new(out), &bytes)?, Reply::Return(length)))
}

/// # 契約
/// - 後: NULL の入れ物は WMF の大きさ、短い入れ物は最後のエラーを変えずに 0、他は写して大きさ。WMF でなければ ERROR_INVALID_HANDLE で 0 @test(sake::guests gdimeta::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 写す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (crate::Hgdi, DataLength, Va)) -> Result<Reply, End>)]
fn get_meta_file_bits_ex(ctx: &mut Ctx<'_, '_, Gdi>, (handle, size, out): (Hgdi, DataLength, Va)) -> Result<Reply, End> {
    copy_bits(ctx, [handle.0, size.0, out.get()], Format::Windows, None)
}

/// # 契約
/// - 後: NULL の入れ物は EMF の大きさ、短い入れ物は ERROR_INSUFFICIENT_BUFFER で 0、他は写して大きさ。EMF でなければ ERROR_INVALID_HANDLE で 0 @test(sake::guests gdimeta::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 写す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (crate::Hgdi, DataLength, Va)) -> Result<Reply, End>)]
fn get_enh_meta_file_bits(ctx: &mut Ctx<'_, '_, Gdi>, (handle, size, out): (Hgdi, DataLength, Va)) -> Result<Reply, End> {
    copy_bits(ctx, [handle.0, size.0, out.get()], Format::Enhanced, Some(WinError::INSUFFICIENT_BUFFER))
}

/// # 契約
/// - 後: NULL の入れ物は説明を含む見出しの大きさ。入れ物が 88 より小さければ ERROR_INSUFFICIENT_BUFFER で 0、他は 88・100・108 のうち入る最も大きい見出しを写す。EMF でなければ ERROR_INVALID_HANDLE で 0 @test(sake::guests gdimeta::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 写す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (crate::Hgdi, DataLength, Va)) -> Result<Reply, End>)]
fn get_enh_meta_file_header(ctx: &mut Ctx<'_, '_, Gdi>, (handle, size, out): (Hgdi, DataLength, Va)) -> Result<Reply, End> {
    const API: &str = "GetEnhMetaFileHeader";
    let Some(bytes) = bytes_of(ctx.dll(), handle.0, Format::Enhanced).map(<[u8]>::to_vec) else {
        return ctx.fail(WinError::INVALID_HANDLE, 0);
    };
    if out.get() == 0 {
        let length = metafile::header_size(&bytes).ok_or(unsupported(API, Gdi32Case::MetafileHeader))?;
        return Ok(Reply::Return(length));
    }
    let Some(header) = metafile::header_copy(&bytes, size.0) else {
        return ctx.fail(WinError::INSUFFICIENT_BUFFER, 0);
    };
    let length = sake_num::Clamped::clamped(header.len());
    Ok(Reply::after(ctx.write_or_raise(out, &header)?, Reply::Return(length)))
}

/// MoveToEx をメタファイルの DC に記録する。前の位置は EMF だけが返す。
pub(crate) fn move_to(ctx: &mut Ctx<'_, '_, Gdi>, dc: u32, to: Point<i32>, old: Va) -> Result<Reply, End> {
    let Some(recording) = recording_mut(ctx.dll_mut(), dc) else {
        return ctx.fail(WinError::INVALID_HANDLE, FALSE);
    };
    let format = recording.format();
    let previous = recording.drawing_mut().move_to(to);
    if format == Format::Windows || old.get() == 0 {
        return Ok(Reply::Return(TRUE));
    }
    Ok(Reply::after(ctx.write_or_raise(old, &crate::attrs::point_bytes([previous.x, previous.y]))?, Reply::Return(TRUE)))
}

/// LineTo をメタファイルの DC に記録する。
pub(crate) fn line_to(ctx: &mut Ctx<'_, '_, Gdi>, dc: u32, to: Point<i32>) -> Result<Reply, End> {
    let Some(recording) = recording_mut(ctx.dll_mut(), dc) else {
        return ctx.fail(WinError::INVALID_HANDLE, FALSE);
    };
    recording.drawing_mut().line_to(to);
    Ok(Reply::Return(TRUE))
}

/// GetCurrentPositionEx のメタファイルの DC の答え: WMF は ERROR_INVALID_PARAMETER、EMF は位置。
pub(crate) fn current_position(ctx: &mut Ctx<'_, '_, Gdi>, dc: u32, out: Va) -> Result<Reply, End> {
    const API: &str = "GetCurrentPositionEx";
    let position = match recording_mut(ctx.dll_mut(), dc) {
        Some(Recording::Windows(_)) => return ctx.fail(WinError::INVALID_PARAMETER, FALSE),
        Some(Recording::Enhanced(drawing, _)) => drawing.position(),
        None => return ctx.fail(WinError::INVALID_HANDLE, FALSE),
    };
    if out.get() == 0 {
        return Err(unsupported(API, Gdi32Case::NullOut));
    }
    Ok(Reply::after(ctx.write_or_raise(out, &crate::attrs::point_bytes([position.x, position.y]))?, Reply::Return(TRUE)))
}
