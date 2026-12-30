//! 反映の中の、定数バッファ・変数・型のオブジェクト (ID3D11ShaderReflectionConstantBuffer・Variable・Type)。
//!
//! 参照を数えず、反映と共に消える。無いものを頼まれると、プロセスに一組だけの「無い」オブジェクトを返し、その方法は E_FAIL か
//! 自分たちを返す。

use core::marker::PhantomData;

use sake_core::end::Broken;
use sake_save::Save;
use sake_shader::resources::{Buffer, Name, Resources, Type, Variable};
use sake_winapi::portable::PortableArgs;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::super::cases::D3dcompilerCase;
use super::{Held, MakeNothing, Reflections, State};

/// 反映 `owner` の中の `index` 番目のもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Part {
    /// 反映の番地。
    pub(crate) owner: u32,
    /// 番号。
    pub(crate) index: usize,
}

/// オブジェクトが指すもの。無いもののオブジェクトは `None`。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Piece {
    /// 定数バッファ。
    Buffer(Option<Part>),
    /// 変数。
    Variable(Option<Part>),
    /// 型。
    Type(Option<Part>),
}

/// 無いもののオブジェクト。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Nothing {
    /// 無い定数バッファ。
    pub buffer: u32,
    /// 無い変数。
    pub variable: u32,
    /// 無い型。
    pub kind: u32,
    /// 無い型の持つ変数の名前 `$Invalid`。
    pub label: u32,
}

/// 一つの反映の作ったオブジェクトの番地 (番号の順)。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Owned {
    /// 定数バッファ。
    pub buffers: Vec<u32>,
    /// 変数。
    pub variables: Vec<u32>,
    /// 型。
    pub types: Vec<u32>,
}

impl Owned {
    /// 全ての番地 (定数バッファ、変数、型の順)。
    #[must_use]
    pub fn all(&self) -> Vec<u32> {
        let mut all = self.buffers.clone();
        all.extend_from_slice(&self.variables);
        all.extend_from_slice(&self.types);
        all
    }
}

/// 頼まれたものが無いときに返すもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Missing {
    /// 無い定数バッファ。
    Buffer,
    /// 無い変数。
    Variable,
    /// 無い型。
    Kind,
    /// `$Invalid`。
    Label,
}

impl Missing {
    /// 組 `nothing` の中のこれ。
    ///
    /// # 契約
    /// - 後: 同じ名の欄 @test(missing_picks_its_own_field)
    #[must_use]
    pub const fn of(self, nothing: Nothing) -> u32 {
        match self {
            Self::Buffer => nothing.buffer,
            Self::Variable => nothing.variable,
            Self::Kind => nothing.kind,
            Self::Label => nothing.label,
        }
    }
}

impl Reflections {
    /// `this` の指すもの。
    ///
    /// # Errors
    /// 反映の中のオブジェクトでないポインタ。
    pub(crate) fn piece(&self, this: u32) -> Result<Piece, Halt> {
        self.pieces.get(&this).copied().ok_or(Halt::Refused(D3dcompilerCase::NotReflection.into()))
    }

    /// 反映の中の `part` を、反映と共に取る。
    pub(crate) fn part<'c, T>(&'c self, part: Part, pick: impl Fn(&'c Resources) -> &'c Vec<T>) -> Result<(&'c Held, &'c Resources, &'c T), Halt> {
        let lost = |what| Halt::Broken(Broken::State(what));
        let Some((_, held)) = self.held.get(&part.owner) else { return Err(lost("オブジェクトの元の反映")) };
        let resources = held.read.resources.as_ref().ok_or(lost("オブジェクトの元の反映の情報"))?;
        let found = pick(resources).get(part.index).ok_or(lost("オブジェクトの指すもの"))?;
        Ok((held, resources, found))
    }

    /// `this` の定数バッファ。無い定数バッファなら `None`。
    pub(crate) fn buffer(&self, this: u32) -> Result<Option<(&Held, &Resources, &Buffer)>, Halt> {
        match self.piece(this)? {
            Piece::Buffer(Some(found)) => self.part(found, |resources| &resources.buffers).map(Some),
            Piece::Buffer(None) => Ok(None),
            Piece::Variable(_) | Piece::Type(_) => Err(Halt::Refused(D3dcompilerCase::NotReflection.into())),
        }
    }

