//! ファイルとディレクトリの操作 (shell32 の `SHFileOperationA`・`SHFileOperationW`)。旗の読み取り、元と行き先の
//! 組み合わせ、新しい名前は `sake-shell32-core` の `fileop`、ファイルを変えるのは kernel32 の `shellfile`。
//! 規則は guest/shfileop.golden。

use sake::end::End;
use sake::guest::Va;
use sake::host::{Change, HostPath};
use sake::text::Wtf8;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, api, unsupported};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::kernel32::folders::Chars;
use sake::win::kernel32::look::Kind;
use sake::win::kernel32::shellfile;
use sake_shell32_core::fileop::{self, Flags, Function, Pairing, Situation};

use crate::shell32::cases::Shell32Case;
use crate::shell32::{Shell32, needs};

/// ファイルの操作の関数。
pub static APIS: [Api; 2] = [
    api!(Shell32, "SHFileOperationA", sh_file_operation_a),
    api!(Shell32, "SHFileOperationW", sh_file_operation_w),
];

/// 32 ビットの SHFILEOPSTRUCT の大きさ (詰めて並ぶ)。
const STRUCTURE: usize = 30;
/// fAnyOperationsAborted の位置 (続く 4 バイトが hNameMappings)。
const ABORTED_AT: u32 = 18;

/// 無いファイル (ERROR_FILE_NOT_FOUND)。
const MISSING: u32 = 0x02;
/// DE_SAMEFILE。
const SAME_FILE: u32 = 0x71;
/// DE_MANYSRC1DEST。
const MANY_SOURCES: u32 = 0x72;
/// ERROR_INVALID_PARAMETER。
const INVALID: u32 = 0x57;
/// ディレクトリでない名前を区切りで終えた行き先 (ERROR_DIRECTORY)。
const NOT_A_DIRECTORY: u32 = 0x10B;
/// ディレクトリを在るファイルへ写したとき (ERROR_INVALID_HANDLE)。
const DIRECTORY_ONTO_FILE: u32 = 0x06;
/// 別のディレクトリへ名前を変えるとき (DE_DIFFDIR)。
const OTHER_DIRECTORY: u32 = 0x73;
/// ディレクトリを在るファイルへ移すとき。
const MOVE_ONTO_FILE: u32 = 0x7E;
/// ディレクトリを自分の中へ写すか移すとき。
const INTO_ITSELF: u32 = 0x76;

/// `SHFileOperationA(操作)` (名前は既定の ANSI コードページ)。
///
/// # 契約
/// - 拒む: [`operate`] の拒むもの
/// - 後: [`operate`] の答え @test(sake::guests shfileop::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中まで操作して止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shell32>, (Va,)) -> Result<Reply, End>)]
fn sh_file_operation_a(ctx: &mut Ctx<'_, '_, Shell32>, (operation,): (Va,)) -> Result<Reply, End> {
    operate(ctx, "SHFileOperationA", operation, Chars::Ansi)
}

/// `SHFileOperationW(操作)` (名前は UTF-16)。
///
/// # 契約
/// - 拒む: [`operate`] の拒むもの
/// - 後: [`operate`] の答え @test(sake::guests shfileop::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中まで操作して止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shell32>, (Va,)) -> Result<Reply, End>)]
fn sh_file_operation_w(ctx: &mut Ctx<'_, '_, Shell32>, (operation,): (Va,)) -> Result<Reply, End> {
    operate(ctx, "SHFileOperationW", operation, Chars::Wide)
}

/// 構造体の番地 `at` の欄を読む。
fn field(bytes: &[u8; STRUCTURE], at: usize) -> u32 {
    bytes.get(at..).and_then(<[u8]>::first_chunk).copied().map_or(0, u32::from_le_bytes)
}

