//! FO_COPY と FO_MOVE: 元の並びと行き先の並びを組にして、一つずつ置く。

use sake_host::HostPath;
use sake_winfiles::arranging::{Arranging, Source, find};
use sake_winfiles::relocating::Pair;
use sake_winfiles::volume::Kind;

use super::change::{Spare, free_name, remove};
use super::codes::{DIRECTORY_ONTO_FILE, INTO_ITSELF, INVALID_NAME, MISSING, MOVE_INTO_ITSELF, MOVE_ONTO_FILE, NOT_A_DIRECTORY, SAME_DIRECTORY, SAME_FILE};
use super::run::{Run, Stop, parents, resolve};
use crate::cases::Shell32Case;
use crate::fileop::pairing::{Lists, Pairing, Situation, into_directory, split_leaf};
use crate::fileop::{Question, ends_with_separator, wild};
use crate::shell::refused;

/// 置き方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Placing {
    /// 写す。
    Copy,
    /// 移す。
    Move,
}

/// 一つの元の名前の行き先。
#[derive(Clone, Debug, PartialEq, Eq)]
enum Destination {
    /// 行き先の並びが NULL: それぞれの元の場所そのもの。
    InPlace,
    /// ディレクトリの中。
    Into(HostPath),
    /// この名前そのもの。
    Exact(HostPath),
}

impl Destination {
    /// 元 `source` を置く道筋。
    fn target(&self, source: &Source) -> HostPath {
        match self {
            Destination::InPlace => source.path.clone(),
            Destination::Into(directory) => match source.path.parts().last() {
                Some(leaf) => directory.child(leaf.clone()),
                None => directory.clone(),
            },
            Destination::Exact(path) => path.clone(),
        }
    }
}

/// 行き先の名前の読み。
enum Planned {
    /// 置ける行き先。
    Set(Destination),
    /// ワイルドカードの名前。親 (今のディレクトリでなければ) を作ってから断る。
    Wild(Option<HostPath>),
}

impl Run {
    /// 写すか移す。行き先がディレクトリの中になるなら、元を調べる前にディレクトリを作る (guest/shfileop.golden の
    /// copy uneven・copy one wild)。
    pub(super) fn transfer(&mut self, files: &mut dyn Arranging, placing: Placing, from: &[Vec<u16>], to: Option<&[Vec<u16>]>) -> Result<u32, Stop> {
        if from.is_empty() {
            return Ok(0);
        }
        let planned = match self.planned(files, from, to)? {
            Ok(planned) => planned,
            Err(code) => return Ok(code),
        };
        let code = self.prepare(files, &planned)?;
        if code != 0 {
            return Ok(code);
        }
        let Some(all) = self.expand_all(files, from)? else { return Ok(MISSING) };
        // ワイルドカードの行き先が一つでもあれば、何も置かずに断る。
        let mut destinations = Vec::with_capacity(planned.len());
        for one in planned {
            match one {
                Planned::Set(destination) => destinations.push(destination),
                Planned::Wild(_) => return Ok(INVALID_NAME),
            }
        }
        for (sources, destination) in all.iter().zip(destinations) {
            for source in sources {
                let code = self.place(files, placing, source, destination.target(source))?;
                if code != 0 {
                    return Ok(code);
                }
            }
        }
        Ok(0)
    }

    /// 置く先のディレクトリを作る。ワイルドカードの行き先より後ろの行き先のディレクトリは作らない。
    fn prepare(&self, files: &mut dyn Arranging, planned: &[Planned]) -> Result<u32, Stop> {
        for one in planned {
            let (directory, last) = match one {
                Planned::Set(Destination::Into(directory)) => (Some(directory), false),
                Planned::Set(Destination::InPlace | Destination::Exact(_)) => (None, false),
                Planned::Wild(directory) => (directory.as_ref(), true),
            };
            if let Some(directory) = directory {
                let code = self.make(files, directory.parts())?;
                if code != 0 {
                    return Ok(code);
                }
            }
            if last {
                break;
            }
        }
        Ok(0)
    }

    /// 元の名前ごとの行き先。行き先を決められなければ戻り値の番号。
    fn planned(&self, files: &mut dyn Arranging, from: &[Vec<u16>], to: Option<&[Vec<u16>]>) -> Result<Result<Vec<Planned>, u32>, Stop> {
        let mut planned = Vec::with_capacity(from.len());
        for (index, name) in from.iter().enumerate() {
            let one = match to {
                None => Planned::Set(Destination::InPlace),
                // 空の並びは今のディレクトリの中。
                Some([]) => Planned::Set(Destination::Into(files.current_dir().clone())),
                Some(to) => match self.plan(files, Lists { from, to }, index, name)? {
                    Ok(one) => one,
                    Err(code) => return Ok(Err(code)),
                },
            };
            planned.push(one);
        }
        Ok(Ok(planned))
    }

