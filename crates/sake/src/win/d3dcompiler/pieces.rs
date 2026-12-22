//! 反映の中の、定数バッファ・変数・型のオブジェクト (ID3D11ShaderReflectionConstantBuffer・Variable・Type)。
//!
//! 参照を数えず、反映と共に消える。無いものを頼まれると、プロセスに一組だけの「無い」オブジェクトを返し、その方法は E_FAIL か
//! 自分たちを返す。

use crate::end::End;
use crate::guest::{Va, host_len};
use crate::win::Reply;
use crate::win::api::unsupported;
use crate::win::cases::D3dcompilerCase;
use crate::win::ctx::Ctx;
use crate::win::ole32::com::S_OK;
use crate::win::state;

use super::api::E_FAIL;
use super::reflect::{Held, S_FALSE, describe, named, read_label};
use super::reflection::address;
use super::resources::{Buffer, Resources, Type, Variable, interface_slot};
use super::{D3dcompiler, needs, vtables};

/// 反映 `owner` の中の `index` 番目のもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Part {
    /// 反映の番地。
    owner: u32,
    /// 番号。
    index: usize,
}

/// オブジェクトが指すもの。無いもののオブジェクトは `None`。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Piece {
    /// 定数バッファ。
    Buffer(Option<Part>),
    /// 変数。
    Variable(Option<Part>),
    /// 型。
    Type(Option<Part>),
}

/// 無いもののオブジェクト。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Nothing {
    /// 無い定数バッファ。
    pub(super) buffer: u32,
    /// 無い変数。
    pub(super) variable: u32,
    /// 無い型。
    pub(super) kind: u32,
    /// 無い型の持つ変数の名前。
    label: u32,
}

/// 一つの反映の作ったオブジェクトの番地 (番号の順)。
#[derive(Debug, Default)]
pub(super) struct Owned {
    /// 定数バッファ。
    buffers: Vec<u32>,
    /// 変数。
    variables: Vec<u32>,
    /// 型。
    types: Vec<u32>,
}

/// 指すものが `piece` のオブジェクトを作る。
///
/// # 契約
/// - 拒む: 区画を作れなければ `End`
/// - 後: 新しい区画の番地で、`piece` を指すと覚えた @test(sake::guests d3dreflect::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 区画を作る途中で止まる
///
/// 篩型で絞らない: 番号はどの値でも (覚えるだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, Piece) -> Result<u32, End>)]
fn create(ctx: &mut Ctx<'_, '_, D3dcompiler>, piece: Piece) -> Result<u32, End> {
    let addr = ctx.com_object(match piece {
        Piece::Buffer(_) => &vtables::ID3D11SHADERREFLECTIONCONSTANTBUFFER,
        Piece::Variable(_) => &vtables::ID3D11SHADERREFLECTIONVARIABLE,
        Piece::Type(_) => &vtables::ID3D11SHADERREFLECTIONTYPE,
    })?;
    ctx.dll_mut().reflections.pieces.insert(addr, piece);
    Ok(addr)
}

impl Nothing {
    /// 無いもののオブジェクトの組。初めてなら作る。
    ///
    /// # 契約
    /// - 拒む: 区画かヒープのブロックを取れなければ `End`
    /// - 後: プロセスに一組だけのオブジェクト @test(sake::guests d3dreflectkin::the_default_host_matches_windows)
    /// - 変える: ctx
    /// - 失敗: 変えうる ctx — 作る途中で止まる
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[flux_rs::spec(fn(&mut Ctx<D3dcompiler>) -> Result<Self, End>)]
    fn get(ctx: &mut Ctx<'_, '_, D3dcompiler>) -> Result<Self, End> {
        const LABEL: &[u8; 9] = b"$Invalid\0";
        if let Some(nothing) = ctx.dll().reflections.nothing {
            return Ok(nothing);
        }
        let label = needs::heap_alloc(ctx, 9)?.ok_or(End::Limit(kome::Resource::BackingBytes))?;
        if ctx.write_or_raise(Va::new(label), LABEL)?.is_err() {
            return Err(state("取ったばかりのブロックに書けない"));
        }
        let nothing = Self { buffer: create(ctx, Piece::Buffer(None))?, variable: create(ctx, Piece::Variable(None))?, kind: create(ctx, Piece::Type(None))?, label };
        ctx.dll_mut().reflections.nothing = Some(nothing);
        Ok(nothing)
    }

