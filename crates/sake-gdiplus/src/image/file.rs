//! `GdipLoadImageFromFile(ICM)` と `GdipCreateBitmapFromFile(ICM)`。測った出力は guest/gdipfile.golden。
//!
//! 読み方と画素の持ち直し方は流れから読む関数と同じ ([`sake_gdiplus_rules::loaded`])。
//! - 読むためだけに開き、ほかの読み手だけを許す。絵を捨てる (写しも全て捨てる) まで開いたままにする。
//! - 失敗は GdipLoadImageFromFile なら OutOfMemory、GdipCreateBitmapFromFile なら InvalidParameter で、出力先に NULL を書く。
//!
//! 中身は開いたときに全て読む。開いている間は書き手がいないので、Windows が後から読む中身と同じ。

use sake::end::End;
use sake::guest::Va;
use sake::win::api::{Api, Dll, api, unsupported};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::kernel32::file::{Started, Unstarted, Writers, read_whole, whole_bytes};
use sake::win::kernel32::folders::Named;
use sake::win::leaf::Finished;
use sake::win::{Answered, Pending, Reply, Whole, state};
use sake_gdiplus_rules::loaded::{self, Refusal};
use sake_save::Save;

use crate::Gdiplus;
use crate::cases::GdiplusCase;
use crate::image::Image;
use crate::image::sheet::{self, Source};
use crate::needs;
use crate::objects;
use crate::status::{Answer, Status};

/// ファイルから絵を読む関数。
pub static APIS: [Api; 4] = [
    api!(Gdiplus, "GdipLoadImageFromFile", load_from_file),
    api!(Gdiplus, "GdipLoadImageFromFileICM", load_from_file_icm),
    api!(Gdiplus, "GdipCreateBitmapFromFile", create_from_file),
    api!(Gdiplus, "GdipCreateBitmapFromFileICM", create_from_file_icm),
];

/// 呼ばれた関数。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(crate) enum Loader {
    /// `GdipLoadImageFromFile`。
    #[save(1)]
    Load,
    /// `GdipLoadImageFromFileICM`。
    #[save(2)]
    LoadIcm,
    /// `GdipCreateBitmapFromFile`。
    #[save(3)]
    Create,
    /// `GdipCreateBitmapFromFileICM`。
    #[save(4)]
    CreateIcm,
}

impl Loader {
    /// 関数の名前。
    const fn api(self) -> &'static str {
        match self {
            Loader::Load => "GdipLoadImageFromFile",
            Loader::LoadIcm => "GdipLoadImageFromFileICM",
            Loader::Create => "GdipCreateBitmapFromFile",
            Loader::CreateIcm => "GdipCreateBitmapFromFileICM",
        }
    }

    /// ファイルを開けないか読めないときの状態。
    const fn failure(self) -> Status {
        match self {
            Loader::Load | Loader::LoadIcm => Status::OutOfMemory,
            Loader::Create | Loader::CreateIcm => Status::InvalidParameter,
        }
    }
}

/// ファイルを読み終えたらすること。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(crate) struct Asked {
    /// 呼ばれた関数。
    #[save(1)]
    loader: Loader,
    /// 絵のポインタの出力先。
    #[save(2)]
    out: Va,
}

/// 名前 `name` のファイルを開いて読み込みを出し、スレッドを止める。
///
/// # 契約
/// - 拒む: 読み手と共有できないのではない理由で読めない大きなファイルか、読み込みを出せなければ `End`
/// - 後: 起きていなければ GdiplusNotInitialized、NULL があれば InvalidParameter。開けないファイルは CreateFileW のエラー、空のファイルは ERROR_FILE_INVALID を最後のエラーにして、出力先に NULL を書いて失敗の状態。他は出力先に NULL を書いてから読み、読み終えたら [`settled`] で答える @test(sake::guests gdipfile::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ファイルを開いた後で止まる
///
/// 篩型で絞らない: ゲストの引数はどの値でも
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, Loader, (Va, Va)) -> Result<Reply, End>)]
fn open(ctx: &mut Ctx<'_, '_, Gdiplus>, loader: Loader, (name, out): (Va, Va)) -> Result<Reply, End> {
    let api = loader.api();
    if let Some(status) = objects::refused_pointers(ctx, &[name, out]) {
        return Ok(status.reply());
    }
    let path = match needs::named_path(ctx, api, name.get())? {
        Named::Path(path) => path,
        Named::Fail(error) => return unopened(ctx, loader, error, out),
        Named::Raise(reply) => return Ok(reply),
    };
    let error = match read_whole(ctx, &path, Writers::Refused)? {
        Ok(Started::Reading(io, file)) => {
            // 出力先に書けないことは、ここで呼び出し元の例外になる。
            if let Err(reply) = ctx.write_or_raise(out, &[0; 4])? {
                needs::close_file(ctx, file);
                return Ok(reply);
            }
            ctx.dll_mut().image_reads.insert(io, Asked { loader, out });
            return Ok(Reply::Block(Pending::Whole { io, file, reader: Whole::Leaf(Dll::Gdiplus), answer: None }));
        }
        Ok(Started::Missing) => WinError::FILE_NOT_FOUND,
        Ok(Started::Empty) => WinError::FILE_INVALID,
        Err(Unstarted::NoDirectory) => WinError::PATH_NOT_FOUND,
        Err(Unstarted::Shared) => WinError::SHARING_VIOLATION,
        Err(Unstarted::Unopenable) => WinError::ACCESS_DENIED,
        Err(Unstarted::TooLarge | Unstarted::NoResources) => return Err(unsupported(api, GdiplusCase::UnmeasuredImage)),
    };
    unopened(ctx, loader, error, out)
}