    /// `index` 番目の元の名前 `name` の行き先。
    fn plan(&self, files: &mut dyn Arranging, lists: Lists<'_>, index: usize, name: &[u16]) -> Result<Result<Planned, u32>, Stop> {
        let pairing = lists.pairing(self.flags);
        let to_name = match pairing {
            Pairing::Single => lists.to.first(),
            Pairing::Pairs | Pairing::Zip => lists.to.get(index),
        };
        let Some(to_name) = to_name else {
            // 並びの終わりの空の名前は今のディレクトリ。その先は並びの後ろのメモリを読むことになる。
            if index > lists.to.len() {
                return Err(Stop::Halt(refused(Shell32Case::FileOperationShape)));
            }
            return Ok(Ok(Planned::Set(Destination::Into(files.current_dir().clone()))));
        };
        let (parent, last) = split_leaf(to_name);
        if wild(parent) {
            return Ok(Err(INVALID_NAME));
        }
        if wild(last) {
            return Ok(Ok(Planned::Wild(if parent.is_empty() { None } else { Some(resolve(files, parent)?) })));
        }
        let destination = resolve(files, to_name)?;
        if pairing == Pairing::Pairs {
            return Ok(Ok(Planned::Set(Destination::Exact(destination))));
        }
        let directory = find(files, &destination)? == Some(Kind::Directory);
        let trailing = ends_with_separator(to_name);
        if trailing && !directory {
            let made = self.make(files, parents(&destination))?;
            return Ok(Err(if made == 0 { NOT_A_DIRECTORY } else { made }));
        }
        let situation = Situation { destination_is_directory: directory, trailing_separator: trailing, several_sources: lists.from.len() > 1, wildcard: wild(name) };
        Ok(Ok(Planned::Set(if into_directory(situation) { Destination::Into(destination) } else { Destination::Exact(destination) })))
    }

    /// 置く前に、元と行き先の重なりで決まる番号。置いてよければ 0。
    fn overlap(&self, files: &mut dyn Arranging, placing: Placing, source: &Source, target: &HostPath) -> Result<u32, Stop> {
        let renaming = self.flags.rename_on_collision();
        let (from, to) = (source.path.folded(), target.folded());
        if from == to {
            return Ok(match source.kind {
                _ if renaming => 0,
                Kind::Directory => SAME_DIRECTORY,
                Kind::File => SAME_FILE,
            });
        }
        if source.kind == Kind::File {
            return Ok(0);
        }
        // 名前を避ける旗があると、中へ写すのは成功し (作る前の中身だけを写す)、移すのは 0x85。
        if to.parts().starts_with(from.parts()) {
            if !renaming {
                return Ok(INTO_ITSELF);
            }
            if placing == Placing::Move {
                return Ok(MOVE_INTO_ITSELF);
            }
        }
        if find(files, target)? != Some(Kind::File) {
            return Ok(0);
        }
        if placing == Placing::Move {
            return Ok(MOVE_ONTO_FILE);
        }
        self.ask(Question::Overwrite)?;
        remove(files, &Source { path: target.clone(), kind: Kind::File })?;
        Ok(DIRECTORY_ONTO_FILE)
    }

    /// 一つの元 `source` を `target` へ置く (途中のディレクトリは作る)。
    fn place(&mut self, files: &mut dyn Arranging, placing: Placing, source: &Source, mut target: HostPath) -> Result<u32, Stop> {
        let code = self.overlap(files, placing, source, &target)?;
        if code != 0 {
            return Ok(code);
        }
        // 名前を避ける旗があると、同じ場所へ移すのは何もせずに成功する。
        if placing == Placing::Move && source.path.folded() == target.folded() {
            return Ok(0);
        }
        if self.flags.rename_on_collision() {
            let again = self.renamed.iter().any(|avoided| avoided.from.folded() == target.folded());
            let free = free_name(files, &target, Spare::Copy { again })?;
            if free != target {
                self.renamed.push(Pair { from: target, to: free.clone() });
                target = free;
            }
        }
        let code = self.make(files, parents(&target))?;
        if code != 0 {
            return Ok(code);
        }
        match placing {
            Placing::Copy => self.copy(files, source, &target)?,
            Placing::Move => self.shift(files, source, &target)?,
        }
        Ok(0)
    }
}
