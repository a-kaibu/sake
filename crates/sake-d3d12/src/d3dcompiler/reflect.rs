//! D3DReflect と ID3D11ShaderReflection (ID3D12ShaderReflection も同じ方法の並び)。
//!
//! 入れ物を写したヒープのブロックに名前と初期値があり、答えの文字列はその中を指す。定数バッファ・変数・型のオブジェクトは反映と同時に
//! 全て作り、反映の最後の参照を離したときに全て消す ([`super::pieces`])。

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use sake::win::args::{ComObject, DataLength, Index};
use sake_ordered::BTreeMap;

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::{self, Guest as _};
use sake::win::api::{Api, api, unsupported};
use crate::d3dcompiler::cases::D3dcompilerCase;
use sake_d3d12_core::compiler::Group;
use sake::win::ctx::Ctx;
use sake::win::ole32::com::{Counted, IID_IUNKNOWN, S_OK, guid};
use sake::win::state;

use super::api::E_FAIL;
use super::container::open;
use super::pieces::{Nothing, Owned, Piece};
use super::program::Level;
use super::reflection::{Reflection, Unread, address};
use super::resources::{Binding, Name, Resources};
use super::signature::Parameter;
use super::{D3dcompiler, vtables};
mod queries;
pub(super) use queries::{get_desc, read_label, named, get_constant_buffer_by_index, get_constant_buffer_by_name, get_resource_binding_desc, get_resource_binding_desc_by_name, get_input_parameter_desc, get_output_parameter_desc, get_patch_constant_parameter_desc, get_variable_by_name, get_num_interface_slots, get_min_feature_level, get_thread_group_size, get_requires_flags};

/// 反映の関数。
pub static APIS: [Api; 1] = [
    api!(D3dcompiler, "D3DReflect", d3d_reflect),
];

/// E_INVALIDARG。
pub(super) const E_INVALIDARG: u32 = 0x8007_0057;
/// E_NOINTERFACE。
const E_NOINTERFACE: u32 = 0x8000_4002;
/// S_FALSE。
pub(super) const S_FALSE: u32 = 1;
/// IID_ID3D11ShaderReflection (d3dcompiler_47)。
const IID_ELEVEN: [u8; 16] = guid(0x8D536CA1_0CCA_4956_A837_786963755584);
/// IID_ID3D12ShaderReflection。
const IID_TWELVE: [u8; 16] = guid(0x5A58797D_A72C_478D_8BA2_EFC6B0EFE88E);

/// 作った反映の集まり。
#[derive(Debug, Default, Save)]
pub(super) struct Reflections {
    /// 反映の番地と参照の数。値は入れ物の写しのブロック。
    #[save(1)]
    counted: Counted<u32>,
    /// 反映の番地ごとの中身。
    #[save(2)]
    held: BTreeMap<u32, Held>,
    /// 定数バッファ・変数・型のオブジェクトの番地が指すもの。
    #[save(3)]
    pub(super) pieces: BTreeMap<u32, Piece>,
    /// 無いものを頼まれたときに返す、プロセスに一組だけのオブジェクト。
    #[save(4)]
    pub(super) nothing: Option<Nothing>,
}

/// 一つの反映。
#[derive(Debug, Save)]
pub(super) struct Held {
    /// 入れ物の写しの先頭。
    #[save(1)]
    pub(super) block: u32,
    /// 読んだ中身。
    #[save(2)]
    pub(super) read: Reflection,
    /// 作ったオブジェクト。
    #[save(3)]
    pub(super) owned: Owned,
    /// 割り当ての答えに空間と番号を付けるか (Direct3D 12 の IID で作った)。
    #[save(4)]
    twelve: bool,
}

impl Reflections {
    /// 番地 `this` の反映。
    pub(super) fn held(&self, this: u32) -> Option<&Held> {
        self.held.get(&this)
    }
}

/// `this` の反映。
///
/// # 契約
/// - 拒む: 反映でないポインタなら `End`
/// - 後: 覚えている反映 @test(sake::guests d3dreflect::the_default_host_matches_windows)
fn held<'c>(ctx: &'c Ctx<'_, '_, D3dcompiler>, api: &'static str, this: u32) -> Result<&'c Held, End> {
    ctx.dll().reflections.held(this).ok_or(unsupported(api, D3dcompilerCase::NotReflection))
}

