//! ディスクの空きとドライブの並び (kernel32 の `GetDiskFreeSpaceA`・`GetDiskFreeSpaceExA`・`GetLogicalDriveStringsA`)。
//!
//! sake の機械のドライブは C: だけ ([`crate::win::kernel32::folders`] の GetDriveTypeA と同じ) で、その大きさは sake の
//! 機械の決まり (`VOLUME`: 512 バイトのセクタ 8 つのクラスタが 16M 個の 64 GiB、空きはその半分) で、ホストの記憶域の
//! 大きさに依らない (同じゲストはどのホストでも同じ答えを読む)。Windows で測ったのは名前の形と最後のエラー、値の関係
//! (空き ≤ 全体、セクタとクラスタは 2 の冪、Ex の全体と空き = A のクラスタの数 × クラスタの大きさ、使える分 ≤ 空き。
//! guest/fileattr.golden の disk.*)。

use crate::win::cases::Kernel32Case;
use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::error::WinError;
use crate::win::kernel32::folders::{Chars, Kind, kind_of, read_text};
use crate::win::kernel32::path::{BACKSLASH, COLON, PathError, drive_letter, encode_units, ending_of, resolve_wide, separator, terminated, verbatim};
use crate::host::{Create, OpenHow, StorageError};
use crate::text::Wide;
use crate::win::Reply;
use crate::end::End;
use crate::guest::Va;
use crate::win::ctx::{Capacity, Ctx};
use crate::win::kernel32::Kernel32;
use crate::win::state;

/// ディスクの空きとドライブの並びの関数。
pub static APIS: [Api; 9] = [
    api!(Kernel32, "GetDiskFreeSpaceA", get_disk_free_space_a),
    api!(Kernel32, "GetDiskFreeSpaceExA", get_disk_free_space_ex_a),
    api!(Kernel32, "GetDiskFreeSpaceExW", get_disk_free_space_ex_w),
    api!(Kernel32, "GetDiskFreeSpaceW", get_disk_free_space_w),
    api!(Kernel32, "GetDriveTypeA", get_drive_type_a),
    api!(Kernel32, "GetDriveTypeW", get_drive_type_w),
    api!(Kernel32, "GetLogicalDrives", get_logical_drives),
    api!(Kernel32, "GetLogicalDriveStringsA", get_logical_drive_strings_a),
    api!(Kernel32, "GetLogicalDriveStringsW", get_logical_drive_strings_w),
];

/// sake の機械の C: の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Volume {
    /// クラスタあたりのセクタ。
    sectors_per_cluster: u32,
    /// セクタあたりのバイト。
    bytes_per_sector: u32,
    /// 空いているクラスタ。
    free_clusters: u32,
    /// 全てのクラスタ。
    clusters: u32,
}

/// sake の機械の C: (64 GiB、空き 32 GiB)。
const VOLUME: Volume = Volume { sectors_per_cluster: 8, bytes_per_sector: 512, free_clusters: 0x0080_0000, clusters: 0x0100_0000 };

impl Volume {
    /// クラスタの数 `clusters` のバイト。
    ///
    /// # 契約
    /// - 後: `clusters` × クラスタあたりのセクタ × セクタあたりのバイト (`VOLUME` の形では u64 で溢れない、溢れる形は u64 の上限で止まる) @test(sake::guests fileattr::the_default_host_matches_windows) @kani(volume_values_are_consistent)
    ///
    /// 篩型で絞らない: 数はどの値でも (掛けるだけ)
    #[flux_rs::spec(fn(Self, u32) -> u64)]
    fn bytes(self, clusters: u32) -> u64 {
        u64::from(clusters).saturating_mul(u64::from(self.sectors_per_cluster)).saturating_mul(u64::from(self.bytes_per_sector))
    }
}

/// 関数の形 (無いディレクトリの答えだけが違う)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Form {
    /// GetDiskFreeSpaceA (無いディレクトリは ERROR_FILE_NOT_FOUND)。
    Clusters,
    /// GetDiskFreeSpaceExA (無いディレクトリは ERROR_PATH_NOT_FOUND)。
    Bytes,
}

