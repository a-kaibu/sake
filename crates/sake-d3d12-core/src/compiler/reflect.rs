//! D3DReflect と ID3D11ShaderReflection (ID3D12ShaderReflection も同じ方法の並び)。
//!
//! 入れ物を写したヒープのブロックに名前と初期値があり、答えの文字列はその中を指す。定数バッファ・変数・型のオブジェクトは反映と同時に
//! 全て作り、反映の最後の参照を離したときに全て消す。ブロックと区画を作る・消すのは殻で、[`NewReflection`]・[`FreeReflection`]・
//! [`MakeNothing`] で頼む。

use sake_core::end::Broken;
use sake_ordered::BTreeMap;
use sake_save::Save;
use sake_shader::reflection::{Reflection, Unread};
use sake_winapi::args::ComObject;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::{ByteSize, WordOut};
use sake_winapi::word::Word;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::blob::IID_IUNKNOWN;
use super::cases::D3dcompilerCase;
use super::container::{E_FAIL, open};

mod asks;
pub mod buffers;
mod layout;
#[cfg(test)]
mod tests;
pub mod objects;
pub mod queries;
pub mod types;

use objects::{Nothing, Owned, Part, Piece};

pub use asks::{FreeReflection, Made, MakeNothing, NewReflection};

/// S_OK。
pub(crate) const S_OK: u32 = 0;
/// S_FALSE。
pub(crate) const S_FALSE: u32 = 1;
/// E_INVALIDARG。
pub(crate) const E_INVALIDARG: u32 = 0x8007_0057;
/// E_NOINTERFACE。
const E_NOINTERFACE: u32 = 0x8000_4002;
/// IID_ID3D11ShaderReflection (d3dcompiler_47)。
const IID_ELEVEN: [u8; 16] = [0xA1, 0x6C, 0x53, 0x8D, 0xCA, 0x0C, 0x56, 0x49, 0xA8, 0x37, 0x78, 0x69, 0x63, 0x75, 0x55, 0x84];
/// IID_ID3D12ShaderReflection。
const IID_TWELVE: [u8; 16] = [0x7D, 0x79, 0x58, 0x5A, 0x2C, 0xA7, 0x8D, 0x47, 0x8B, 0xA2, 0xEF, 0xC6, 0xB0, 0xEF, 0xE8, 0x8E];

/// 作った反映の集まり。
#[derive(Debug, Default, Save)]
pub struct Reflections {
    /// 反映の番地ごとの、参照の数と中身。
    held: BTreeMap<u32, (u32, Held)>,
    /// 定数バッファ・変数・型のオブジェクトの番地が指すもの。
    pieces: BTreeMap<u32, Piece>,
    /// 無いものを頼まれたときに返す、プロセスに一組だけのオブジェクト。
    nothing: Option<Nothing>,
}

/// 一つの反映。
#[derive(Debug, Save)]
pub struct Held {
    /// 入れ物の写しの先頭。
    pub(crate) block: u32,
    /// 読んだ中身。
    pub(crate) read: Reflection,
    /// 作ったオブジェクト。
    pub(crate) owned: Owned,
    /// 割り当ての答えに空間と番号を付けるか (Direct3D 12 の IID で作った)。
    pub(crate) twelve: bool,
}

/// 処理の関数の借りる状態。
pub struct State<'a> {
    /// 反映の表。
    pub reflections: &'a mut Reflections,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
    /// プログラムの番地の幅。
    pub word: Word,
}

impl Reflections {
    /// 番地 `this` の反映。
    ///
    /// # 契約
    /// - 後: 覚えた番地だけが中身を答える @test(sake::guests d3dreflect::the_default_host_matches_windows)
    ///
    /// # Errors
    /// 反映のポインタでない。
    pub fn held(&self, this: u32) -> Result<&Held, Halt> {
        self.held.get(&this).map(|(_, held)| held).ok_or(Halt::Refused(D3dcompilerCase::NotReflection.into()))
    }

    /// 参照を一つ増やした後の数。
    ///
    /// # 契約
    /// - 後: 増やした後の数 @test(sake::guests d3dreflect::the_default_host_matches_windows)
    ///
    /// # Errors
    /// 反映のポインタでない。数があふれる。
    pub fn retain(&mut self, this: u32) -> Result<u32, Halt> {
        let (refs, _) = self.held.get_mut(&this).ok_or(Halt::Refused(D3dcompilerCase::NotReflection.into()))?;
        *refs = refs.checked_add(1).ok_or(Halt::Exhausted(kome::Resource::Objects))?;
        Ok(*refs)
    }