    /// 見つけたオブジェクト `found` か、無ければ無いもののオブジェクトのうち `pick` の選ぶものを返す。
    ///
    /// # 契約
    /// - 拒む: 無いもののオブジェクトを作れなければ `End`
    /// - 後: オブジェクトの番地の答え @test(sake::guests d3dreflectkin::the_default_host_matches_windows)
    /// - 変える: ctx
    /// - 失敗: 変えうる ctx — 作る途中で止まる
    ///
    /// 篩型で絞らない: 番地はどの値でも (返すだけ)
    #[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, Option<u32>, _) -> Result<Reply, End>)]
    pub(super) fn or(ctx: &mut Ctx<'_, '_, D3dcompiler>, found: Option<u32>, pick: impl Fn(Self) -> u32) -> Result<Reply, End> {
        Ok(Reply::Return(match found {
            Some(addr) => addr,
            None => pick(Self::get(ctx)?),
        }))
    }
}

impl Owned {
    /// 反映 `owner` の `resources` の全てのオブジェクトを作る。
    ///
    /// # 契約
    /// - 拒む: 区画を作れなければ `End`
    /// - 後: 定数バッファ・変数・型ごとに一つのオブジェクト @test(sake::guests d3dreflect::the_default_host_matches_windows)
    /// - 変える: ctx
    /// - 失敗: 変えうる ctx — 作る途中で止まる
    ///
    /// 篩型で絞らない: 番地はどの値でも (覚えるだけ)
    #[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, u32, Option<&Resources>) -> Result<Self, End>)]
    pub(super) fn create(ctx: &mut Ctx<'_, '_, D3dcompiler>, owner: u32, resources: Option<&Resources>) -> Result<Self, End> {
        let mut owned = Self::default();
        let Some(resources) = resources else { return Ok(owned) };
        for index in 0..resources.buffers.len() {
            owned.buffers.push(create(ctx, Piece::Buffer(Some(Part { owner, index })))?);
        }
        for index in 0..resources.variables.len() {
            owned.variables.push(create(ctx, Piece::Variable(Some(Part { owner, index })))?);
        }
        for index in 0..resources.types.len() {
            owned.types.push(create(ctx, Piece::Type(Some(Part { owner, index })))?);
        }
        Ok(owned)
    }

    /// 全てのオブジェクトを消す。
    ///
    /// # 契約
    /// - 拒む: 区画を空けられなければ `End`
    /// - 後: 番地はどれもオブジェクトでなくなる @test(sake::guests d3dreflect::the_default_host_matches_windows)
    /// - 変える: ctx
    /// - 失敗: 変えうる ctx — 消す途中で止まる
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[flux_rs::spec(fn(Self, &mut Ctx<D3dcompiler>) -> Result<(), End>)]
    pub(super) fn destroy(self, ctx: &mut Ctx<'_, '_, D3dcompiler>) -> Result<(), End> {
        for list in [self.buffers, self.variables, self.types] {
            for addr in list {
                ctx.dll_mut().reflections.pieces.remove(&addr);
                ctx.free_com_object(addr)?;
            }
        }
        Ok(())
    }

    /// `index` 番目の定数バッファの番地。
    ///
    /// # 契約
    /// - 拒む: 無い番号なら `None`
    /// - 後: 作った番地
    ///
    /// 篩型で絞らない: 番号はどの値でも (無い番号は拒む)
    #[flux_rs::spec(fn(&Self, usize) -> Option<u32>)]
    pub(super) fn buffer(&self, index: usize) -> Option<u32> {
        self.buffers.get(index).copied()
    }

    /// `index` 番目の変数の番地。
    ///
    /// # 契約
    /// - 拒む: 無い番号なら `None`
    /// - 後: 作った番地
    ///
    /// 篩型で絞らない: 番号はどの値でも (無い番号は拒む)
    #[flux_rs::spec(fn(&Self, usize) -> Option<u32>)]
    pub(super) fn variable(&self, index: usize) -> Option<u32> {
        self.variables.get(index).copied()
    }
}

/// `this` の指すもの。
///
/// # 契約
/// - 拒む: 反映の中のオブジェクトでないポインタなら `End`
/// - 後: 覚えているもの @test(sake::guests d3dreflect::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Ctx<D3dcompiler>, &str, u32) -> Result<Piece, End>)]
fn piece(ctx: &Ctx<'_, '_, D3dcompiler>, api: &'static str, this: u32) -> Result<Piece, End> {
    ctx.dll().reflections.pieces.get(&this).copied().ok_or(unsupported(api, D3dcompilerCase::NotReflection))
}

