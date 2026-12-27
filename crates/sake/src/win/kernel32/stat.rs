//! ファイルの情報 (kernel32 の `GetFileAttributesExW`・`GetFileInformationByHandle`・`GetFileTime`・`SetFileTime`)。
//!
//! 時刻とファイルの番号は [`crate::svc::stamps`] が実行の間だけ覚える。属性は GetFileAttributes と同じ
//! ([`crate::win::kernel32::folders`])、長さは開いたハンドルの全てで共有する長さ。成功は最後のエラーを変えず、失敗は何も書かない
//! (guest/attrex.golden・guest/fileinfo.golden)。

use sake_num::{Absent, OrAbsent as _};
use crate::win::kernel32::look::marks_of_name;
use crate::end::End;
use crate::guest::Va;
use crate::svc::stamps::{Stamp, Wish, Wishes};
use crate::win::handles::Object;
use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::cases::Kernel32Case;
use crate::win::args::{DataLength, Number};
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::handles::Handle;
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::folders::{Chars, directory_bits, file_bits};
use crate::svc::files::FileKey;
use crate::win::kernel32::look::{Kind, Looked, length_of, look};
use crate::win::kernel32::notify::refuse_watched;
use crate::win::kernel32::seek::{Target, target};
use sake_kernel32_core::files::seek::split;
use crate::win::{Core, Env, Reply, state};

/// ファイルの情報の関数。
pub static APIS: [Api; 6] = [
    api!(Kernel32, "GetFileAttributesExA", get_file_attributes_ex_a),
    api!(Kernel32, "GetFileAttributesExW", portable get_file_attributes_ex_w),
    api!(Kernel32, "GetFileInformationByHandle", portable get_file_information_by_handle),
    api!(Kernel32, "GetFileInformationByHandleEx", portable get_file_information_by_handle_ex),
    api!(Kernel32, "GetFileTime", get_file_time),
    api!(Kernel32, "SetFileTime", portable set_file_time),
];

/// GetFileExInfoStandard。
const STANDARD: u32 = 0;
/// C: のボリュームの番号 (実機では装置ごとに違うので、0 でない決まった値)。
const VOLUME_SERIAL: u32 = 0x5A4B_4531;
/// FILE_ATTRIBUTE_NORMAL。
const NORMAL: u32 = 0x80;
/// 名前の数 (sake の記憶域はハードリンクを作らない)。
const LINKS: u32 = 1;

impl Core {
    /// 今のファイルの時刻 (FILETIME)。
    ///
    /// # 契約
    /// - 後: [`crate::svc::stamps::Stamps::clock`] の、今の時刻 @test(sake::guests filetimes::the_default_host_matches_windows)
    /// - 変える: self.files, env
    ///
    /// 篩型で絞らない: 時刻はどの値でも (足すだけ)
    #[flux_rs::spec(fn(&mut Self, &mut Env) -> u64)]
    pub(in crate::win) fn file_time(&mut self, env: &mut Env<'_>) -> u64 {
        self.files.clock(env.kernel.now(), || env.host.wall().utc)
    }
}

/// 今のファイルの時刻 (FILETIME)。
///
/// # 契約
/// - 後: [`Core::file_time`] の答え @test(sake::guests filetimes::the_default_host_matches_windows)
/// - 変える: ctx
///
/// 篩型で絞らない: 時刻はどの値でも (足すだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>) -> u64)]
pub fn file_time(ctx: &mut Ctx<'_, '_, Kernel32>) -> u64 {
    let (_, core, env) = ctx.parts();
    core.file_time(env)
}

/// 作った・触れた・書いた時刻の並び (FILETIME 三つの DWORD、下の半分が先)。
///
/// # 契約
/// - 後: 作った時刻、触れた時刻、書いた時刻の順の、下と上の半分 @kani(stat_fields)
///
/// 篩型で絞らない: 時刻はどの値でも (分けるだけ)
fn times(stamp: Stamp) -> [u32; 6] {
    let [(a, b), (c, d), (e, f)] = [stamp.created, stamp.accessed, stamp.written].map(split);
    [a, b, c, d, e, f]
}

