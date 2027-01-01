//! 型を尋ねる方法。

use sake_num::{Absent, OrAbsent as _, host_len};
use sake_shader::reflection::address;
use sake_shader::resources::Resources;
use sake_winapi::args::{ComObject, Index};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::super::cases::D3dcompilerCase;
use super::super::container::E_FAIL;
use super::buffers::describe_piece;
use super::layout::Field;
use super::objects::{Lookup, Missing, Piece, named};
use super::queries::read_label;
use super::{Held, Reflections, S_FALSE, S_OK, State};

/// ID3D11ShaderReflectionType::GetDesc。
///
/// # 契約
/// - 後: D3D11_SHADER_TYPE_DESC (5.0 より前は名前が NULL) と S_OK。無い型と NULL の出力先は E_FAIL @test(sake::guests d3dreflect::the_default_host_matches_windows) @test(sake::guests d3dreflectkin::the_default_host_matches_windows)
///
/// # Errors
/// 型のオブジェクトでないポインタ。出力先に書けない。
pub fn get_desc(mut state: State<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let fields = state.reflections.kind(this.0)?.map(|(held, _, found)| {
        let mut fields = found.shape.map(Field::Value).to_vec();
        fields.extend([Field::Value(found.offset), Field::Address(address(held.block, found.name.as_ref().map(|name| name.place)))]);
        fields
    });
    describe_piece(&mut state.guest, out, state.word, fields)
}

/// ID3D11ShaderReflectionType::GetMemberTypeByIndex の引き方: 番号の持つ変数の型。
pub struct MemberByIndex;

impl Lookup for MemberByIndex {
    type Args = (ComObject, Index);
    const MISSING: Missing = Missing::Kind;

    fn find(state: &mut State<'_>, (this, index): Self::Args) -> Result<Option<u32>, Halt> {
        Ok(state.reflections.kind(this.0)?.and_then(|(held, _, found)| held.owned.types.get(found.members.get(host_len(index.0))?.1).copied()))
    }
}

/// ID3D11ShaderReflectionType::GetMemberTypeByName の引き方: 名前の持つ変数の型。
pub struct MemberByName;

impl Lookup for MemberByName {
    type Args = (ComObject, Va);
    const MISSING: Missing = Missing::Kind;

    fn find(state: &mut State<'_>, (this, text): Self::Args) -> Result<Option<u32>, Halt> {
        let label = read_label(&mut state.guest, text)?;
        Ok(state.reflections.kind(this.0)?.and_then(|(held, _, found)| {
            let index = named(found.members.iter().map(|(name, _)| name), label.as_ref())?;
            held.owned.types.get(found.members.get(index)?.1).copied()
        }))
    }
}

/// ID3D11ShaderReflectionType::GetMemberTypeName の引き方: 番号の持つ変数の名前の番地。無い番号なら NULL、無い型なら `$Invalid`。
pub struct MemberName;

impl Lookup for MemberName {
    type Args = (ComObject, Index);
    const MISSING: Missing = Missing::Label;

    fn find(state: &mut State<'_>, (this, index): Self::Args) -> Result<Option<u32>, Halt> {
        Ok(state.reflections.kind(this.0)?.map(|(held, _, found)| address(held.block, found.members.get(host_len(index.0)).map(|(name, _)| name.place))))
    }
}

/// ID3D11ShaderReflectionType::GetInterfaceByIndex の引き方: 番号の実装するインターフェイスの型。
pub struct InterfaceByIndex;

impl Lookup for InterfaceByIndex {
    type Args = (ComObject, Index);
    const MISSING: Missing = Missing::Kind;

    fn find(state: &mut State<'_>, (this, index): Self::Args) -> Result<Option<u32>, Halt> {
        Ok(state.reflections.kind(this.0)?.and_then(|(held, _, found)| held.owned.types.get(*found.interfaces.get(host_len(index.0))?).copied()))
    }
}