    /// 参照を一つ減らす。0 になったら反映とそのオブジェクトを表から外し、殻が空けるものを返す。
    ///
    /// # 契約
    /// - 後: 残りの数と、0 になったなら外したもの @test(sake::guests d3dreflect::the_default_host_matches_windows)
    ///
    /// # Errors
    /// 反映のポインタでない。
    pub fn release(&mut self, this: u32) -> Result<(u32, Option<FreeReflection>), Halt> {
        let (refs, _) = self.held.get_mut(&this).ok_or(Halt::Refused(D3dcompilerCase::NotReflection.into()))?;
        let left = refs.checked_sub(1).ok_or(Halt::Broken(Broken::State("参照の数が 0 の反映")))?;
        *refs = left;
        if left != 0 {
            return Ok((left, None));
        }
        let (_, gone) = self.held.remove(&this).ok_or(Halt::Broken(Broken::State("離した反映の中身")))?;
        for address in gone.owned.all() {
            self.pieces.remove(&address);
        }
        Ok((left, Some(FreeReflection { this, block: gone.block, owned: gone.owned })))
    }

    /// 作ったオブジェクトを参照 1 の反映として覚える。
    fn adopt(&mut self, made: Made, read: Reflection, twelve: bool) {
        let Made { this, block, owned } = made;
        let lists: [(&Vec<u32>, fn(Option<Part>) -> Piece); 3] = [(&owned.buffers, Piece::Buffer), (&owned.variables, Piece::Variable), (&owned.types, Piece::Type)];
        for (lists, kind) in lists {
            for (index, &address) in lists.iter().enumerate() {
                self.pieces.insert(address, kind(Some(Part { owner: this, index })));
            }
        }
        self.held.insert(this, (1, Held { block, read, owned, twelve }));
    }
}

/// D3DReflect の IID `wanted` が頼む版。
///
/// # 契約
/// - 拒む: 二つの IID の他なら `None`
/// - 後: Direct3D 12 の IID なら真、11 の IID なら偽 @test(sake::guests d3dreflectbad::the_default_host_matches_windows) @kani(d3dcompiler_reflection_interfaces)
#[must_use]
pub fn made_by(wanted: &[u8; 16]) -> Option<bool> {
    if *wanted == IID_ELEVEN {
        Some(false)
    } else if *wanted == IID_TWELVE {
        Some(true)
    } else {
        None
    }
}

/// 照会 `wanted` に反映が答えるか。
///
/// # 契約
/// - 後: IUnknown と、作れる二つの IID だけが真 @test(sake::guests d3dreflectbad::the_default_host_matches_windows) @kani(d3dcompiler_reflection_interfaces)
#[must_use]
pub fn answers(wanted: &[u8; 16]) -> bool {
    *wanted == IID_IUNKNOWN || made_by(wanted).is_some()
}

/// D3DReflect の、殻がオブジェクトを作った後に使うもの。
#[derive(Clone, Debug, Save)]
pub struct Reflecting {
    /// 出力先。
    out: WordOut,
    /// 読んだ中身。
    read: Reflection,
    /// Direct3D 12 の IID か。
    twelve: bool,
}

/// D3DReflect — シェーダーの入れ物を読み、その中身を答えるオブジェクトを作る。
pub struct Reflect;

impl Operation for Reflect {
    type Args = (Va, ByteSize, Va, WordOut);
    type State<'a> = State<'a>;
    type Ask = NewReflection;
    type Next = Reflecting;