/// WIN32_FILE_ATTRIBUTE_DATA の欄。
///
/// # 契約
/// - 後: 属性、三つの時刻、長さの上と下の半分 @kani(stat_fields)
///
/// 篩型で絞らない: 欄はどの値でも (並べるだけ)
fn attribute_data(attributes: u32, stamp: Stamp, len: u64) -> [u32; 9] {
    let [a, b, c, d, e, f] = times(stamp);
    let (low, high) = split(len);
    [attributes, a, b, c, d, e, f, high, low]
}

/// BY_HANDLE_FILE_INFORMATION の欄。
///
/// # 契約
/// - 後: 属性、三つの時刻、ボリュームの番号、長さの上と下の半分、名前の数 `links`、ファイルの番号の上と下の半分 @kani(stat_fields)
///
/// 篩型で絞らない: 欄はどの値でも (並べるだけ)
fn handle_information(attributes: u32, stamp: Stamp, len: u64, links: u32) -> [u32; 13] {
    let [attributes, a, b, c, d, e, f, high, low] = attribute_data(attributes, stamp, len);
    let (number_low, number_high) = split(stamp.number);
    [attributes, a, b, c, d, e, f, VOLUME_SERIAL, high, low, links, number_high, number_low]
}

/// パイプの端の BY_HANDLE_FILE_INFORMATION の欄。`len` は長さに見える数、`number` はファイルの番号。
///
/// # 契約
/// - 後: 属性は FILE_ATTRIBUTE_NORMAL、三つの時刻とボリュームの番号は 0、長さの上と下の半分、名前の数 1、番号の上と下の半分 @kani(stat_fields) @test(sake::guests pipedup::the_default_host_matches_windows)
///
/// 篩型で絞らない: 欄はどの値でも (並べるだけ)
fn pipe_information(len: u64, number: u64) -> [u32; 13] {
    let ((low, high), (number_low, number_high)) = (split(len), split(number));
    [NORMAL, 0, 0, 0, 0, 0, 0, 0, high, low, LINKS, number_high, number_low]
}

/// DWORD の並び `fields` のバイト。
///
/// # 契約
/// - 後: 各々のリトルエンディアンの 4 バイトを並べたもの @test(sake::guests attrex::the_default_host_matches_windows)
///
/// 篩型で絞らない: 欄はどの値でも (並べるだけ)
fn bytes_of(fields: &[u32]) -> Vec<u8> {
    fields.iter().flat_map(|field| field.to_le_bytes()).collect()
}