/// 読んだ操作を行い、戻り値を返す。
///
/// # 契約
/// - 拒む: 読めないか書けない構造体、窓を出すか測っていない旗、測っていない形の元と行き先、断られた操作は `Unsupported`
/// - 後: 元の無い (NULL) 呼び出しと知らない機能は 0x57 で最後のエラーを変えない。他は aborted と mappings を 0 にし、
///   最後のエラーを 0 にして操作の番号を返す @test(sake::guests shfileop::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中まで操作して止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shell32>, &str, Va, Chars) -> Result<Reply, End>)]
fn operate(ctx: &mut Ctx<'_, '_, Shell32>, api: &'static str, operation: Va, chars: Chars) -> Result<Reply, End> {
    let mut bytes = [0u8; STRUCTURE];
    abi::read_into(ctx.process(), ctx.env(), operation, &mut bytes).or_unsupported(api, Shell32Case::UnreadableFileOperation)?;
    let [function, from, to] = [4, 8, 12].map(|at| field(&bytes, at));
    let flags = u16::from_le_bytes([bytes.get(16).copied().unwrap_or(0), bytes.get(17).copied().unwrap_or(0)]);
    if from == 0 {
        return Ok(Reply::Return(INVALID));
    }
    let written = Va::new(operation.get().wrapping_add(ABORTED_AT));
    let Some(function) = Function::of(function) else {
        answer(ctx, api, written)?;
        return Ok(Reply::Return(INVALID));
    };
    let flags = Flags::of(flags).ok_or(unsupported(api, Shell32Case::FileOperationFlags))?;
    let from = match needs::on_kernel32(ctx, |kernel| shellfile::read_list(kernel, api, from, chars))? {
        Ok(names) => names,
        Err(reply) => return Ok(reply),
    };
    let to = if function == Function::Delete {
        Vec::new()
    } else if to == 0 {
        return Err(unsupported(api, Shell32Case::FileOperationShape));
    } else {
        match needs::on_kernel32(ctx, |kernel| shellfile::read_list(kernel, api, to, chars))? {
            Ok(names) => names,
            Err(reply) => return Ok(reply),
        }
    };
    let code = Run { api, flags }.run(ctx, function, &from, &to)?;
    answer(ctx, api, written)?;
    ctx.set_last_error(WinError::SUCCESS)?;
    Ok(Reply::Return(code))
}

/// fAnyOperationsAborted と hNameMappings に 0 を書く。
fn answer(ctx: &mut Ctx<'_, '_, Shell32>, api: &'static str, at: Va) -> Result<(), End> {
    if abi::write_bytes(ctx.process(), ctx.env(), at, &[0; 8]).or_fault()?.is_err() {
        return Err(unsupported(api, Shell32Case::UnwritableFileOperation));
    }
    Ok(())
}

/// 元の一つ。
struct Source {
    /// 道筋。
    path: HostPath,
    /// 種類。
    kind: Kind,
}

/// 名前の最後の部分を除いた部分。
fn parents(path: &HostPath) -> &[Wtf8] {
    path.parts().split_last().map_or(&[], |(_, parents)| parents)
}

/// 名前の最後の部分。
fn leaf(path: &HostPath) -> Wtf8 {
    path.parts().last().cloned().unwrap_or_else(|| Wtf8::from(""))
}

/// 一回の呼び出し。
#[derive(Clone, Copy)]
struct Run {
    /// 呼ばれた関数の名前。
    api: &'static str,
    /// 旗。
    flags: Flags,
}

impl Run {
    /// 断られた操作の `End`。
    fn check(self, done: bool) -> Result<(), End> {
        if done { Ok(()) } else { Err(unsupported(self.api, Shell32Case::FileOperationRefused)) }
    }

    /// 元の名前 `name` が指すもの (ワイルドカードは当たるもの全て、無ければ空。他は一つで、無ければ `None`)。
    fn expand(self, ctx: &mut Ctx<'_, '_, Shell32>, name: &[u16]) -> Result<Option<Vec<Source>>, End> {
        let api = self.api;
        if fileop::wild(name) {
            let matched = needs::on_kernel32(ctx, |kernel| shellfile::matching(kernel, api, name))?;
            let files_only = self.flags.files_only();
            let mut sources = Vec::new();
            for (path, kind) in matched {
                if !files_only || kind == Kind::File {
                    sources.push(Source { path, kind });
                }
            }
            return Ok(Some(sources));
        }
        let path = needs::on_kernel32(ctx, |kernel| shellfile::resolve(kernel, api, name))?;
        let kind = needs::on_kernel32(ctx, |kernel| shellfile::look(kernel, &path))?;
        Ok(kind.map(|kind| vec![Source { path, kind }]))
    }

    /// 元の名前の並び全てが指すもの。一つでも無いか、当たらない名前があれば `None` (何も変える前に確かめる)。
    fn expand_all(self, ctx: &mut Ctx<'_, '_, Shell32>, from: &[Vec<u16>]) -> Result<Option<Vec<Vec<Source>>>, End> {
        let mut all = Vec::with_capacity(from.len());
        for name in from {
            let Some(sources) = self.expand(ctx, name)? else { return Ok(None) };
            all.push(sources);
        }
        Ok(Some(all))
    }

    /// 機能 `function` を元の並び `from` と行き先の並び `to` にする。戻り値の番号を返す。
    fn run(self, ctx: &mut Ctx<'_, '_, Shell32>, function: Function, from: &[Vec<u16>], to: &[Vec<u16>]) -> Result<u32, End> {
        match function {
            Function::Delete => {
                let Some(all) = self.expand_all(ctx, from)? else { return Ok(MISSING) };
                for source in all.iter().flatten() {
                    self.remove(ctx, &source.path, source.kind)?;
                }
                Ok(0)
            }
            Function::Rename => self.rename(ctx, from, to),
            Function::Copy | Function::Move => self.transfer(ctx, function, from, to),
        }
    }