/// 名前 `root` (NULL なら現在のドライブ) の指すドライブが C: かを確かめる。
///
/// # 契約
/// - 拒む: `\\?\` に C: の根の他が続く名前、`resolve_wide` の扱わない名前は `api` の `Unsupported`。記憶域の失敗は `End`
/// - 後: NULL、C: の根 (`\`・`C:`・`C:\`・`C:/`・`\\?\C:\`)、在るディレクトリ (区切りで終わってもよい) は `Ok`。空の名前と C: でないドライブは ERROR_PATH_NOT_FOUND、ファイルは ERROR_DIRECTORY、無いディレクトリは `form` が `Clusters` なら ERROR_FILE_NOT_FOUND で `Bytes` なら ERROR_PATH_NOT_FOUND、途中が無ければ ERROR_PATH_NOT_FOUND、名前の誤りはそのエラー (disk.*)。読めなければ access violation の返事 @test(sake::guests fileattr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読む途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, Va, Chars, Form) -> Result<Result<Result<(), WinError>, Reply>, End>)]
fn drive_of(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, root: Va, chars: Chars, form: Form) -> Result<Result<Result<(), WinError>, Reply>, End> {
    if root.get() == 0 {
        return Ok(Ok(Ok(())));
    }
    let text = match read_text(ctx, api, root.get(), chars)? {
        Ok(text) => text,
        Err(reply) => return Ok(Err(reply)),
    };
    if let Some(rest) = verbatim(text.units()) {
        return if c_root(rest) { Ok(Ok(Ok(()))) } else { Err(unsupported(api, Kernel32Case::DiskFreeUnmeasuredName)) };
    }
    if other_drive(text.units()) {
        return Ok(Ok(Err(WinError::PATH_NOT_FOUND)));
    }
    let path = match resolve_wide(&text, &ctx.dll().current_dir) {
        Ok(path) => path,
        Err(PathError::Guest(error)) => return Ok(Ok(Err(error))),
        Err(PathError::Unsupported(case)) => return Err(unsupported(api, case)),
    };
    if path.parts().is_empty() {
        return Ok(Ok(Ok(())));
    }
    Ok(Ok(match kind_of(ctx, &path, ending_of(text.units()))? {
        Ok(Kind::Directory) => Ok(()),
        Ok(Kind::File) => Err(WinError::DIRECTORY),
        Err(WinError::FILE_NOT_FOUND) => Err(missing_directory(form)),
        Err(error) => Err(error),
    }))
}

/// 無いディレクトリの最後のエラー。
///
/// # 契約
/// - 後: `Clusters` は ERROR_FILE_NOT_FOUND、`Bytes` は ERROR_PATH_NOT_FOUND (disk.missing_dir) @test(sake::guests fileattr::the_default_host_matches_windows) @kani(volume_values_are_consistent)
const fn missing_directory(form: Form) -> WinError {
    match form {
        Form::Clusters => WinError::FILE_NOT_FOUND,
        Form::Bytes => WinError::PATH_NOT_FOUND,
    }
}

/// 名前の単位 `text` が C: の根 (`C:\`・`c:\`・`C:/`) か。
///
/// # 契約
/// - 後: 3 単位で、C か c、`:`、区切り @test(sake::guests fileattr::the_default_host_matches_windows) @kani(drive_names)
///
/// 篩型で絞らない: 単位はゲストの値で、u16 の全ての値をとる
#[flux_rs::spec(fn(&[u16]) -> bool)]
fn c_root(text: &[u16]) -> bool {
    text.len() == 3 && drive_letter(text).is_some_and(|letter| letter.eq_ignore_ascii_case(&b'C')) && text.last().copied().is_some_and(separator)
}

/// 名前の単位 `text` が C: でないドライブで始まるか。
///
/// # 契約
/// - 後: 英字と `:` で始まり、英字が C か c でない @test(sake::guests fileattr::the_default_host_matches_windows) @kani(drive_names)
///
/// 篩型で絞らない: 単位はゲストの値で、u16 の全ての値をとる
#[flux_rs::spec(fn(&[u16]) -> bool)]
fn other_drive(text: &[u16]) -> bool {
    drive_letter(text).is_some_and(|letter| !letter.eq_ignore_ascii_case(&b'C'))
}