/// 反映の中の `part` を、反映と共に取る。
///
/// # 契約
/// - 拒む: 反映が無ければ内部の不変条件の違反
/// - 後: `pick` の選んだもの
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号はどの値でも (無ければ止まる)
#[flux_rs::spec(fn(&Ctx<D3dcompiler>, Part, _) -> Result<(&Held, &Resources, &T), End>)]
fn part<'c, T>(ctx: &'c Ctx<'_, '_, D3dcompiler>, part: Part, pick: impl Fn(&'c Resources) -> &'c Vec<T>) -> Result<(&'c Held, &'c Resources, &'c T), End> {
    let held = ctx.dll().reflections.held(part.owner).ok_or(state("オブジェクトの元の反映"))?;
    let resources = held.read.resources.as_ref().ok_or(state("オブジェクトの元の反映の情報"))?;
    let found = pick(resources).get(part.index).ok_or(state("オブジェクトの指すもの"))?;
    Ok((held, resources, found))
}

/// `this` の定数バッファ。無い定数バッファなら `None`。
///
/// # 契約
/// - 拒む: 定数バッファのオブジェクトでないポインタなら `End`
/// - 後: 反映と、その中の定数バッファ @test(sake::guests d3dreflect::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Ctx<D3dcompiler>, &str, u32) -> Result<Option<(&Held, &Resources, &Buffer)>, End>)]
fn buffer<'c>(ctx: &'c Ctx<'_, '_, D3dcompiler>, api: &'static str, this: u32) -> Result<Option<(&'c Held, &'c Resources, &'c Buffer)>, End> {
    match piece(ctx, api, this)? {
        Piece::Buffer(Some(found)) => part(ctx, found, |resources| &resources.buffers).map(Some),
        Piece::Buffer(None) => Ok(None),
        Piece::Variable(_) | Piece::Type(_) => Err(unsupported(api, D3dcompilerCase::NotReflection)),
    }
}

/// `this` の変数。無い変数なら `None`。
///
/// # 契約
/// - 拒む: 変数のオブジェクトでないポインタなら `End`
/// - 後: 反映と、その中の変数 @test(sake::guests d3dreflect::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Ctx<D3dcompiler>, &str, u32) -> Result<Option<(&Held, &Resources, &Variable)>, End>)]
fn variable<'c>(ctx: &'c Ctx<'_, '_, D3dcompiler>, api: &'static str, this: u32) -> Result<Option<(&'c Held, &'c Resources, &'c Variable)>, End> {
    match piece(ctx, api, this)? {
        Piece::Variable(Some(found)) => part(ctx, found, |resources| &resources.variables).map(Some),
        Piece::Variable(None) => Ok(None),
        Piece::Buffer(_) | Piece::Type(_) => Err(unsupported(api, D3dcompilerCase::NotReflection)),
    }
}

/// `this` の型。無い型なら `None`。
///
/// # 契約
/// - 拒む: 型のオブジェクトでないポインタなら `End`
/// - 後: 反映と、その中の型 @test(sake::guests d3dreflect::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Ctx<D3dcompiler>, &str, u32) -> Result<Option<(&Held, &Resources, &Type)>, End>)]
fn kind<'c>(ctx: &'c Ctx<'_, '_, D3dcompiler>, api: &'static str, this: u32) -> Result<Option<(&'c Held, &'c Resources, &'c Type)>, End> {
    match piece(ctx, api, this)? {
        Piece::Type(Some(found)) => part(ctx, found, |resources| &resources.types).map(Some),
        Piece::Type(None) => Ok(None),
        Piece::Buffer(_) | Piece::Variable(_) => Err(unsupported(api, D3dcompilerCase::NotReflection)),
    }
}

/// 語 `words` を `out` へ書いて S_OK を返す。無いもの (`None`) と NULL の出力先は E_FAIL。
///
/// # 契約
/// - 拒む: 止める失敗なら `End`
/// - 後: 書けば S_OK、断れば何も書かず E_FAIL、書けなければ access violation の答え @test(sake::guests d3dreflectkin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, Va, Option<Vec<u32>>) -> Result<Reply, End>)]
fn describe_piece(ctx: &mut Ctx<'_, '_, D3dcompiler>, out: Va, words: Option<Vec<u32>>) -> Result<Reply, End> {
    match words {
        Some(words) if out.get() != 0 => describe(ctx, out, &words),
        _ => Ok(Reply::Return(E_FAIL)),
    }
}