/// 開けなかったファイルの答え: 最後のエラーを `error` にし、出力先に NULL を書いて失敗の状態。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 失敗の状態。書けなければ access violation @test(sake::guests gdipfile::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書いた後で止まる
fn unopened(ctx: &mut Ctx<'_, '_, Gdiplus>, loader: Loader, error: WinError, out: Va) -> Result<Reply, End> {
    let failed = ctx.fail(error, loader.failure().code())?;
    if matches!(failed, Reply::Return(_)) { objects::give_nothing(ctx, loader.failure(), out) } else { Ok(failed) }
}

/// ファイルを読み終えた。絵を作れれば出力先へ渡し、ファイルは開いたまま絵が持つ。
///
/// # 契約
/// - 拒む: 表に無いファイル、失敗か取消の終端と読む途中で変わったファイル、測っていない作りのファイルは `UnmeasuredImage`、呼び出し元の去った出力先は `End`
/// - 後: 読めないファイルは閉じて失敗の状態で、出力先は NULL のまま、最後のエラーは 0。画素を確保できなければ閉じて OutOfMemory。他は絵を渡して Ok、最後のエラーは 0 @test(sake::guests gdipfile::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 画素を写す途中で止まる
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, Asked, Finished) -> Result<Answered, End>)]
pub(crate) fn settled(ctx: &mut Ctx<'_, '_, Gdiplus>, Asked { loader, out }: Asked, Finished { io: _, file, outcome, data }: Finished<'_>) -> Result<Answered, End> {
    let api = loader.api();
    let unread = || unsupported(api, GdiplusCase::UnmeasuredImage);
    let expected = ctx.core().files.length(file).ok_or(state("読んでいる絵のファイルが表に無い"))?;
    let loaded = match loaded::load(whole_bytes(outcome, expected, data)?.ok_or_else(unread)?) {
        Ok(loaded) => loaded,
        Err(Refusal::Invalid) => {
            needs::close_file(ctx, file);
            return Ok(Answered { value: loader.failure().code(), error: WinError::SUCCESS });
        }
        Err(Refusal::Unmeasured) => return Err(unread()),
    };
    needs::keep_file(ctx, file);
    let key = match super::load::copied(ctx, api, &loaded)? {
        Ok(key) => key,
        Err(failed) => {
            let Reply::Return(value) = failed else { return Err(unread()) };
            needs::close_file(ctx, file);
            return Ok(Answered { value, error: WinError::NOT_ENOUGH_MEMORY });
        }
    };
    sheet::sheet_mut(ctx, key)?.source = Some(Source { flags: loaded.flags, stream: 0, holds: 0, file: Some(file) });
    let Reply::Return(value) = objects::give_object(ctx, api, Image { sheet: key }, out)? else { return Err(unread()) };
    Ok(Answered { value, error: WinError::SUCCESS })
}

/// `GdipLoadImageFromFile(名前, 出力先)`。
///
/// # 契約
/// - 拒む: [`open`] の拒むもの
/// - 後: [`open`] の答え @test(sake::guests gdipfile::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ファイルを開いた後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (Va, Va)) -> Result<Reply, End>)]
fn load_from_file(ctx: &mut Ctx<'_, '_, Gdiplus>, args: (Va, Va)) -> Result<Reply, End> {
    open(ctx, Loader::Load, args)
}

/// `GdipLoadImageFromFileICM(名前, 出力先)`。
///
/// # 契約
/// - 拒む: [`open`] の拒むもの
/// - 後: [`open`] の答え @test(sake::guests gdipfile::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ファイルを開いた後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (Va, Va)) -> Result<Reply, End>)]
fn load_from_file_icm(ctx: &mut Ctx<'_, '_, Gdiplus>, args: (Va, Va)) -> Result<Reply, End> {
    open(ctx, Loader::LoadIcm, args)
}

/// `GdipCreateBitmapFromFile(名前, 出力先)`。
///
/// # 契約
/// - 拒む: [`open`] の拒むもの
/// - 後: [`open`] の答え @test(sake::guests gdipfile::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ファイルを開いた後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (Va, Va)) -> Result<Reply, End>)]
fn create_from_file(ctx: &mut Ctx<'_, '_, Gdiplus>, args: (Va, Va)) -> Result<Reply, End> {
    open(ctx, Loader::Create, args)
}

/// `GdipCreateBitmapFromFileICM(名前, 出力先)`。
///
/// # 契約
/// - 拒む: [`open`] の拒むもの
/// - 後: [`open`] の答え @test(sake::guests gdipfile::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ファイルを開いた後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (Va, Va)) -> Result<Reply, End>)]
fn create_from_file_icm(ctx: &mut Ctx<'_, '_, Gdiplus>, args: (Va, Va)) -> Result<Reply, End> {
    open(ctx, Loader::CreateIcm, args)
}