/// A 版か W 版の GetFileAttributesEx の答え。
///
/// # 契約
/// - 拒む: [`look`] の拒む名前
/// - 後: 水準が 0 でなければ (名前より先に) ERROR_INVALID_PARAMETER、NULL か空の名前は ERROR_PATH_NOT_FOUND、無いか名前の誤りは GetFileAttributesW と同じ最後のエラーで FALSE。有れば属性・時刻・長さ (ディレクトリは 0) を書いて TRUE (最後のエラーは変えない) @test(sake::guests attrex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, Chars, (Va, Number, Va)) -> Result<Reply, End>)]
fn get_file_attributes_ex(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, chars: Chars, (name, level, out): (Va, Number, Va)) -> Result<Reply, End> {
    if level.0 != STANDARD {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    if name.get() == 0 {
        return ctx.fail(WinError::PATH_NOT_FOUND, FALSE);
    }
    let seen = match look(ctx, api, name.get(), chars)? {
        Looked::There(seen) => seen,
        Looked::Fail(error) => return ctx.fail(error, FALSE),
        Looked::Raise(reply) => return Ok(reply),
    };
    let len = match seen.kind {
        Kind::File => length_of(ctx, &seen.path).map_err(End::Host)?,
        Kind::Directory => 0,
    };
    let now = file_time(ctx);
    let stamp = ctx.parts().1.files.stamp(&seen.path.folded(), now);
    if let Err(reply) = ctx.write_or_raise(out, &bytes_of(&attribute_data(seen.attributes, stamp, len)))? {
        return Ok(reply);
    }
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 拒む: `get_file_attributes_ex` の拒むもの
/// - 後: `get_file_attributes_ex` の答え (名前は ANSI) @test(sake::guests attrex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `get_file_attributes_ex` の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Number, Va)) -> Result<Reply, End>)]
fn get_file_attributes_ex_a(ctx: &mut Ctx<'_, '_, Kernel32>, args: (Va, Number, Va)) -> Result<Reply, End> {
    get_file_attributes_ex(ctx, "GetFileAttributesExA", Chars::Ansi, args)
}

/// # 契約
/// - 拒む: GetFileAttributesExA と同じ
/// - 後: GetFileAttributesExA と同じ (名前は UTF-16) @test(sake::guests attrex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `get_file_attributes_ex` の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Number, Va)) -> Result<Reply, End>)]
fn get_file_attributes_ex_w(ctx: &mut Ctx<'_, '_, Kernel32>, args: (Va, Number, Va)) -> Result<Reply, End> {
    get_file_attributes_ex(ctx, "GetFileAttributesExW", Chars::Wide, args)
}

/// 開いているファイルの情報。
pub struct Opened {
    /// BY_HANDLE_FILE_INFORMATION の欄。
    fields: [u32; 13],
    /// 作った・触れた・書いた時刻。
    pub times: [u64; 3],
}

/// ハンドル `handle` の指すファイルの情報。`no_device` は NUL に無い情報を聞かれた関数の答える誤り。
///
/// # 契約
/// - 拒む: [`target`] の拒むハンドル
/// - 後: ファイルとパイプの端ならその情報 (パイプの時刻は 0)、NUL は `no_device`、他の種類と無効なハンドルは ERROR_INVALID_HANDLE の `Err` @test(sake::guests fileinfo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ハンドルの指すファイルの情報が表に無い内部の食い違い
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, u32, WinError) -> Result<Result<Opened, WinError>, End>)]
pub fn opened(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, handle: u32, no_device: WinError) -> Result<Result<Opened, WinError>, End> {
    if let Some(Object::Directory(key)) = ctx.core().handles.get(Handle(handle)) {
        return opened_directory(ctx, key);
    }
    let key = match target(ctx, api, handle)? {
        Target::File(key) => key,
        Target::Pipe(end) => {
            let pipes = &ctx.dll().pipes;
            let len = match pipes.extent(end).ok_or(state("ハンドルの指すパイプが無い"))? {
                (_, Ok(len)) => len,
                (_, Err(error)) => return Ok(Err(error)),
            };
            let number = pipes.number(end).ok_or(state("ハンドルの指すパイプが無い"))?;
            return Ok(Ok(Opened { fields: pipe_information(len, number), times: [0; 3] }));
        }
        Target::Null => return Ok(Err(no_device)),
        Target::Fail(error) => return Ok(Err(error)),
    };
    let files = &ctx.core().files;
    let path = files.path(key).ok_or(state("ハンドルの指すファイルが無い"))?.clone();
    let len = files.length(key).ok_or(state("ファイルの長さが無い"))?;
    let attributes = file_bits(marks_of_name(ctx, &path));
    let now = file_time(ctx);
    let stamp = ctx.parts().1.files.stamp(&path, now);
    // ディレクトリの名前の数は 1 (guest/fileinfo.golden)。
    let host_path = path.clone().into_path();
    let links = ctx.env().host.identify(&host_path).map_err(End::Host)?.map(|identity| identity.links).absent(Absent::Declined, LINKS);
    Ok(Ok(Opened { fields: handle_information(attributes, stamp, len, links), times: [stamp.created, stamp.accessed, stamp.written] }))
}

/// 開いたディレクトリ `key` の情報。長さは 0、名前の数は 1。
///
/// # 契約
/// - 拒む: 無い鍵は内部の不変条件の違反
/// - 後: 属性はディレクトリとしての印、時刻と番号は道筋のもの @test(sake::guests dirhandle::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 記憶域の失敗
fn opened_directory(ctx: &mut Ctx<'_, '_, Kernel32>, key: FileKey) -> Result<Result<Opened, WinError>, End> {
    let path = ctx.core().files.directory(key).ok_or(state("ハンドルの指すディレクトリが無い"))?.path().clone();
    let marks = marks_of_name(ctx, &path);
    let now = file_time(ctx);
    let stamp = ctx.parts().1.files.stamp(&path, now);
    Ok(Ok(Opened { fields: handle_information(directory_bits(marks), stamp, 0, LINKS), times: [stamp.created, stamp.accessed, stamp.written] }))
}