    /// 名前を一つ変える。
    fn rename(self, ctx: &mut Ctx<'_, '_, Shell32>, from: &[Vec<u16>], to: &[Vec<u16>]) -> Result<u32, End> {
        let ([source], [target]) = (from, to) else {
            return Ok(MANY_SOURCES);
        };
        if fileop::wild(source) || fileop::wild(target) {
            return Err(unsupported(self.api, Shell32Case::FileOperationShape));
        }
        let Some(sources) = self.expand(ctx, source)? else { return Ok(MISSING) };
        let api = self.api;
        let target = needs::on_kernel32(ctx, |kernel| shellfile::resolve(kernel, api, target))?;
        for source in sources {
            if source.path.folded() == target.folded() {
                return Ok(SAME_FILE);
            }
            if parents(&source.path.folded().into_path()) != parents(&target.folded().into_path()) {
                return Ok(OTHER_DIRECTORY);
            }
            let moved = needs::on_kernel32(ctx, |kernel| shellfile::move_entry(kernel, api, &source.path, &target))?;
            self.check(moved)?;
        }
        Ok(0)
    }

    /// 写すか移す。行き先がディレクトリの中になるなら、元を調べる前にディレクトリを作る (guest/shfileop.golden の
    /// copy uneven・copy one wild)。
    fn transfer(self, ctx: &mut Ctx<'_, '_, Shell32>, function: Function, from: &[Vec<u16>], to: &[Vec<u16>]) -> Result<u32, End> {
        let shape = || unsupported(self.api, Shell32Case::FileOperationShape);
        if from.is_empty() {
            return Ok(0);
        }
        let pairing = fileop::pairing(self.flags, from.len(), to.len()).ok_or_else(shape)?;
        let api = self.api;
        let mut destinations = Vec::with_capacity(from.len());
        for (index, name) in from.iter().enumerate() {
            let to_name = match pairing {
                Pairing::Single => to.first(),
                Pairing::Pairs => to.get(index),
            }
            .ok_or_else(shape)?;
            if fileop::wild(to_name) {
                return Err(shape());
            }
            let destination = needs::on_kernel32(ctx, |kernel| shellfile::resolve(kernel, api, to_name))?;
            let into = match pairing {
                Pairing::Pairs => false,
                Pairing::Single => {
                    let kind = needs::on_kernel32(ctx, |kernel| shellfile::look(kernel, &destination))?;
                    let trailing = fileop::ends_with_separator(to_name);
                    if trailing && kind != Some(Kind::Directory) {
                        return Ok(NOT_A_DIRECTORY);
                    }
                    fileop::into_directory(Situation {
                        destination_is_directory: kind == Some(Kind::Directory),
                        trailing_separator: trailing,
                        several_sources: from.len() > 1,
                        wildcard: fileop::wild(name),
                    })
                }
            };
            destinations.push((destination, into));
        }
        for (destination, into) in &destinations {
            if *into {
                self.make(ctx, destination.parts())?;
            }
        }
        let Some(all) = self.expand_all(ctx, from)? else { return Ok(MISSING) };
        for (sources, (destination, into)) in all.iter().zip(destinations) {
            for source in sources {
                let target = if into { shellfile::child(&destination, &leaf(&source.path)) } else { destination.clone() };
                let code = self.place(ctx, function, source, target)?;
                if code != 0 {
                    return Ok(code);
                }
            }
        }
        Ok(0)
    }

    /// 一つの元 `source` を `target` へ置く (途中のディレクトリは作る)。
    fn place(self, ctx: &mut Ctx<'_, '_, Shell32>, function: Function, source: &Source, mut target: HostPath) -> Result<u32, End> {
        let same = source.path.folded() == target.folded();
        if same && !(self.flags.rename_on_collision() && function == Function::Copy) {
            return Ok(SAME_FILE);
        }
        if source.kind == Kind::Directory && !same {
            if target.folded().parts().starts_with(source.path.folded().parts()) {
                return Ok(INTO_ITSELF);
            }
            if needs::on_kernel32(ctx, |kernel| shellfile::look(kernel, &target))? == Some(Kind::File) {
                if function == Function::Move {
                    return Ok(MOVE_ONTO_FILE);
                }
                self.remove(ctx, &target, Kind::File)?;
                return Ok(DIRECTORY_ONTO_FILE);
            }
        }
        if self.flags.rename_on_collision() {
            target = self.free_name(ctx, target)?;
        }
        if let Some((_, parents)) = target.parts().split_last() {
            self.make(ctx, parents)?;
        }
        match function {
            Function::Copy => self.copy(ctx, &source.path, source.kind, &target)?,
            Function::Move => self.shift(ctx, &source.path, source.kind, &target)?,
            Function::Delete | Function::Rename => return Err(sake::win::state("写しと移しでない操作")),
        }
        Ok(0)
    }

