//! 一回の SHFileOperation の実行。

use sake_num::{Absent, OrAbsent as _};
use sake::end::End;
use sake::host::{Change, HostPath};
use sake::text::Wtf8;
use sake::win::api::unsupported;
use sake::win::ctx::Ctx;
use sake::win::kernel32::look::Kind;
use sake_kernel32::shellfile;
use sake_shell32_core::fileop::{self, Flags, Function, Pairing, Situation};
use crate::shell32::cases::Shell32Case;
use crate::shell32::Shell32;
use super::{DIRECTORY_ONTO_FILE, INTO_ITSELF, MANY_SOURCES, MISSING, MOVE_ONTO_FILE, NOT_A_DIRECTORY, OTHER_DIRECTORY, SAME_FILE};

/// 元の一つ。
pub(super) struct Source {
    /// 道筋。
    pub(super) path: HostPath,
    /// 種類。
    pub(super) kind: Kind,
}

/// 名前の最後の部分を除いた部分。
pub(super) fn parents(path: &HostPath) -> &[Wtf8] {
    path.parts().split_last().map(|(_, parents)| parents).absent_default(Absent::Empty)
}

/// 名前の最後の部分。
pub(super) fn leaf(path: &HostPath) -> Wtf8 {
    path.parts().last().cloned().absent_with(Absent::Empty, || Wtf8::from(""))
}

/// 一回の呼び出し。
#[derive(Clone, Copy)]
pub(super) struct Run {
    /// 呼ばれた関数の名前。
    pub(super) api: &'static str,
    /// 旗。
    pub(super) flags: Flags,
}

impl Run {
    /// 断られた操作の `End`。
    pub(super) fn check(self, done: bool) -> Result<(), End> {
        if done { Ok(()) } else { Err(unsupported(self.api, Shell32Case::FileOperationRefused)) }
    }

    /// 元の名前 `name` が指すもの (ワイルドカードは当たるもの全て、無ければ空。他は一つで、無ければ `None`)。
    pub(super) fn expand(self, ctx: &mut Ctx<'_, '_, Shell32>, name: &[u16]) -> Result<Option<Vec<Source>>, End> {
        let api = self.api;
        if fileop::wild(name) {
            let matched = shellfile::matching(&mut ctx.base(), api, name)?;
            let files_only = self.flags.files_only();
            let mut sources = Vec::new();
            for (path, kind) in matched {
                if !files_only || kind == Kind::File {
                    sources.push(Source { path, kind });
                }
            }
            return Ok(Some(sources));
        }
        let path = shellfile::resolve(&mut ctx.base(), api, name)?;
        let kind = shellfile::look(&mut ctx.base(), &path)?;
        Ok(kind.map(|kind| vec![Source { path, kind }]))
    }

    /// 元の名前の並び全てが指すもの。一つでも無いか、当たらない名前があれば `None` (何も変える前に確かめる)。
    pub(super) fn expand_all(self, ctx: &mut Ctx<'_, '_, Shell32>, from: &[Vec<u16>]) -> Result<Option<Vec<Vec<Source>>>, End> {
        let mut all = Vec::with_capacity(from.len());
        for name in from {
            let Some(sources) = self.expand(ctx, name)? else { return Ok(None) };
            all.push(sources);
        }
        Ok(Some(all))
    }