/// ID3D11ShaderReflectionConstantBuffer::GetDesc。
///
/// # 契約
/// - 拒む: 定数バッファのオブジェクトでないポインタなら `End`
/// - 後: D3D11_SHADER_BUFFER_DESC と S_OK。無い定数バッファと NULL の出力先は E_FAIL @test(sake::guests d3dreflect::the_default_host_matches_windows) @test(sake::guests d3dreflectkin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, (u32, Va)) -> Result<Reply, End>)]
pub(super) fn buffer_get_desc(ctx: &mut Ctx<'_, '_, D3dcompiler>, (this, out): (u32, Va)) -> Result<Reply, End> {
    let found = buffer(ctx, "ID3D11ShaderReflectionConstantBuffer::GetDesc", this)?;
    let words = found.map(|(held, _, found)| vec![address(held.block, Some(found.name.place)), found.kind, found.count, found.size, found.flags]);
    describe_piece(ctx, out, words)
}

/// ID3D11ShaderReflectionConstantBuffer::GetVariableByIndex。
///
/// # 契約
/// - 拒む: 定数バッファのオブジェクトでないポインタなら `End`
/// - 後: 番号の変数。無ければ、無い変数のオブジェクト @test(sake::guests d3dreflect::the_default_host_matches_windows) @test(sake::guests d3dreflectkin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 無いもののオブジェクトを作る途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn buffer_get_variable_by_index(ctx: &mut Ctx<'_, '_, D3dcompiler>, (this, index): (u32, u32)) -> Result<Reply, End> {
    let found = buffer(ctx, "ID3D11ShaderReflectionConstantBuffer::GetVariableByIndex", this)?.and_then(|(held, _, found)| held.owned.variable(found.variables.clone().nth(host_len(index))?));
    Nothing::or(ctx, found, |nothing| nothing.variable)
}

/// ID3D11ShaderReflectionConstantBuffer::GetVariableByName。
///
/// # 契約
/// - 拒む: 定数バッファのオブジェクトでないポインタなら `End`。名前を読めなければ access violation
/// - 後: 名前の変数。NULL か無い名前なら、無い変数のオブジェクト @test(sake::guests d3dreflectkin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 無いもののオブジェクトを作る途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, (u32, Va)) -> Result<Reply, End>)]
pub(super) fn buffer_get_variable_by_name(ctx: &mut Ctx<'_, '_, D3dcompiler>, (this, text): (u32, Va)) -> Result<Reply, End> {
    let label = match read_label(ctx, text)? {
        Ok(label) => label,
        Err(reply) => return Ok(reply),
    };
    let found = buffer(ctx, "ID3D11ShaderReflectionConstantBuffer::GetVariableByName", this)?.and_then(|(held, resources, found)| {
        let variables = resources.variables.get(found.variables.clone())?;
        let index = named(variables.iter().map(|variable| &variable.name), label.as_ref())?;
        held.owned.variable(found.variables.clone().nth(index)?)
    });
    Nothing::or(ctx, found, |nothing| nothing.variable)
}

/// ID3D11ShaderReflectionVariable::GetDesc。
///
/// # 契約
/// - 拒む: 変数のオブジェクトでないポインタなら `End`
/// - 後: D3D11_SHADER_VARIABLE_DESC と S_OK。無い変数と NULL の出力先は E_FAIL @test(sake::guests d3dreflect::the_default_host_matches_windows) @test(sake::guests d3dreflectkin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, (u32, Va)) -> Result<Reply, End>)]
pub(super) fn variable_get_desc(ctx: &mut Ctx<'_, '_, D3dcompiler>, (this, out): (u32, Va)) -> Result<Reply, End> {
    let words = variable(ctx, "ID3D11ShaderReflectionVariable::GetDesc", this)?.map(|(held, _, found)| {
        let mut words = vec![address(held.block, Some(found.name.place)), found.start, found.size, found.flags, address(held.block, found.initial)];
        words.extend(found.uses);
        words
    });
    describe_piece(ctx, out, words)
}

