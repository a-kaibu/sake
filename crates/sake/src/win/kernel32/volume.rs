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
use crate::win::kernel32::folders::read_name;
use crate::win::kernel32::look::{Kind, kind_of};
use crate::win::kernel32::names::name_page;
use crate::win::kernel32::path::{PathError, resolve_ending};
use crate::win::Reply;
use crate::end::End;
use crate::guest::Va;
use crate::win::ctx::{Capacity, Ctx};
use crate::win::kernel32::Kernel32;
use crate::win::abi::{self, Guest};
use crate::win::state;

/// ディスクの空きとドライブの並びの関数。
pub static APIS: [Api; 3] = [
    api!(Kernel32, "GetDiskFreeSpaceA", get_disk_free_space_a),
    api!(Kernel32, "GetDiskFreeSpaceExA", get_disk_free_space_ex_a),
    api!(Kernel32, "GetLogicalDriveStringsA", get_logical_drive_strings_a),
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
/// - 拒む: `\\?\` に C: の根の他が続く名前、`resolve_ending` の扱わない名前は `api` の `Unsupported`。記憶域の失敗は `End`
/// - 後: NULL、C: の根 (`\`・`C:`・`C:\`・`C:/`・`\\?\C:\`)、在るディレクトリ (区切りで終わってもよい) は `Ok`。空の名前と C: でないドライブは ERROR_PATH_NOT_FOUND、ファイルは ERROR_DIRECTORY、無いディレクトリは `form` が `Clusters` なら ERROR_FILE_NOT_FOUND で `Bytes` なら ERROR_PATH_NOT_FOUND、途中が無ければ ERROR_PATH_NOT_FOUND、名前の誤りはそのエラー (disk.*)。読めなければ access violation の返事 @test(sake::guests fileattr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読む途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, Va, Form) -> Result<Result<Result<(), WinError>, Reply>, End>)]
fn drive_of(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, root: Va, form: Form) -> Result<Result<Result<(), WinError>, Reply>, End> {
    if root.get() == 0 {
        return Ok(Ok(Ok(())));
    }
    let at = ctx.at();
    let text = match read_name(ctx.process(), ctx.env(), at, api, root.get())? {
        Ok(text) => text,
        Err(reply) => return Ok(Err(reply)),
    };
    if let Some(rest) = text.strip_prefix(b"\\\\?\\") {
        return if c_root(rest) { Ok(Ok(Ok(()))) } else { Err(unsupported(api, Kernel32Case::DiskFreeUnmeasuredName)) };
    }
    if other_drive(&text) {
        return Ok(Ok(Err(WinError::PATH_NOT_FOUND)));
    }
    let (path, ending) = match resolve_ending(&text, name_page(ctx), &ctx.dll().current_dir) {
        Ok(resolved) => resolved,
        Err(PathError::Guest(error)) => return Ok(Ok(Err(error))),
        Err(PathError::Unsupported(case)) => return Err(unsupported(api, case)),
    };
    if path.parts().is_empty() {
        return Ok(Ok(Ok(())));
    }
    Ok(Ok(match kind_of(ctx, &path, ending)? {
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

/// 名前のバイト `text` が C: の根 (`C:\`・`c:\`・`C:/`) か。
///
/// # 契約
/// - 後: 3 バイトで、C か c、`:`、区切り @test(sake::guests fileattr::the_default_host_matches_windows) @kani(drive_names)
///
/// 篩型で絞らない: 名前はゲストのバイトで、u8 の全ての値をとる
#[flux_rs::spec(fn(&[u8]) -> bool)]
const fn c_root(text: &[u8]) -> bool {
    matches!(text, [b'C' | b'c', b':', b'\\' | b'/'])
}

/// 名前のバイト `text` が C: でないドライブで始まるか。
///
/// # 契約
/// - 後: 英字と `:` で始まり、英字が C か c でない @test(sake::guests fileattr::the_default_host_matches_windows) @kani(drive_names)
///
/// 篩型で絞らない: 名前はゲストのバイトで、u8 の全ての値をとる
#[flux_rs::spec(fn(&[u8]) -> bool)]
fn other_drive(text: &[u8]) -> bool {
    match (text.first(), text.get(1)) {
        (Some(letter), Some(b':')) => letter.is_ascii_alphabetic() && !letter.eq_ignore_ascii_case(&b'C'),
        _ => false,
    }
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

/// # 契約
/// - 拒む: `drive_of` の拒むもの。書けない出力先はアクセス違反の返事
/// - 後: ドライブが C: なら、NULL でない出力先へクラスタあたりのセクタ・セクタあたりのバイト・空いているクラスタ・全てのクラスタを書いて TRUE (最後のエラーは変えない)。他は `drive_of` のエラーで FALSE (disk.*) @test(sake::guests fileattr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読むか書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Va, Va, Va, Va)) -> Result<Reply, End>)]
fn get_disk_free_space_a(ctx: &mut Ctx<'_, '_, Kernel32>, (root, sectors, bytes, free, total): (Va, Va, Va, Va, Va)) -> Result<Reply, End> {
    match drive_of(ctx, "GetDiskFreeSpaceA", root, Form::Clusters)? {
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
/// - 拒む: `drive_of` の拒むもの。書けない出力先はアクセス違反の返事
/// - 後: ドライブが C: なら、NULL でない出力先へ使える空きのバイト (空きと同じ)・全体のバイト・空きのバイトを書いて TRUE (最後のエラーは変えない)。他は `drive_of` のエラーで FALSE (disk.*) @test(sake::guests fileattr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読むか書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Va, Va, Va)) -> Result<Reply, End>)]
fn get_disk_free_space_ex_a(ctx: &mut Ctx<'_, '_, Kernel32>, (root, available, total, free): (Va, Va, Va, Va)) -> Result<Reply, End> {
    match drive_of(ctx, "GetDiskFreeSpaceExA", root, Form::Bytes)? {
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

/// 機械のドライブの根 (それぞれ 0 で終わる)。ドライブは C: だけ。
const DRIVE_ROOTS: [&[u8; 4]; 1] = [b"C:\\\0"];

/// 一つのドライブの根の長さ (`C:\` と終わりの 0)。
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

/// 機械のドライブの根を並べて書く。
///
/// # 契約
/// - 拒む: なし。書く先に書けなければ access violation
/// - 後: [`drive_strings_answer`] の数だけ、それぞれ 0 で終わるドライブの根 ([`DRIVE_ROOTS`]) を並べて終わりの 0 を書き (一つも書かなければ終わりの 0 も書かない)、長さを返す。最後のエラーは変えない @test(sake::guests drivestr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
fn get_logical_drive_strings_a(ctx: &mut Ctx<'_, '_, Kernel32>, (Capacity(size), buffer): (Capacity, Va)) -> Result<Reply, End> {
    let count = u32::try_from(DRIVE_ROOTS.len()).map_err(|_| state("ドライブの数"))?;
    let (written, returned) = drive_strings_answer(count, size);
    let mut roots = Vec::new();
    for root in DRIVE_ROOTS.iter().take(crate::guest::host_len(written)) {
        roots.extend_from_slice(root.as_slice());
    }
    if !roots.is_empty() && let Err(reply) = abi::write_c_string(ctx.process(), ctx.env(), buffer, &roots).or_raise(ctx.at())? {
        return Ok(reply);
    }
    Ok(Reply::Return(returned))
}

#[cfg(kani)]
mod proofs;