    /// 機能 `function` を元の並び `from` と行き先の並び `to` にする。戻り値の番号を返す。
    pub(super) fn run(self, ctx: &mut Ctx<'_, '_, Shell32>, function: Function, from: &[Vec<u16>], to: &[Vec<u16>]) -> Result<u32, End> {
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
    pub(super) fn rename(self, ctx: &mut Ctx<'_, '_, Shell32>, from: &[Vec<u16>], to: &[Vec<u16>]) -> Result<u32, End> {
        let ([source], [target]) = (from, to) else {
            return Ok(MANY_SOURCES);
        };
        if fileop::wild(source) || fileop::wild(target) {
            return Err(unsupported(self.api, Shell32Case::FileOperationShape));
        }
        let Some(sources) = self.expand(ctx, source)? else { return Ok(MISSING) };
        let api = self.api;
        let target = shellfile::resolve(&mut ctx.base(), api, target)?;
        for source in sources {
            if source.path.folded() == target.folded() {
                return Ok(SAME_FILE);
            }
            if parents(&source.path.folded().into_path()) != parents(&target.folded().into_path()) {
                return Ok(OTHER_DIRECTORY);
            }
            let moved = shellfile::move_entry(&mut ctx.base(), api, &source.path, &target)?;
            self.check(moved)?;
        }
        Ok(0)
    }

    /// 写すか移す。行き先がディレクトリの中になるなら、元を調べる前にディレクトリを作る (guest/shfileop.golden の
    /// copy uneven・copy one wild)。
    pub(super) fn transfer(self, ctx: &mut Ctx<'_, '_, Shell32>, function: Function, from: &[Vec<u16>], to: &[Vec<u16>]) -> Result<u32, End> {
        let shape = || unsupported(self.api, Shell32Case::FileOperationShape);
        if from.is_empty() {
            return Ok(0);
        }
        let pairing = fileop::pairing(self.flags, fileop::Counts { sources: from.len(), destinations: to.len() }).ok_or_else(shape)?;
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
            let destination = shellfile::resolve(&mut ctx.base(), api, to_name)?;
            let into = match pairing {
                Pairing::Pairs => false,
                Pairing::Single => {
                    let kind = shellfile::look(&mut ctx.base(), &destination)?;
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
    pub(super) fn place(self, ctx: &mut Ctx<'_, '_, Shell32>, function: Function, source: &Source, mut target: HostPath) -> Result<u32, End> {
        let same = source.path.folded() == target.folded();
        if same && !(self.flags.rename_on_collision() && function == Function::Copy) {
            return Ok(SAME_FILE);
        }
        if source.kind == Kind::Directory && !same {
            if target.folded().parts().starts_with(source.path.folded().parts()) {
                return Ok(INTO_ITSELF);
            }
            if shellfile::look(&mut ctx.base(), &target)? == Some(Kind::File) {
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
    pub(super) fn free_name(self, ctx: &mut Ctx<'_, '_, Shell32>, target: HostPath) -> Result<HostPath, End> {
        let api = self.api;
        let Some((name, parents)) = target.parts().split_last() else {
            return Err(unsupported(api, Shell32Case::FileOperationShape));
        };
        let directory = HostPath::new(parents.to_vec());
        let name = name.to_units();
        let mut candidate = target.clone();
        for attempt in 1u32.. {
            if shellfile::look(&mut ctx.base(), &candidate)?.is_none() {
                break;
            }
            candidate = shellfile::child(&directory, &Wtf8::from_units(&fileop::copy_name(&name, attempt)));
        }
        Ok(candidate)
    }

    /// 根からの部分 `parts` のディレクトリを、無いところから順に作る。
    pub(super) fn make(self, ctx: &mut Ctx<'_, '_, Shell32>, parts: &[Wtf8]) -> Result<(), End> {
        let api = self.api;
        for length in 1..=parts.len() {
            let path = HostPath::new(parts.get(..length).absent_default(Absent::PastEnd).to_vec());
            match shellfile::look(&mut ctx.base(), &path)? {
                Some(Kind::Directory) => {}
                Some(Kind::File) => return Err(unsupported(api, Shell32Case::FileOperationShape)),
                None => {
                    let made = shellfile::apply(&mut ctx.base(), api, &path, Change::CreateDirectory)?;
                    self.check(made)?;
                }
            }
        }
        Ok(())
    }

    /// ファイルか、ディレクトリを中身ごと写す (在るディレクトリには重ねる)。
    pub(super) fn copy(self, ctx: &mut Ctx<'_, '_, Shell32>, from: &HostPath, kind: Kind, to: &HostPath) -> Result<(), End> {
        match kind {
            Kind::File => {
                shellfile::unprotect(&mut ctx.base(), to);
                let copied = shellfile::copy_file(&mut ctx.base(), from, to)?;
                self.check(copied)
            }
            Kind::Directory => {
                self.make(ctx, to.parts())?;
                for (name, kind) in shellfile::children(&mut ctx.base(), from)? {
                    self.copy(ctx, &shellfile::child(from, &name), kind, &shellfile::child(to, &name))?;
                }
                Ok(())
            }
        }
    }

    /// ファイルかディレクトリを移す (在るディレクトリには中身を重ねる)。
    pub(super) fn shift(self, ctx: &mut Ctx<'_, '_, Shell32>, from: &HostPath, kind: Kind, to: &HostPath) -> Result<(), End> {
        let api = self.api;
        let merge = kind == Kind::Directory && shellfile::look(&mut ctx.base(), to)? == Some(Kind::Directory);
        if !merge {
            let moved = shellfile::move_entry(&mut ctx.base(), api, from, to)?;
            return self.check(moved);
        }
        for (name, kind) in shellfile::children(&mut ctx.base(), from)? {
            self.shift(ctx, &shellfile::child(from, &name), kind, &shellfile::child(to, &name))?;
        }
        let removed = shellfile::apply(&mut ctx.base(), api, from, Change::RemoveDirectory)?;
        self.check(removed)
    }

    /// ファイルか、ディレクトリを中身ごと消す。
    pub(super) fn remove(self, ctx: &mut Ctx<'_, '_, Shell32>, path: &HostPath, kind: Kind) -> Result<(), End> {
        let api = self.api;
        let change = match kind {
            Kind::File => {
                shellfile::unprotect(&mut ctx.base(), path);
                Change::RemoveFile
            }
            Kind::Directory => {
                for (name, kind) in shellfile::children(&mut ctx.base(), path)? {
                    self.remove(ctx, &shellfile::child(path, &name), kind)?;
                }
                Change::RemoveDirectory
            }
        };
        let removed = shellfile::apply(&mut ctx.base(), api, path, change)?;
        self.check(removed)
    }
}