    /// `this` の変数。無い変数なら `None`。
    pub(crate) fn variable(&self, this: u32) -> Result<Option<(&Held, &Resources, &Variable)>, Halt> {
        match self.piece(this)? {
            Piece::Variable(Some(found)) => self.part(found, |resources| &resources.variables).map(Some),
            Piece::Variable(None) => Ok(None),
            Piece::Buffer(_) | Piece::Type(_) => Err(Halt::Refused(D3dcompilerCase::NotReflection.into())),
        }
    }

    /// `this` の型。無い型なら `None`。
    pub(crate) fn kind(&self, this: u32) -> Result<Option<(&Held, &Resources, &Type)>, Halt> {
        match self.piece(this)? {
            Piece::Type(Some(found)) => self.part(found, |resources| &resources.types).map(Some),
            Piece::Type(None) => Ok(None),
            Piece::Buffer(_) | Piece::Variable(_) => Err(Halt::Refused(D3dcompilerCase::NotReflection.into())),
        }
    }

    /// 組 `nothing` を作ったと覚える。
    fn adopt_nothing(&mut self, nothing: Nothing) {
        self.pieces.insert(nothing.buffer, Piece::Buffer(None));
        self.pieces.insert(nothing.variable, Piece::Variable(None));
        self.pieces.insert(nothing.kind, Piece::Type(None));
        self.nothing = Some(nothing);
    }
}

/// 並び `names` の中で名前が `label` のものの番号。
///
/// # 契約
/// - 拒む: 名前が無いか、どれとも違えば `None`
/// - 後: 大文字と小文字も同じ、最初のものの番号 @kani(d3dcompiler_reflection_names) @test(sake::guests d3dreflectkin::the_default_host_matches_windows)
pub fn named<'n>(mut names: impl Iterator<Item = &'n Name>, label: Option<&Vec<u8>>) -> Option<usize> {
    let label = label?;
    names.position(|name| name.text == *label)
}

/// オブジェクトを返す方法の引き方。
pub trait Lookup {
    /// 引数。
    type Args: PortableArgs;
    /// 無いときに返すもの。
    const MISSING: Missing;

    /// 引いた答え。無ければ `None`。
    ///
    /// # Errors
    /// オブジェクトでないポインタ。名前を読めない。
    fn find(state: &mut State<'_>, args: Self::Args) -> Result<Option<u32>, Halt>;
}

/// [`Lookup`] `L` で引き、無ければ無いもののオブジェクトを返す方法。
pub struct Get<L>(PhantomData<L>);

impl<L: Lookup> Operation for Get<L> {
    type Args = L::Args;
    type State<'a> = State<'a>;
    type Ask = MakeNothing;
    type Next = u32;

    /// # 契約
    /// - 後: 引いた番地。無ければ無いもののオブジェクトで、組がまだ無ければ作る @test(sake::guests d3dreflect::the_default_host_matches_windows) @test(sake::guests d3dreflectkin::the_default_host_matches_windows)
    fn start(mut state: State<'_>, args: L::Args) -> Result<Step<MakeNothing, u32>, Halt> {
        let found = L::find(&mut state, args)?;
        Ok(match (found, state.reflections.nothing) {
            (Some(address), _) => Step::Done(Answer::new(address)),
            (None, Some(nothing)) => Step::Done(Answer::new(L::MISSING.of(nothing))),
            (None, None) => Step::Ask(MakeNothing, 0),
        })
    }

    fn resume(state: State<'_>, _: u32, nothing: Nothing) -> Result<Step<MakeNothing, u32>, Halt> {
        state.reflections.adopt_nothing(nothing);
        Ok(Step::Done(Answer::new(L::MISSING.of(nothing))))
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::{any, prop_assert_eq, proptest};

    use super::{Missing, Nothing};

    proptest! {
        #[test]
        fn missing_picks_its_own_field(words in any::<[u32; 4]>()) {
            let [buffer, variable, kind, label] = words;
            let nothing = Nothing { buffer, variable, kind, label };
            let picked = [Missing::Buffer, Missing::Variable, Missing::Kind, Missing::Label].map(|missing| missing.of(nothing));
            prop_assert_eq!(picked, words);
        }
    }
}