/// 型 `this` と `other` の比べ方 `same` の答え。`this` が無い型なら E_FAIL、`other` が無い型か `same` が偽なら S_FALSE、真なら S_OK。
/// `other` の先頭を読めなければ access violation。
fn compare(state: &mut State<'_>, (this, other): (ComObject, Va), same: impl Fn(&Resources, usize, u32) -> bool) -> Result<Answer, Halt> {
    let Piece::Type(mine) = state.reflections.piece(this.0)? else { return Err(Halt::Refused(D3dcompilerCase::NotReflection.into())) };
    let Some(mine) = mine else { return Ok(Answer::new(E_FAIL)) };
    state.guest.read::<4>(other)?;
    let Some((_, _, other)) = state.reflections.kind(other.get())? else { return Ok(Answer::new(S_FALSE)) };
    let (_, resources, _) = state.reflections.part(mine, |resources| &resources.types)?;
    Ok(Answer::new(if same(resources, mine.index, other.at) { S_OK } else { S_FALSE }))
}

/// ID3D11ShaderReflectionType::IsEqual。
///
/// # 契約
/// - 後: 同じ記録の型なら S_OK、違えば S_FALSE、無い型の方法なら E_FAIL @test(sake::guests d3dreflectkin::the_default_host_matches_windows)
///
/// # Errors
/// 型のオブジェクトでないポインタ。
pub fn is_equal(mut state: State<'_>, args: (ComObject, Va)) -> Result<Answer, Halt> {
    compare(&mut state, args, |resources, mine, at| resources.types.get(mine).is_some_and(|kind| kind.at == at))
}

/// ID3D11ShaderReflectionType::IsOfType。
///
/// # 契約
/// - 後: 同じ記録の型か、その派生のクラスなら S_OK、違えば S_FALSE、無い型の方法なら E_FAIL @test(sake::guests d3dreflectkin::the_default_host_matches_windows)
///
/// # Errors
/// 型のオブジェクトでないポインタ。
pub fn is_of_type(mut state: State<'_>, args: (ComObject, Va)) -> Result<Answer, Halt> {
    compare(&mut state, args, Resources::descends)
}

/// ID3D11ShaderReflectionType::ImplementsInterface。
///
/// # 契約
/// - 後: 自分か基のクラスがそのインターフェイスを実装するなら S_OK、違えば (自分自身のインターフェイスでも) S_FALSE、無い型の方法なら E_FAIL @test(sake::guests d3dreflectkin::the_default_host_matches_windows)
///
/// # Errors
/// 型のオブジェクトでないポインタ。
pub fn implements_interface(mut state: State<'_>, args: (ComObject, Va)) -> Result<Answer, Halt> {
    compare(&mut state, args, Resources::implements)
}

/// 反映 `held` の、番号 `number` の型の番地。
fn related(held: &Held, number: Option<usize>) -> u32 {
    match number.and_then(|number| held.owned.types.get(number)) {
        Some(&address) => address,
        None => 0,
    }
}

/// ID3D11ShaderReflectionType::GetSubType。
///
/// # 契約
/// - 後: インターフェイスの変数の元の型。無ければ NULL、無い型なら自分 @test(sake::guests d3dreflectkin::the_default_host_matches_windows)
///
/// # Errors
/// 型のオブジェクトでないポインタ。
pub fn get_sub_type(reflections: &mut Reflections, (this,): (ComObject,)) -> Result<Answer, Halt> {
    let found = reflections.kind(this.0)?;
    Ok(Answer::new(found.map(|(held, _, found)| related(held, found.under)).absent(Absent::Omitted, this.0)))
}

/// ID3D11ShaderReflectionType::GetBaseClass。
///
/// # 契約
/// - 後: 基のクラスの型。無ければ NULL、無い型なら自分 @test(sake::guests d3dreflectkin::the_default_host_matches_windows)
///
/// # Errors
/// 型のオブジェクトでないポインタ。
pub fn get_base_class(reflections: &mut Reflections, (this,): (ComObject,)) -> Result<Answer, Halt> {
    let found = reflections.kind(this.0)?;
    Ok(Answer::new(found.map(|(held, _, found)| related(held, found.base)).absent(Absent::Omitted, this.0)))
}

/// ID3D11ShaderReflectionType::GetNumInterfaces。
///
/// # 契約
/// - 後: 実装するインターフェイスの数。無い型なら 0 @test(sake::guests d3dreflectkin::the_default_host_matches_windows)
///
/// # Errors
/// 型のオブジェクトでないポインタ。
pub fn get_num_interfaces(reflections: &mut Reflections, (this,): (ComObject,)) -> Result<Answer, Halt> {
    let found = reflections.kind(this.0)?;
    Ok(Answer::new(found.map(|(_, _, found)| found.interface_count).absent(Absent::Omitted, 0)))
}