/// ID3D11ShaderReflectionVariable::GetType。
///
/// # 契約
/// - 拒む: 変数のオブジェクトでないポインタなら `End`
/// - 後: 変数の型。無い変数なら、無い型のオブジェクト @test(sake::guests d3dreflect::the_default_host_matches_windows) @test(sake::guests d3dreflectkin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 無いもののオブジェクトを作る途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, (u32,)) -> Result<Reply, End>)]
pub(super) fn variable_get_type(ctx: &mut Ctx<'_, '_, D3dcompiler>, (this,): (u32,)) -> Result<Reply, End> {
    let found = variable(ctx, "ID3D11ShaderReflectionVariable::GetType", this)?.and_then(|(held, _, found)| held.owned.types.get(found.kind).copied());
    Nothing::or(ctx, found, |nothing| nothing.kind)
}

/// ID3D11ShaderReflectionVariable::GetBuffer。
///
/// # 契約
/// - 拒む: 変数のオブジェクトでないポインタなら `End`
/// - 後: 変数の入る定数バッファ。無い変数なら、無い定数バッファのオブジェクト @test(sake::guests d3dreflect::the_default_host_matches_windows) @test(sake::guests d3dreflectkin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 無いもののオブジェクトを作る途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, (u32,)) -> Result<Reply, End>)]
pub(super) fn variable_get_buffer(ctx: &mut Ctx<'_, '_, D3dcompiler>, (this,): (u32,)) -> Result<Reply, End> {
    let found = variable(ctx, "ID3D11ShaderReflectionVariable::GetBuffer", this)?.and_then(|(held, _, found)| held.owned.buffer(found.buffer));
    Nothing::or(ctx, found, |nothing| nothing.buffer)
}

/// ID3D11ShaderReflectionVariable::GetInterfaceSlot。
///
/// # 契約
/// - 拒む: 変数のオブジェクトでないポインタなら `End`
/// - 後: 配列の番号のインターフェイスの番号。インターフェイスの変数でないか、配列の外なら -1 @test(sake::guests d3dreflectkin::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn variable_get_interface_slot(ctx: &mut Ctx<'_, '_, D3dcompiler>, (this, index): (u32, u32)) -> Result<Reply, End> {
    let found = variable(ctx, "ID3D11ShaderReflectionVariable::GetInterfaceSlot", this)?;
    Ok(Reply::Return(found.map_or(u32::MAX, |(_, _, found)| interface_slot(found.slot, found.size, index))))
}

/// ID3D11ShaderReflectionType::GetDesc。
///
/// # 契約
/// - 拒む: 型のオブジェクトでないポインタなら `End`
/// - 後: D3D11_SHADER_TYPE_DESC (5.0 より前は名前が NULL) と S_OK。無い型と NULL の出力先は E_FAIL @test(sake::guests d3dreflect::the_default_host_matches_windows) @test(sake::guests d3dreflectkin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, (u32, Va)) -> Result<Reply, End>)]
pub(super) fn type_get_desc(ctx: &mut Ctx<'_, '_, D3dcompiler>, (this, out): (u32, Va)) -> Result<Reply, End> {
    let words = kind(ctx, "ID3D11ShaderReflectionType::GetDesc", this)?.map(|(held, _, found)| {
        let mut words = found.shape.to_vec();
        words.extend([found.offset, address(held.block, found.name.as_ref().map(|name| name.place))]);
        words
    });
    describe_piece(ctx, out, words)
}

/// ID3D11ShaderReflectionType::GetMemberTypeByIndex。
///
/// # 契約
/// - 拒む: 型のオブジェクトでないポインタなら `End`
/// - 後: 番号の持つ変数の型。無ければ、無い型のオブジェクト @test(sake::guests d3dreflect::the_default_host_matches_windows) @test(sake::guests d3dreflectkin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 無いもののオブジェクトを作る途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn type_get_member_type_by_index(ctx: &mut Ctx<'_, '_, D3dcompiler>, (this, index): (u32, u32)) -> Result<Reply, End> {
    let found = kind(ctx, "ID3D11ShaderReflectionType::GetMemberTypeByIndex", this)?.and_then(|(held, _, found)| held.owned.types.get(found.members.get(host_len(index))?.1).copied());
    Nothing::or(ctx, found, |nothing| nothing.kind)
}