/// D3DReflect の IID `wanted` が頼む版。
///
/// # 契約
/// - 拒む: 二つの IID の他なら `None`
/// - 後: Direct3D 12 の IID なら真、11 の IID なら偽 @test(sake::guests d3dreflectbad::the_default_host_matches_windows) @kani(d3dcompiler_reflection_interfaces)
pub(super) fn made_by(wanted: &[u8; 16]) -> Option<bool> {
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
pub(super) fn answers(wanted: &[u8; 16]) -> bool {
    *wanted == IID_IUNKNOWN || made_by(wanted).is_some()
}

/// D3DReflect — シェーダーの入れ物を読み、その中身を答えるオブジェクトを作る。
///
/// # 契約
/// - 拒む: 区画の外を指す入れ物、作れないオブジェクトなら `End`
/// - 後: 壊れた入れ物と NULL は D3DERR_INVALIDCALL、検査和の違いは E_FAIL、知らない IID と要る区画の無い入れ物は E_INVALIDARG、NULL の出力先は E_FAIL (この順に確かめる) で、出力先は元のまま。他は参照 1 の反映と S_OK。最後のエラーは変えない @test(sake::guests d3dreflect::the_default_host_matches_windows) @test(sake::guests d3dreflectbad::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, (Va, DataLength, Va, Va)) -> Result<Reply, End>)]
fn d3d_reflect(ctx: &mut Ctx<'_, '_, D3dcompiler>, (data, size, iid, out): (Va, DataLength, Va, Va)) -> Result<Reply, End> {
    let container = match open(ctx, data, size.0)? {
        Ok(container) => container,
        Err(reply) => return Ok(reply),
    };
    let wanted = match ctx.read_or_raise::<[u8; 16]>(iid)? {
        Ok(wanted) => wanted,
        Err(reply) => return Ok(reply),
    };
    let Some(twelve) = made_by(&wanted) else { return Ok(Reply::Return(E_INVALIDARG)) };
    let read = match Reflection::read(&container) {
        Ok(read) => read,
        Err(Unread::Missing) => return Ok(Reply::Return(E_INVALIDARG)),
        Err(Unread::Broken) => return Err(unsupported("D3DReflect", D3dcompilerCase::BrokenReflection)),
    };
    if out.get() == 0 {
        return Ok(Reply::Return(E_FAIL));
    }
    let block = ctx.heap_alloc(size.0)?.ok_or(End::Limit(kome::Resource::BackingBytes))?;
    if let Err(reply) = ctx.write_or_raise(Va::new(block), &container.bytes)? {
        return Ok(reply);
    }
    let this = ctx.com_object(&vtables::ID3D11SHADERREFLECTION)?;
    let owned = Owned::create(ctx, this, read.resources.as_ref())?;
    let reflections = &mut ctx.dll_mut().reflections;
    reflections.counted.counted_insert(this, block);
    reflections.held.insert(this, Held { block, read, owned, twelve });
    Ok(match ctx.write_or_raise(out, &this.to_le_bytes())? {
        Ok(()) => Reply::Return(S_OK),
        Err(reply) => reply,
    })
}

/// ID3D11ShaderReflection::QueryInterface。
///
/// # 契約
/// - 拒む: 反映でないポインタなら `End`。出力先に書けないか IID を読めなければ access violation
/// - 後: NULL の出力先は E_FAIL。IUnknown と 11 と 12 の反映の IID は参照を一つ増やし、同じポインタを書いて S_OK。他は NULL を書いて E_NOINTERFACE。最後のエラーは変えない @test(sake::guests d3dreflectbad::the_default_host_matches_windows) @test(sake::guests d3dreflectkin::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn reflection_query_interface(ctx: &mut Ctx<'_, '_, D3dcompiler>, (this, iid, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    held(ctx, "ID3D11ShaderReflection::QueryInterface", this.0)?;
    if out.get() == 0 {
        return Ok(Reply::Return(E_FAIL));
    }
    let wanted = match ctx.read_or_raise::<[u8; 16]>(iid)? {
        Ok(wanted) => wanted,
        Err(reply) => return Ok(reply),
    };
    let known = answers(&wanted);
    if let Err(reply) = ctx.write_or_raise(out, &(if known { this.0 } else { 0 }).to_le_bytes())? {
        return Ok(reply);
    }
    if !known {
        return Ok(Reply::Return(E_NOINTERFACE));
    }
    ctx.dll_mut().reflections.counted.counted_add(this.0)?;
    Ok(Reply::Return(S_OK))
}