    /// `target` が在れば、在らなくなるまで新しい名前を作る。
    fn free_name(self, ctx: &mut Ctx<'_, '_, Shell32>, target: HostPath) -> Result<HostPath, End> {
        let api = self.api;
        let Some((name, parents)) = target.parts().split_last() else {
            return Err(unsupported(api, Shell32Case::FileOperationShape));
        };
        let directory = HostPath::new(parents.to_vec());
        let name = name.to_units();
        let mut candidate = target.clone();
        for attempt in 1u32.. {
            if needs::on_kernel32(ctx, |kernel| shellfile::look(kernel, &candidate))?.is_none() {
                break;
            }
            candidate = shellfile::child(&directory, &Wtf8::from_units(&fileop::copy_name(&name, attempt)));
        }
        Ok(candidate)
    }

    /// 根からの部分 `parts` のディレクトリを、無いところから順に作る。
    fn make(self, ctx: &mut Ctx<'_, '_, Shell32>, parts: &[Wtf8]) -> Result<(), End> {
        let api = self.api;
        for length in 1..=parts.len() {
            let path = HostPath::new(parts.get(..length).unwrap_or_default().to_vec());
            match needs::on_kernel32(ctx, |kernel| shellfile::look(kernel, &path))? {
                Some(Kind::Directory) => {}
                Some(Kind::File) => return Err(unsupported(api, Shell32Case::FileOperationShape)),
                None => {
                    let made = needs::on_kernel32(ctx, |kernel| shellfile::apply(kernel, api, &path, Change::CreateDirectory))?;
                    self.check(made)?;
                }
            }
        }
        Ok(())
    }

    /// ファイルか、ディレクトリを中身ごと写す (在るディレクトリには重ねる)。
    fn copy(self, ctx: &mut Ctx<'_, '_, Shell32>, from: &HostPath, kind: Kind, to: &HostPath) -> Result<(), End> {
        match kind {
            Kind::File => {
                needs::on_kernel32(ctx, |kernel| shellfile::unprotect(kernel, to));
                let copied = needs::on_kernel32(ctx, |kernel| shellfile::copy_file(kernel, from, to))?;
                self.check(copied)
            }
            Kind::Directory => {
                self.make(ctx, to.parts())?;
                for (name, kind) in needs::on_kernel32(ctx, |kernel| shellfile::children(kernel, from))? {
                    self.copy(ctx, &shellfile::child(from, &name), kind, &shellfile::child(to, &name))?;
                }
                Ok(())
            }
        }
    }

    /// ファイルかディレクトリを移す (在るディレクトリには中身を重ねる)。
    fn shift(self, ctx: &mut Ctx<'_, '_, Shell32>, from: &HostPath, kind: Kind, to: &HostPath) -> Result<(), End> {
        let api = self.api;
        let merge = kind == Kind::Directory && needs::on_kernel32(ctx, |kernel| shellfile::look(kernel, to))? == Some(Kind::Directory);
        if !merge {
            let moved = needs::on_kernel32(ctx, |kernel| shellfile::move_entry(kernel, api, from, to))?;
            return self.check(moved);
        }
        for (name, kind) in needs::on_kernel32(ctx, |kernel| shellfile::children(kernel, from))? {
            self.shift(ctx, &shellfile::child(from, &name), kind, &shellfile::child(to, &name))?;
        }
        let removed = needs::on_kernel32(ctx, |kernel| shellfile::apply(kernel, api, from, Change::RemoveDirectory))?;
        self.check(removed)
    }

    /// ファイルか、ディレクトリを中身ごと消す。
    fn remove(self, ctx: &mut Ctx<'_, '_, Shell32>, path: &HostPath, kind: Kind) -> Result<(), End> {
        let api = self.api;
        let change = match kind {
            Kind::File => {
                needs::on_kernel32(ctx, |kernel| shellfile::unprotect(kernel, path));
                Change::RemoveFile
            }
            Kind::Directory => {
                for (name, kind) in needs::on_kernel32(ctx, |kernel| shellfile::children(kernel, path))? {
                    self.remove(ctx, &shellfile::child(path, &name), kind)?;
                }
                Change::RemoveDirectory
            }
        };
        let removed = needs::on_kernel32(ctx, |kernel| shellfile::apply(kernel, api, path, change))?;
        self.check(removed)
    }
}
