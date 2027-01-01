//! FO_COPY と FO_MOVE: 元の並びと行き先の並びを組にして、一つずつ置く。

use sake::end::End;
use sake::host::HostPath;
use sake::win::api::unsupported;
use sake::win::ctx::Ctx;
use sake::win::kernel32::look::Kind;
use sake_kernel32::shellfile;
use sake_shell32_core::fileop::pairing::{Lists, Pairing, Situation, into_directory, split_leaf};
use sake_shell32_core::fileop::{self, Function, Question};

use super::run::{Run, Source, Stop, leaf, parents};
use super::{DIRECTORY_ONTO_FILE, INTO_ITSELF, MOVE_INTO_ITSELF, INVALID_NAME, MISSING, MOVE_ONTO_FILE, NOT_A_DIRECTORY, SAME_DIRECTORY, SAME_FILE};
use crate::shell32::cases::Shell32Case;
use crate::shell32::Shell32;

/// 一つの元の名前の行き先。
enum Destination {
    /// 行き先の並びが NULL: それぞれの元の場所そのもの。
    InPlace,
    /// ディレクトリの中。
    Into(HostPath),
    /// この名前そのもの。
    Exact(HostPath),
    /// ワイルドカードの名前。親 (今のディレクトリでなければ) を作ってから断る。
    Wild(Option<HostPath>),
}

impl Destination {
    /// 元 `source` を置く道筋。ワイルドカードの行き先には置かない。
    fn target(&self, source: &Source) -> Result<HostPath, End> {
        match self {
            Destination::InPlace => Ok(source.path.clone()),
            Destination::Into(directory) => Ok(directory.child(leaf(&source.path))),
            Destination::Exact(path) => Ok(path.clone()),
            Destination::Wild(_) => Err(sake::win::state("ワイルドカードの行き先へ置く操作")),
        }
    }
}

impl Run {
    /// 写すか移す。行き先がディレクトリの中になるなら、元を調べる前にディレクトリを作る (guest/shfileop.golden の
    /// copy uneven・copy one wild)。
    pub(super) fn transfer(&mut self, ctx: &mut Ctx<'_, '_, Shell32>, function: Function, from: &[Vec<u16>], to: Option<Vec<Vec<u16>>>) -> Result<u32, Stop> {
        if from.is_empty() {
            return Ok(0);
        }
        let destinations = match to {
            None => from.iter().map(|_| Destination::InPlace).collect(),
            // 空の並びは今のディレクトリの中。
            Some(names) if names.is_empty() => {
                let current = shellfile::current(&ctx.base());
                from.iter().map(|_| Destination::Into(current.clone())).collect()
            }
            Some(names) => match self.destinations(ctx, from, &names)? {
                Ok(destinations) => destinations,
                Err(code) => return Ok(code),
            },
        };
        // ワイルドカードの行き先より後ろの行き先のディレクトリは作らない。
        for destination in &destinations {
            let code = match destination {
                Destination::Into(directory) | Destination::Wild(Some(directory)) => self.make(ctx, directory.parts())?,
                Destination::InPlace | Destination::Exact(_) | Destination::Wild(None) => 0,
            };
            if code != 0 {
                return Ok(code);
            }
            if matches!(destination, Destination::Wild(_)) {
                break;
            }
        }
        let Some(all) = self.expand_all(ctx, from)? else { return Ok(MISSING) };
        // ワイルドカードの行き先が一つでもあれば、何も置かずに断る。
        if destinations.iter().any(|destination| matches!(destination, Destination::Wild(_))) {
            return Ok(INVALID_NAME);
        }
        for (sources, destination) in all.iter().zip(destinations) {
            for source in sources {
                let target = destination.target(source)?;
                let code = self.place(ctx, function, source, target)?;
                if code != 0 {
                    return Ok(code);
                }
            }
        }
        Ok(0)
    }