/// ID3D11ShaderReflection::AddRef。
///
/// # 契約
/// - 拒む: 反映でないポインタなら `End`。数があふれれば `Limit`
/// - 後: 参照を一つ増やし、増やした後の数。最後のエラーは変えない @test(sake::guests d3dreflect::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn reflection_add_ref(ctx: &mut Ctx<'_, '_, D3dcompiler>, (this,): (ComObject,)) -> Result<Reply, End> {
    held(ctx, "ID3D11ShaderReflection::AddRef", this.0)?;
    Ok(Reply::Return(ctx.dll_mut().reflections.counted.counted_add(this.0)?))
}

/// ID3D11ShaderReflection::Release。
///
/// # 契約
/// - 拒む: 反映でないポインタなら `End`
/// - 後: 参照を一つ減らした残り。0 なら入れ物の写しと、定数バッファ・変数・型のオブジェクトも消す。最後のエラーは変えない @test(sake::guests d3dreflect::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn reflection_release(ctx: &mut Ctx<'_, '_, D3dcompiler>, (this,): (ComObject,)) -> Result<Reply, End> {
    held(ctx, "ID3D11ShaderReflection::Release", this.0)?;
    let (left, last) = ctx.dll_mut().reflections.counted.counted_release(this.0)?;
    if let Some(block) = last {
        let gone = ctx.dll_mut().reflections.held.remove(&this.0).ok_or(state("離した反映の中身"))?;
        gone.owned.destroy(ctx)?;
        ctx.heap_return(block, "ID3DBlob の中身のブロック")?;
        ctx.free_com_object(this.0)?;
    }
    Ok(Reply::Return(left))
}

/// 語 `words` を `out` へ書いて S_OK を返す。
///
/// # 契約
/// - 拒む: 止める失敗なら `End`
/// - 後: 小さい桁からの語と S_OK。書けなければ access violation の答え @test(sake::guests d3dreflect::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, Va, &[u32]) -> Result<Reply, End>)]
pub(crate) fn describe(ctx: &mut Ctx<'_, '_, D3dcompiler>, out: Va, words: &[u32]) -> Result<Reply, End> {
    let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
    Ok(match ctx.write_or_raise(out, &bytes)? {
        Ok(()) => Reply::Return(S_OK),
        Err(reply) => reply,
    })
}

/// 統計の数を答える方法を作る。
macro_rules! count {
    ($name:ident, $method:literal, $at:literal, $what:literal) => {
        #[doc = concat!("ID3D11ShaderReflection::", $method, " — ", $what, "。")]
        /// # 契約
        /// - 拒む: 反映でないポインタなら `End`
        /// - 後: 統計の区画の数 (区画が無ければ 0) @test(sake::guests d3dreflect::the_default_host_matches_windows) @test(sake::guests d3dreflectedge::the_default_host_matches_windows)
        #[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, (ComObject,)) -> Result<Reply, End>)]
        pub(super) fn $name(ctx: &mut Ctx<'_, '_, D3dcompiler>, (this,): (ComObject,)) -> Result<Reply, End> {
            let counts = held(ctx, concat!("ID3D11ShaderReflection::", $method), this.0)?.read.statistics.counts();
            Ok(Reply::Return(counts[$at]))
        }
    };
}

count!(get_mov_instruction_count, "GetMovInstructionCount", 0, "値を移す命令の数");
count!(get_movc_instruction_count, "GetMovcInstructionCount", 1, "選んで移す命令の数");
count!(get_conversion_instruction_count, "GetConversionInstructionCount", 2, "型を変える命令の数");
count!(get_bitwise_instruction_count, "GetBitwiseInstructionCount", 3, "ビットの命令の数");
count!(get_gs_input_primitive, "GetGSInputPrimitive", 4, "ジオメトリシェーダーの入力の形");
count!(is_sample_frequency_shader, "IsSampleFrequencyShader", 5, "標本ごとに走るか");