/// # 契約
/// - 拒む: [`target`] の拒むハンドル (読み書きの途中のファイル、コンソールなど)
/// - 後: ファイルかパイプの端なら 52 バイトの情報を書いて TRUE (最後のエラーは変えない)、NUL は何も書かずに ERROR_INVALID_FUNCTION、他は何も書かずに ERROR_INVALID_HANDLE で FALSE @test(sake::guests fileinfo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle, Va)) -> Result<Reply, End>)]
fn get_file_information_by_handle(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, out): (Handle, Va)) -> Result<Reply, End> {
    // 標準の出力とエラーは、受け取る側のあるパイプ (GetFileType と同じ)。
    let fields = if matches!(ctx.core().handles.get(handle), Some(Object::ConsoleOutput(_))) {
        pipe_information(0, 0)
    } else {
        match opened(ctx, "GetFileInformationByHandle", handle.0, WinError::INVALID_FUNCTION)? {
            Ok(opened) => opened.fields,
            Err(error) => return ctx.fail(error, FALSE),
        }
    };
    if let Err(reply) = ctx.write_or_raise(out, &bytes_of(&fields))? {
        return Ok(reply);
    }
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 拒む: [`target`] の拒むハンドル
/// - 後: ファイルなら、NULL でない指し先に作った・触れた・書いた時刻 (パイプの端は 0) を書いて TRUE (最後のエラーは変えない)、NUL は ERROR_INVALID_PARAMETER、他は ERROR_INVALID_HANDLE で FALSE @test(sake::guests fileinfo::the_default_host_matches_windows) @test(sake::guests filetimes::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の時刻を書いた後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle, Va, Va, Va)) -> Result<Reply, End>)]
fn get_file_time(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, created, accessed, written): (Handle, Va, Va, Va)) -> Result<Reply, End> {
    let times = match opened(ctx, "GetFileTime", handle.0, WinError::INVALID_PARAMETER)? {
        Ok(opened) => opened.times,
        Err(error) => return ctx.fail(error, FALSE),
    };
    for (at, time) in [created, accessed, written].into_iter().zip(times) {
        if at.get() != 0
            && let Err(reply) = ctx.write_or_raise(at, &time.to_le_bytes())?
        {
            return Ok(reply);
        }
    }
    Ok(Reply::Return(TRUE))
}

/// SetFileTime に渡した時刻 `time` の求め。
///
/// # 契約
/// - 拒む: 全てのビットが立つ値を除く負の値 (Windows で測っていない) は `UnmeasuredFileTime`
/// - 後: 0 は何もしない、全てのビットが立つ値は動かさない、他はその時刻にする @kani(file_time_wishes) @test(sake::guests timekeep::the_default_host_matches_windows)
///
/// 篩型で絞らない: 時刻はどの値でも (分けるだけ)
#[flux_rs::spec(fn(u64) -> Result<Wish, Kernel32Case>)]
pub(in crate::win) const fn wish(time: u64) -> Result<Wish, Kernel32Case> {
    match time {
        0 => Ok(Wish::Leave),
        u64::MAX => Ok(Wish::Pin),
        _ if time >> 63 != 0 => Err(Kernel32Case::UnmeasuredFileTime),
        _ => Ok(Wish::Set(time)),
    }
}