/// ID3D11ShaderReflectionType::GetMemberTypeByName。
///
/// # 契約
/// - 拒む: 型のオブジェクトでないポインタなら `End`。名前を読めなければ access violation
/// - 後: 名前の持つ変数の型。NULL か無い名前なら、無い型のオブジェクト @test(sake::guests d3dreflect::the_default_host_matches_windows) @test(sake::guests d3dreflectkin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 無いもののオブジェクトを作る途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, (u32, Va)) -> Result<Reply, End>)]
pub(super) fn type_get_member_type_by_name(ctx: &mut Ctx<'_, '_, D3dcompiler>, (this, text): (u32, Va)) -> Result<Reply, End> {
    let label = match read_label(ctx, text)? {
        Ok(label) => label,
        Err(reply) => return Ok(reply),
    };
    let found = kind(ctx, "ID3D11ShaderReflectionType::GetMemberTypeByName", this)?.and_then(|(held, _, found)| {
        let index = named(found.members.iter().map(|(name, _)| name), label.as_ref())?;
        held.owned.types.get(found.members.get(index)?.1).copied()
    });
    Nothing::or(ctx, found, |nothing| nothing.kind)
}

/// ID3D11ShaderReflectionType::GetMemberTypeName。
///
/// # 契約
/// - 拒む: 型のオブジェクトでないポインタなら `End`
/// - 後: 番号の持つ変数の名前の番地。無い番号なら NULL、無い型なら `$Invalid` の番地 @test(sake::guests d3dreflect::the_default_host_matches_windows) @test(sake::guests d3dreflectkin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 無いもののオブジェクトを作る途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn type_get_member_type_name(ctx: &mut Ctx<'_, '_, D3dcompiler>, (this, index): (u32, u32)) -> Result<Reply, End> {
    let found = kind(ctx, "ID3D11ShaderReflectionType::GetMemberTypeName", this)?.map(|(held, _, found)| address(held.block, found.members.get(host_len(index)).map(|(name, _)| name.place)));
    Nothing::or(ctx, found, |nothing| nothing.label)
}

/// 型 `this` と `other` の比べ方 `same` の答え。
///
/// # 契約
/// - 拒む: 型のオブジェクトでないポインタなら `End`
/// - 後: `this` が無い型なら E_FAIL、`other` が無い型か `same` が偽なら S_FALSE、真なら S_OK。`other` の先頭を読めなければ access violation の答え @test(sake::guests d3dreflectkin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, &str, (u32, Va), _) -> Result<Reply, End>)]
fn compare(ctx: &mut Ctx<'_, '_, D3dcompiler>, api: &'static str, (this, other): (u32, Va), same: impl Fn(&Resources, usize, u32) -> bool) -> Result<Reply, End> {
    let Piece::Type(mine) = piece(ctx, api, this)? else { return Err(unsupported(api, D3dcompilerCase::NotReflection)) };
    let Some(mine) = mine else { return Ok(Reply::Return(E_FAIL)) };
    if let Err(reply) = ctx.read_or_raise::<u32>(other)? {
        return Ok(reply);
    }
    let Some((_, _, other)) = kind(ctx, api, other.get())? else { return Ok(Reply::Return(S_FALSE)) };
    let (_, resources, _) = part(ctx, mine, |resources| &resources.types)?;
    Ok(Reply::Return(if same(resources, mine.index, other.at) { S_OK } else { S_FALSE }))
}

/// ID3D11ShaderReflectionType::IsEqual。
///
/// # 契約
/// - 拒む: 型のオブジェクトでないポインタなら `End`
/// - 後: 同じ記録の型なら S_OK、違えば S_FALSE、無い型の方法なら E_FAIL @test(sake::guests d3dreflectkin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `other` の先頭を読む途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, (u32, Va)) -> Result<Reply, End>)]
pub(super) fn type_is_equal(ctx: &mut Ctx<'_, '_, D3dcompiler>, args: (u32, Va)) -> Result<Reply, End> {
    compare(ctx, "ID3D11ShaderReflectionType::IsEqual", args, |resources, mine, at| resources.types.get(mine).is_some_and(|kind| kind.at == at))
}

/// ID3D11ShaderReflectionType::GetSubType。
///
/// # 契約
/// - 拒む: 型のオブジェクトでないポインタなら `End`
/// - 後: インターフェイスの変数の元の型。無ければ NULL、無い型なら自分 @test(sake::guests d3dreflectkin::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, (u32,)) -> Result<Reply, End>)]
pub(super) fn type_get_sub_type(ctx: &mut Ctx<'_, '_, D3dcompiler>, (this,): (u32,)) -> Result<Reply, End> {
    let found = kind(ctx, "ID3D11ShaderReflectionType::GetSubType", this)?;
    Ok(Reply::Return(found.map_or(this, |(held, _, found)| related(held, found.under))))
}