    /// 元の名前ごとの行き先。`to` は一つ以上ある。行き先を決められなければ戻り値の番号。
    fn destinations(&self, ctx: &mut Ctx<'_, '_, Shell32>, from: &[Vec<u16>], to: &[Vec<u16>]) -> Result<Result<Vec<Destination>, u32>, Stop> {
        let pairing = Lists { from, to }.pairing(self.flags);
        let api = self.api;
        let mut destinations = Vec::with_capacity(from.len());
        for (index, name) in from.iter().enumerate() {
            let to_name = match pairing {
                Pairing::Single => to.first(),
                Pairing::Pairs | Pairing::Zip => to.get(index),
            };
            let Some(to_name) = to_name else {
                // 並びの終わりの空の名前は今のディレクトリ。その先は並びの後ろのメモリを読むことになる。
                if index > to.len() {
                    return Err(Stop::End(unsupported(api, Shell32Case::FileOperationShape)));
                }
                destinations.push(Destination::Into(shellfile::current(&ctx.base())));
                continue;
            };
            let (parent, last) = split_leaf(to_name);
            if fileop::wild(parent) {
                return Ok(Err(INVALID_NAME));
            }
            if fileop::wild(last) {
                let parent = if parent.is_empty() { None } else { Some(shellfile::resolve(&mut ctx.base(), api, parent)?) };
                destinations.push(Destination::Wild(parent));
                continue;
            }
            let destination = shellfile::resolve(&mut ctx.base(), api, to_name)?;
            if pairing == Pairing::Pairs {
                destinations.push(Destination::Exact(destination));
                continue;
            }
            let kind = shellfile::look(&mut ctx.base(), &destination)?;
            let trailing = fileop::ends_with_separator(to_name);
            if trailing && kind != Some(Kind::Directory) {
                let made = self.make(ctx, parents(&destination))?;
                return Ok(Err(if made == 0 { NOT_A_DIRECTORY } else { made }));
            }
            let into = into_directory(Situation {
                destination_is_directory: kind == Some(Kind::Directory),
                trailing_separator: trailing,
                several_sources: from.len() > 1,
                wildcard: fileop::wild(name),
            });
            destinations.push(if into { Destination::Into(destination) } else { Destination::Exact(destination) });
        }
        Ok(Ok(destinations))
    }

    /// 一つの元 `source` を `target` へ置く (途中のディレクトリは作る)。
    fn place(&mut self, ctx: &mut Ctx<'_, '_, Shell32>, function: Function, source: &Source, mut target: HostPath) -> Result<u32, Stop> {
        let same = source.path.folded() == target.folded();
        let renaming = self.flags.rename_on_collision();
        if same {
            if !renaming {
                return Ok(if source.kind == Kind::Directory { SAME_DIRECTORY } else { SAME_FILE });
            }
            // 名前を避ける旗があると、同じ場所へ移すのは何もせずに成功する。
            if function == Function::Move {
                return Ok(0);
            }
        }
        if source.kind == Kind::Directory && !same {
            // 名前を避ける旗があると、中へ写すのは成功し (作る前の中身だけを写す)、移すのは 0x85。
            if target.folded().parts().starts_with(source.path.folded().parts()) {
                if !renaming {
                    return Ok(INTO_ITSELF);
                }
                if function == Function::Move {
                    return Ok(MOVE_INTO_ITSELF);
                }
            }
            if shellfile::look(&mut ctx.base(), &target)? == Some(Kind::File) {
                if function == Function::Move {
                    return Ok(MOVE_ONTO_FILE);
                }
                self.ask(Question::Overwrite)?;
                self.remove(ctx, &target, Kind::File)?;
                return Ok(DIRECTORY_ONTO_FILE);
            }
        }
        if renaming {
            let again = self.renamed.iter().any(|(old, _)| old.folded() == target.folded());
            let free = self.free_name(ctx, target.clone(), |name, attempt| fileop::copy_name(name, fileop::collision_attempt(attempt, again)))?;
            if free != target {
                self.renamed.push((target, free.clone()));
                target = free;
            }
        }
        let code = self.make(ctx, parents(&target))?;
        if code != 0 {
            return Ok(code);
        }
        match function {
            Function::Copy => self.copy(ctx, &source.path, source.kind, &target)?,
            Function::Move => self.shift(ctx, &source.path, source.kind, &target)?,
            Function::Delete | Function::Rename => return Err(Stop::End(sake::win::state("写しと移しでない操作"))),
        }
        Ok(0)
    }
}