/// `SetFileTime(ハンドル, 作った時刻, 触れた時刻, 書いた時刻)`。
///
/// # 契約
/// - 拒む: [`target`] と [`wish`] の拒むもの、パイプの端と NUL、ディレクトリの変化の通知があること (伝わる変化を測っていない)
/// - 後: 属性を変えられるように開いたファイルなら、NULL でも 0 でもない時刻を決めて TRUE (最後のエラーは変えない)。決めた触れた時刻と書いた時刻は、そのハンドルで書いても動かない。属性を変えられないハンドルは ERROR_ACCESS_DENIED、ファイルでないハンドルは ERROR_INVALID_HANDLE で FALSE @test(sake::guests instcalls::the_default_host_matches_windows) @test(sake::guests timekeep::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle, Va, Va, Va)) -> Result<Reply, End>)]
fn set_file_time(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, created, accessed, written): (Handle, Va, Va, Va)) -> Result<Reply, End> {
    const API: &str = "SetFileTime";
    let mut asked = [Wish::Leave; 3];
    for (wanted, at) in asked.iter_mut().zip([created, accessed, written]) {
        if at.get() != 0 {
            match ctx.read_or_raise::<[u8; 8]>(at)? {
                Ok(time) => *wanted = wish(u64::from_le_bytes(time)).map_err(|case| unsupported(API, case))?,
                Err(reply) => return Ok(reply),
            }
        }
    }
    let [created, accessed, written] = asked;
    let wishes = Wishes { created, accessed, written };
    if let Some(Object::Directory(key)) = ctx.core().handles.get(handle) {
        if !ctx.core().files.directory(key).ok_or(state("ハンドルの指すディレクトリが無い"))?.stampable() {
            return ctx.fail(WinError::ACCESS_DENIED, FALSE);
        }
        refuse_watched(ctx, API, Kernel32Case::SetTimeWatched)?;
        let now = file_time(ctx);
        ctx.parts().1.files.set_directory_times(key, wishes, now);
        return Ok(Reply::Return(TRUE));
    }
    let key = match target(ctx, API, handle.0)? {
        Target::File(key) => key,
        Target::Pipe(_) | Target::Null => return Err(unsupported(API, Kernel32Case::SetTimeOtherHandle)),
        Target::Fail(error) => return ctx.fail(error, FALSE),
    };
    if !ctx.core().files.get(key).ok_or(state("ハンドルの指すファイルが無い"))?.stampable() {
        return ctx.fail(WinError::ACCESS_DENIED, FALSE);
    }
    refuse_watched(ctx, API, Kernel32Case::SetTimeWatched)?;
    let now = file_time(ctx);
    ctx.parts().1.files.set_times(key, wishes, now);
    Ok(Reply::Return(TRUE))
}

#[cfg(kani)]
mod proofs;

/// FILE_INFO_BY_HANDLE_CLASS の FileNameInfo。
const FILE_NAME_INFO: u32 = 2;
/// FILE_NAME_INFO の大きさ (長さの欄と、名前の初めの 1 単位、揃え)。
const FILE_NAME_INFO_SIZE: u32 = 8;

/// `GetFileInformationByHandleEx` の FileNameInfo (パイプの名前)。C のランタイムや Rust の標準ライブラリは、標準の流れが端末の
/// パイプ (msys・cygwin) かを名前で調べる。
///
/// # 契約
/// - 拒む: 他の情報の種類、ファイルと NUL、FILE_NAME_INFO より小さい入れ物は扱わない
/// - 後: パイプの端と標準出力と標準エラーは、名前の長さ 0 を書いて TRUE (名前の無いパイプ、guest/pipename.golden)。他のハンドルは ERROR_INVALID_HANDLE で FALSE @test(sake::guests pipename::the_default_host_matches_windows) @test(sake::guests x64pipename::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書くか最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle, Number, Va, DataLength)) -> Result<Reply, End>)]
fn get_file_information_by_handle_ex(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, class, out, size): (Handle, Number, Va, DataLength)) -> Result<Reply, End> {
    const API: &str = "GetFileInformationByHandleEx";
    if class.0 != FILE_NAME_INFO || size.0 < FILE_NAME_INFO_SIZE {
        return Err(unsupported(API, Kernel32Case::FileInformationClass));
    }
    if !matches!(ctx.core().handles.get(handle), Some(Object::ConsoleOutput(_))) {
        match target(ctx, API, handle.0)? {
            Target::Pipe(_) => {}
            Target::File(_) | Target::Null => return Err(unsupported(API, Kernel32Case::FileInformationClass)),
            Target::Fail(error) => return ctx.fail(error, FALSE),
        }
    }
    if let Err(reply) = ctx.write_or_raise(out, &0u32.to_le_bytes())? {
        return Ok(reply);
    }
    Ok(Reply::Return(TRUE))
}