/// ID3D11ShaderReflectionType::GetBaseClass。
///
/// # 契約
/// - 拒む: 型のオブジェクトでないポインタなら `End`
/// - 後: 基のクラスの型。無ければ NULL、無い型なら自分 @test(sake::guests d3dreflectkin::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, (u32,)) -> Result<Reply, End>)]
pub(super) fn type_get_base_class(ctx: &mut Ctx<'_, '_, D3dcompiler>, (this,): (u32,)) -> Result<Reply, End> {
    let found = kind(ctx, "ID3D11ShaderReflectionType::GetBaseClass", this)?;
    Ok(Reply::Return(found.map_or(this, |(held, _, found)| related(held, found.base))))
}

/// 反映 `held` の、番号 `number` の型の番地。
///
/// # 契約
/// - 後: 番号が無ければ NULL
///
/// 篩型で絞らない: 番号はどの値でも (無ければ NULL)
#[flux_rs::spec(fn(&Held, Option<usize>) -> u32)]
fn related(held: &Held, number: Option<usize>) -> u32 {
    match number.and_then(|number| held.owned.types.get(number)) {
        Some(&addr) => addr,
        None => 0,
    }
}

/// ID3D11ShaderReflectionType::GetNumInterfaces。
///
/// # 契約
/// - 拒む: 型のオブジェクトでないポインタなら `End`
/// - 後: 実装するインターフェイスの数。無い型なら 0 @test(sake::guests d3dreflectkin::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, (u32,)) -> Result<Reply, End>)]
pub(super) fn type_get_num_interfaces(ctx: &mut Ctx<'_, '_, D3dcompiler>, (this,): (u32,)) -> Result<Reply, End> {
    let found = kind(ctx, "ID3D11ShaderReflectionType::GetNumInterfaces", this)?;
    Ok(Reply::Return(found.map_or(0, |(_, _, found)| found.interface_count)))
}

/// ID3D11ShaderReflectionType::GetInterfaceByIndex。
///
/// # 契約
/// - 拒む: 型のオブジェクトでないポインタなら `End`
/// - 後: 番号の実装するインターフェイスの型。無ければ、無い型のオブジェクト @test(sake::guests d3dreflectkin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 無いもののオブジェクトを作る途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn type_get_interface_by_index(ctx: &mut Ctx<'_, '_, D3dcompiler>, (this, index): (u32, u32)) -> Result<Reply, End> {
    let found = kind(ctx, "ID3D11ShaderReflectionType::GetInterfaceByIndex", this)?.and_then(|(held, _, found)| held.owned.types.get(*found.interfaces.get(host_len(index))?).copied());
    Nothing::or(ctx, found, |nothing| nothing.kind)
}

/// ID3D11ShaderReflectionType::IsOfType。
///
/// # 契約
/// - 拒む: 型のオブジェクトでないポインタなら `End`
/// - 後: 同じ記録の型か、その派生のクラスなら S_OK、違えば S_FALSE、無い型の方法なら E_FAIL @test(sake::guests d3dreflectkin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `other` の先頭を読む途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, (u32, Va)) -> Result<Reply, End>)]
pub(super) fn type_is_of_type(ctx: &mut Ctx<'_, '_, D3dcompiler>, args: (u32, Va)) -> Result<Reply, End> {
    compare(ctx, "ID3D11ShaderReflectionType::IsOfType", args, Resources::descends)
}

/// ID3D11ShaderReflectionType::ImplementsInterface。
///
/// # 契約
/// - 拒む: 型のオブジェクトでないポインタなら `End`
/// - 後: 自分か基のクラスがそのインターフェイスを実装するなら S_OK、違えば (自分自身のインターフェイスでも) S_FALSE、無い型の方法なら E_FAIL @test(sake::guests d3dreflectkin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `other` の先頭を読む途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, (u32, Va)) -> Result<Reply, End>)]
pub(super) fn type_implements_interface(ctx: &mut Ctx<'_, '_, D3dcompiler>, args: (u32, Va)) -> Result<Reply, End> {
    compare(ctx, "ID3D11ShaderReflectionType::ImplementsInterface", args, Resources::implements)
}