    /// # 契約
    /// - 後: 壊れた入れ物と NULL は D3DERR_INVALIDCALL、検査和の違いは E_FAIL、知らない IID と要る区画の無い入れ物は E_INVALIDARG、NULL の出力先は E_FAIL (この順に確かめる) で、出力先は元のまま。他は参照 1 の反映と S_OK。最後のエラーは変えない @test(sake::guests d3dreflect::the_default_host_matches_windows) @test(sake::guests d3dreflectbad::the_default_host_matches_windows)
    fn start(mut state: State<'_>, (data, size, iid, out): Self::Args) -> Result<Step<NewReflection, Reflecting>, Halt> {
        let container = match open(&mut state.guest, data, size.0)? {
            Ok(container) => container,
            Err(result) => return Ok(Step::Done(Answer::new(result))),
        };
        let wanted = state.guest.read(iid)?;
        let Some(twelve) = made_by(&wanted) else { return Ok(Step::Done(Answer::new(E_INVALIDARG))) };
        let read = match Reflection::read(&container) {
            Ok(read) => read,
            Err(Unread::Missing) => return Ok(Step::Done(Answer::new(E_INVALIDARG))),
            Err(Unread::Broken) => return Err(Halt::Refused(D3dcompilerCase::BrokenReflection.into())),
        };
        if out.at().get() == 0 {
            return Ok(Step::Done(Answer::new(E_FAIL)));
        }
        let (buffers, variables, types) = match &read.resources {
            Some(found) => (found.buffers.len(), found.variables.len(), found.types.len()),
            None => (0, 0, 0),
        };
        Ok(Step::Ask(NewReflection { bytes: container.bytes, buffers, variables, types }, Reflecting { out, read, twelve }))
    }

    fn resume(mut state: State<'_>, next: Reflecting, made: Made) -> Result<Step<NewReflection, Reflecting>, Halt> {
        let this = made.this;
        state.reflections.adopt(made, next.read, next.twelve);
        state.guest.write(next.out.at(), &next.out.encoded(this))?;
        Ok(Step::Done(Answer::new(S_OK)))
    }
}

/// ID3D11ShaderReflection::QueryInterface。
///
/// # 契約
/// - 後: NULL の出力先は E_FAIL。IUnknown と 11 と 12 の反映の IID は参照を一つ増やし、同じポインタを書いて S_OK。他は NULL を書いて E_NOINTERFACE。最後のエラーは変えない @test(sake::guests d3dreflectbad::the_default_host_matches_windows) @test(sake::guests d3dreflectkin::the_default_host_matches_windows)
///
/// # Errors
/// 反映でないポインタ。出力先に書けないか IID を読めない。
pub fn query_interface(mut state: State<'_>, (this, iid, out): (ComObject, Va, WordOut)) -> Result<Answer, Halt> {
    state.reflections.held(this.0)?;
    if out.at().get() == 0 {
        return Ok(Answer::new(E_FAIL));
    }
    let wanted = state.guest.read(iid)?;
    let known = answers(&wanted);
    state.guest.write(out.at(), &out.encoded(if known { this.0 } else { 0 }))?;
    if !known {
        return Ok(Answer::new(E_NOINTERFACE));
    }
    state.reflections.retain(this.0)?;
    Ok(Answer::new(S_OK))
}

/// ID3D11ShaderReflection::AddRef。
///
/// # 契約
/// - 後: 参照を一つ増やし、増やした後の数。最後のエラーは変えない @test(sake::guests d3dreflect::the_default_host_matches_windows)
///
/// # Errors
/// 反映でないポインタ。数があふれる。
pub fn add_ref(reflections: &mut Reflections, (this,): (ComObject,)) -> Result<Answer, Halt> {
    reflections.retain(this.0).map(Answer::new)
}

/// ID3D11ShaderReflection::Release。
pub struct Release;

impl Operation for Release {
    type Args = (ComObject,);
    type State<'a> = &'a mut Reflections;
    type Ask = FreeReflection;
    type Next = u32;

    /// # 契約
    /// - 後: 参照を一つ減らした残り。0 なら入れ物の写しと、定数バッファ・変数・型のオブジェクトも消す。最後のエラーは変えない @test(sake::guests d3dreflect::the_default_host_matches_windows)
    fn start(reflections: &mut Reflections, (this,): (ComObject,)) -> Result<Step<FreeReflection, u32>, Halt> {
        let (left, gone) = reflections.release(this.0)?;
        Ok(match gone {
            Some(gone) => Step::Ask(gone, left),
            None => Step::Done(Answer::new(left)),
        })
    }

    fn resume(_: &mut Reflections, left: u32, (): ()) -> Result<Step<FreeReflection, u32>, Halt> {
        Ok(Step::Done(Answer::new(left)))
    }
}