/// 番地 `out` (NULL なら書かない) へ `bytes` を書く。
///
/// # 契約
/// - 拒む: 書けなければアクセス違反の返事
/// - 後: NULL でなければ `bytes` を書く @test(sake::guests fileattr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, Va, &[u8]) -> Result<Result<(), Reply>, End>)]
fn put(ctx: &mut Ctx<'_, '_, Kernel32>, out: Va, bytes: &[u8]) -> Result<Result<(), Reply>, End> {
    if out.get() == 0 {
        return Ok(Ok(()));
    }
    ctx.write_or_raise(out, bytes)
}

/// A 版か W 版の GetDiskFreeSpace。
///
/// # 契約
/// - 拒む: `drive_of` の拒むもの。書けない出力先はアクセス違反の返事
/// - 後: ドライブが C: なら、NULL でない出力先へクラスタあたりのセクタ・セクタあたりのバイト・空いているクラスタ・全てのクラスタを書いて TRUE (最後のエラーは変えない)。他は `drive_of` のエラーで FALSE (disk.*) @test(sake::guests fileattr::the_default_host_matches_windows) @test(sake::guests volinfo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読むか書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, Chars, (Va, Va, Va, Va, Va)) -> Result<Reply, End>)]
fn get_disk_free_space(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, chars: Chars, (root, sectors, bytes, free, total): (Va, Va, Va, Va, Va)) -> Result<Reply, End> {
    match drive_of(ctx, api, root, chars, Form::Clusters)? {
        Ok(Ok(())) => {}
        Ok(Err(error)) => return ctx.fail(error, FALSE),
        Err(reply) => return Ok(reply),
    }
    for (out, value) in [(sectors, VOLUME.sectors_per_cluster), (bytes, VOLUME.bytes_per_sector), (free, VOLUME.free_clusters), (total, VOLUME.clusters)] {
        if let Err(reply) = put(ctx, out, &value.to_le_bytes())? {
            return Ok(reply);
        }
    }
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 拒む: `get_disk_free_space` の拒むもの
/// - 後: `get_disk_free_space` の答え (名前は既定の ANSI コードページ) @test(sake::guests fileattr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `get_disk_free_space` の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Va, Va, Va, Va)) -> Result<Reply, End>)]
fn get_disk_free_space_a(ctx: &mut Ctx<'_, '_, Kernel32>, args: (Va, Va, Va, Va, Va)) -> Result<Reply, End> {
    get_disk_free_space(ctx, "GetDiskFreeSpaceA", Chars::Ansi, args)
}

/// # 契約
/// - 拒む: `get_disk_free_space` の拒むもの
/// - 後: `get_disk_free_space` の答え (名前は UTF-16) @test(sake::guests volinfo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `get_disk_free_space` の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Va, Va, Va, Va)) -> Result<Reply, End>)]
fn get_disk_free_space_w(ctx: &mut Ctx<'_, '_, Kernel32>, args: (Va, Va, Va, Va, Va)) -> Result<Reply, End> {
    get_disk_free_space(ctx, "GetDiskFreeSpaceW", Chars::Wide, args)
}

/// A 版か W 版の GetDiskFreeSpaceEx。
///
/// # 契約
/// - 拒む: `drive_of` の拒むもの。書けない出力先はアクセス違反の返事
/// - 後: ドライブが C: なら、NULL でない出力先へ使える空きのバイト (空きと同じ)・全体のバイト・空きのバイトを書いて TRUE (最後のエラーは変えない)。他は `drive_of` のエラーで FALSE (disk.*) @test(sake::guests fileattr::the_default_host_matches_windows) @test(sake::guests volinfo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読むか書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, Chars, (Va, Va, Va, Va)) -> Result<Reply, End>)]
fn get_disk_free_space_ex(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, chars: Chars, (root, available, total, free): (Va, Va, Va, Va)) -> Result<Reply, End> {
    match drive_of(ctx, api, root, chars, Form::Bytes)? {
        Ok(Ok(())) => {}
        Ok(Err(error)) => return ctx.fail(error, FALSE),
        Err(reply) => return Ok(reply),
    }
    let free_bytes = VOLUME.bytes(VOLUME.free_clusters);
    for (out, value) in [(available, free_bytes), (total, VOLUME.bytes(VOLUME.clusters)), (free, free_bytes)] {
        if let Err(reply) = put(ctx, out, &value.to_le_bytes())? {
            return Ok(reply);
        }
    }
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 拒む: `get_disk_free_space_ex` の拒むもの
/// - 後: `get_disk_free_space_ex` の答え (名前は既定の ANSI コードページ) @test(sake::guests fileattr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `get_disk_free_space_ex` の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Va, Va, Va)) -> Result<Reply, End>)]
fn get_disk_free_space_ex_a(ctx: &mut Ctx<'_, '_, Kernel32>, args: (Va, Va, Va, Va)) -> Result<Reply, End> {
    get_disk_free_space_ex(ctx, "GetDiskFreeSpaceExA", Chars::Ansi, args)
}

/// # 契約
/// - 拒む: `get_disk_free_space_ex` の拒むもの
/// - 後: `get_disk_free_space_ex` の答え (名前は UTF-16) @test(sake::guests volinfo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `get_disk_free_space_ex` の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Va, Va, Va)) -> Result<Reply, End>)]
fn get_disk_free_space_ex_w(ctx: &mut Ctx<'_, '_, Kernel32>, args: (Va, Va, Va, Va)) -> Result<Reply, End> {
    get_disk_free_space_ex(ctx, "GetDiskFreeSpaceExW", Chars::Wide, args)
}

/// 機械のドライブの文字。ドライブは C: だけ。
const DRIVES: [u8; 1] = [b'C'];

/// 一つのドライブの根の長さ (`C:\` と終わりの 0) の文字の数。
const ROOT_LEN: u32 = 4;

/// `count` 個のドライブの根の並びを大きさ `size` の入れ物へ書く数と、返す値。
///
/// # 契約
/// - 後: 書く数は、後ろの終わりの 0 まで入る数 (`count` まで)。返すのは、全て書けば終わりの 0 を除いた長さ、他は含めた長さ @test(sake::guests drivestr::the_default_host_matches_windows) @kani(drive_strings_answers)
///
/// 篩型で絞らない: 数と大きさはどの値でも (溢れれば u32 の上限で止まる)
#[flux_rs::sig(fn(u32, u32) -> (u32, u32))]
const fn drive_strings_answer(count: u32, size: u32) -> (u32, u32) {
    let fit = size.saturating_sub(1) / ROOT_LEN;
    let length = count.saturating_mul(ROOT_LEN);
    if fit < count { (fit, length.saturating_add(1)) } else { (count, length) }
}

/// ドライブの文字の並びのビット (A が 0)。
///
/// # 契約
/// - 後: 英大文字 `x` ごとに `x - 'A'` のビットを立てた和 (英大文字でなければ立てない) @kani(drive_masks) @test(sake::guests volinfo::the_default_host_matches_windows)
///
/// 篩型で絞らない: 文字はどの値でも (範囲の外は数えない)
#[flux_rs::spec(fn(&[u8]) -> u32)]
const fn drive_mask(mut letters: &[u8]) -> u32 {
    let mut mask = 0;
    while let Some((letter, rest)) = letters.split_first() {
        if letter.is_ascii_uppercase() {
            mask |= 1 << (*letter & 0x1F).saturating_sub(1);
        }
        letters = rest;
    }
    mask
}

/// 機械のドライブのビットの並び。
///
/// # 契約
/// - 後: [`DRIVES`] の [`drive_mask`]。最後のエラーは変えない @test(sake::guests volinfo::the_default_host_matches_windows)
fn get_logical_drives(_ctx: &mut Ctx<'_, '_, Kernel32>, (): ()) -> Result<Reply, End> {
    Ok(Reply::Return(drive_mask(&DRIVES)))
}

/// 機械のドライブの根を並べて書く (A 版と W 版の GetLogicalDriveStrings)。
///
/// # 契約
/// - 拒む: なし。書く先に書けなければ access violation
/// - 後: [`drive_strings_answer`] の数だけ、それぞれ 0 で終わるドライブの根 ([`DRIVES`] の `x:\`) を文字の形 `chars` で並べて終わりの 0 を書き (一つも書かなければ終わりの 0 も書かない)、長さを文字の数で返す。最後のエラーは変えない @test(sake::guests drivestr::the_default_host_matches_windows) @test(sake::guests volinfo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, Chars, u32, Va) -> Result<Reply, End>)]
fn logical_drive_strings(ctx: &mut Ctx<'_, '_, Kernel32>, chars: Chars, size: u32, buffer: Va) -> Result<Reply, End> {
    let count = u32::try_from(DRIVES.len()).map_err(|_| state("ドライブの数"))?;
    let (written, returned) = drive_strings_answer(count, size);
    let mut roots: Vec<u16> = Vec::new();
    for letter in DRIVES.iter().take(crate::guest::host_len(written)) {
        roots.extend([u16::from(*letter), COLON, BACKSLASH, 0]);
    }
    if roots.is_empty() {
        return Ok(Reply::Return(returned));
    }
    let bytes = match chars {
        Chars::Wide => terminated(&roots),
        // 根は ASCII だけなので、どの既定の ANSI コードページでも一つの単位が一つのバイト。
        Chars::Ansi => {
            roots.push(0);
            encode_units(&roots, ctx.core().code_page).map_err(|_| state("ドライブの根を ANSI にできない"))?
        }
    };
    if let Err(reply) = ctx.write_or_raise(buffer, &bytes)? {
        return Ok(reply);
    }
    Ok(Reply::Return(returned))
}

/// # 契約
/// - 拒む: `logical_drive_strings` の拒むもの
/// - 後: `logical_drive_strings` の答え (文字は既定の ANSI コードページ) @test(sake::guests drivestr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `logical_drive_strings` の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Capacity, Va)) -> Result<Reply, End>)]
fn get_logical_drive_strings_a(ctx: &mut Ctx<'_, '_, Kernel32>, (Capacity(size), buffer): (Capacity, Va)) -> Result<Reply, End> {
    logical_drive_strings(ctx, Chars::Ansi, size, buffer)
}

/// # 契約
/// - 拒む: `logical_drive_strings` の拒むもの
/// - 後: `logical_drive_strings` の答え (文字は UTF-16) @test(sake::guests volinfo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `logical_drive_strings` の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Capacity, Va)) -> Result<Reply, End>)]
fn get_logical_drive_strings_w(ctx: &mut Ctx<'_, '_, Kernel32>, (Capacity(size), buffer): (Capacity, Va)) -> Result<Reply, End> {
    logical_drive_strings(ctx, Chars::Wide, size, buffer)
}

/// DRIVE_NO_ROOT_DIR (根でない、または無いドライブ)。
const DRIVE_NO_ROOT_DIR: u32 = 1;
/// DRIVE_FIXED (sake の C: は固定のドライブ)。
const DRIVE_FIXED: u32 = 3;

/// ドライブの種類を答える。sake の機械のドライブは C: だけで、固定のドライブ。Windows 実機で測った答え
/// (guest/trialmisc.golden の drive.*): NULL・`\`・`C:`・`C:\`・`C:/`・`\\?\C:\` は DRIVE_FIXED、空の名前と
/// 無いドライブの根は DRIVE_NO_ROOT_DIR。区切りで終わる在るディレクトリは DRIVE_FIXED で最後のエラーを
/// ERROR_NOT_A_REPARSE_POINT にし、区切りで終わらない在るディレクトリは DRIVE_NO_ROOT_DIR。
///
/// # 契約
/// - 拒む: 名前が読めなければ例外。無いドライブの根でないパス、在るディレクトリでも根でもないパス、他の形 (相対・UNC) は `Unsupported`
/// - 後: 上の答え。ERROR_NOT_A_REPARSE_POINT の他は最後のエラーを変えない @test(sake::guests trialmisc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読むか最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, Chars, Va) -> Result<Reply, End>)]
fn get_drive_type(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, chars: Chars, root: Va) -> Result<Reply, End> {
    if root.get() == 0 {
        return Ok(Reply::Return(DRIVE_FIXED));
    }
    let text = match read_text(ctx, api, root.get(), chars)? {
        Ok(text) => text,
        Err(reply) => return Ok(reply),
    };
    let text = verbatim(text.units()).map_or(text.clone(), |rest| Wide::new(rest.to_vec()));
    match drive_root(text.units()) {
        Root::Empty | Root::OtherDrive => Ok(Reply::Return(DRIVE_NO_ROOT_DIR)),
        Root::Fixed => Ok(Reply::Return(DRIVE_FIXED)),
        Root::Unmeasured => Err(unsupported(api, Kernel32Case::DriveTypeUnmeasuredPath)),
        Root::UnderC => {
            let path = match resolve_wide(&text, &ctx.dll().current_dir) {
                Ok(path) => path,
                Err(PathError::Guest(_) | PathError::Unsupported(_)) => return Err(unsupported(api, Kernel32Case::DriveTypeUnmeasuredPath)),
            };
            match ctx.env().host.open(&path, OpenHow { read: true, write: false, create: Create::Never, truncate: false }) {
                Err(StorageError::IsDirectory) if text.units().last().copied().is_some_and(separator) => ctx.fail(WinError::NOT_A_REPARSE_POINT, DRIVE_FIXED),
                Err(StorageError::IsDirectory) => Ok(Reply::Return(DRIVE_NO_ROOT_DIR)),
                Ok(opened) => {
                    ctx.env().host.close(opened.file);
                    Err(unsupported(api, Kernel32Case::DriveTypeUnmeasuredPath))
                }
                Err(StorageError::NotFound | StorageError::PathNotFound) => Err(unsupported(api, Kernel32Case::DriveTypeUnmeasuredPath)),
                Err(error @ (StorageError::AccessDenied | StorageError::AlreadyExists | StorageError::NotEmpty | StorageError::NotDirectory | StorageError::Failed)) => Err(End::Host(error)),
            }
        }
    }
}

/// GetDriveType の名前 (`\\?\` を外したもの) の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Root {
    /// 空の名前 (DRIVE_NO_ROOT_DIR)。
    Empty,
    /// `\`・`C:`・`C:\`・`C:/` (DRIVE_FIXED)。
    Fixed,
    /// C: でないドライブの根 (DRIVE_NO_ROOT_DIR)。
    OtherDrive,
    /// C: の根の下のパス (在るディレクトリかを調べる)。
    UnderC,
    /// Windows で測っていない形。
    Unmeasured,
}

/// 名前の形を決める。
///
/// # 契約
/// - 後: 空は `Empty`、区切り一つは `Fixed`、ドライブの根は C: なら `Fixed` で他は `OtherDrive`、C: と区切りで始まる長い名前は `UnderC`、他は `Unmeasured` @test(sake::guests trialmisc::the_default_host_matches_windows) @kani(drive_root_forms)
///
/// 篩型で絞らない: 単位はゲストの値で、u16 の全ての値をとる
#[flux_rs::sig(fn(&[u16]) -> Root)]
fn drive_root(text: &[u16]) -> Root {
    let tail = text.get(2..).unwrap_or_default();
    match (text, drive_letter(text)) {
        ([], _) => Root::Empty,
        ([only], None) if separator(*only) => Root::Fixed,
        (_, Some(letter)) if tail.is_empty() || (tail.len() == 1 && tail.first().copied().is_some_and(separator)) => {
            if letter.eq_ignore_ascii_case(&b'C') { Root::Fixed } else { Root::OtherDrive }
        }
        (_, Some(letter)) if letter.eq_ignore_ascii_case(&b'C') && tail.first().copied().is_some_and(separator) => Root::UnderC,
        _ => Root::Unmeasured,
    }
}

/// # 契約
/// - 拒む: `get_drive_type` の拒むもの
/// - 後: `get_drive_type` の答え (名前は既定の ANSI コードページ) @test(sake::guests trialmisc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `get_drive_type` の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va,)) -> Result<Reply, End>)]
fn get_drive_type_a(ctx: &mut Ctx<'_, '_, Kernel32>, (root,): (Va,)) -> Result<Reply, End> {
    get_drive_type(ctx, "GetDriveTypeA", Chars::Ansi, root)
}

/// # 契約
/// - 拒む: `get_drive_type` の拒むもの
/// - 後: `get_drive_type` の答え (名前は UTF-16) @test(sake::guests volinfo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `get_drive_type` の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va,)) -> Result<Reply, End>)]
fn get_drive_type_w(ctx: &mut Ctx<'_, '_, Kernel32>, (root,): (Va,)) -> Result<Reply, End> {
    get_drive_type(ctx, "GetDriveTypeW", Chars::Wide, root)
}

#[cfg(kani)]
mod proofs;
