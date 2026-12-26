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
const IID_ELEVEN: [u8; 16] = guid(0x8D53_6CA1, 0x0CCA, 0x4956, [0xA8, 0x37, 0x78, 0x69, 0x63, 0x75, 0x55, 0x84]);
/// IID_ID3D12ShaderReflection。
const IID_TWELVE: [u8; 16] = guid(0x5A58_797D, 0xA72C, 0x478D, [0x8B, 0xA2, 0xEF, 0xC6, 0xB0, 0xEF, 0xE8, 0x8E]);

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
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
fn held<'c>(ctx: &'c Ctx<'_, '_, D3dcompiler>, api: &'static str, this: u32) -> Result<&'c Held, End> {
    ctx.dll().reflections.held(this).ok_or(unsupported(api, D3dcompilerCase::NotReflection))
}

/// D3DReflect の IID `wanted` が頼む版。
///
/// # 契約
/// - 拒む: 二つの IID の他なら `None`
/// - 後: Direct3D 12 の IID なら真、11 の IID なら偽 @test(sake::guests d3dreflectbad::the_default_host_matches_windows) @kani(d3dcompiler_reflection_interfaces)
///
/// 篩型で絞らない: どの IID でも (比べるだけ)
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
///
/// 篩型で絞らない: どの IID でも (比べるだけ)
pub(super) fn answers(wanted: &[u8; 16]) -> bool {
    *wanted == IID_IUNKNOWN || made_by(wanted).is_some()
}

/// D3DReflect — シェーダーの入れ物を読み、その中身を答えるオブジェクトを作る。
///
/// # 契約
/// - 拒む: 区画の外を指す入れ物、作れないオブジェクトなら `End`
/// - 後: 壊れた入れ物と NULL は D3DERR_INVALIDCALL、検査和の違いは E_FAIL、知らない IID と要る区画の無い入れ物は E_INVALIDARG、NULL の出力先は E_FAIL (この順に確かめる) で、出力先は元のまま。他は参照 1 の反映と S_OK。最後のエラーは変えない @test(sake::guests d3dreflect::the_default_host_matches_windows) @test(sake::guests d3dreflectbad::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — オブジェクトを作る途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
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
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 表から外した後で区画を空ける途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, Va, &[u32]) -> Result<Reply, End>)]
pub(super) fn describe(ctx: &mut Ctx<'_, '_, D3dcompiler>, out: Va, words: &[u32]) -> Result<Reply, End> {
    let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
    Ok(match ctx.write_or_raise(out, &bytes)? {
        Ok(()) => Reply::Return(S_OK),
        Err(reply) => reply,
    })
}

/// ID3D11ShaderReflection::GetDesc。
///
/// # 契約
/// - 拒む: 反映でないポインタなら `End`
/// - 後: NULL の出力先は E_FAIL、他は D3D11_SHADER_DESC と S_OK @test(sake::guests d3dreflect::the_default_host_matches_windows) @test(sake::guests d3dreflectkin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_desc(ctx: &mut Ctx<'_, '_, D3dcompiler>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    let held = held(ctx, "ID3D11ShaderReflection::GetDesc", this.0)?;
    let words = held.read.described(held.block);
    if out.get() == 0 { Ok(Reply::Return(E_FAIL)) } else { describe(ctx, out, &words) }
}

/// 名前の引数 `text` を読む。
///
/// # 契約
/// - 拒む: 止める失敗なら `End`
/// - 後: `block` の写しより短い文字列。NULL か、それより長ければ (どの名前とも違うので) `None`、読めなければ access violation の答え @test(sake::guests d3dreflectkin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, Va) -> Result<Result<Option<Vec<u8>>, Reply>, End>)]
pub(super) fn read_label(ctx: &mut Ctx<'_, '_, D3dcompiler>, text: Va) -> Result<Result<Option<Vec<u8>>, Reply>, End> {
    /// 入れ物の中の名前の長さの上限。
    const LONGEST: usize = 1 << 20;
    if text.get() == 0 {
        return Ok(Ok(None));
    }
    abi::read_c_string(ctx.process(), ctx.env(), text, LONGEST).or_raise(ctx.at())
}

/// 並び `names` の中で名前が `label` のものの番号。
///
/// # 契約
/// - 拒む: 名前が無いか、どれとも違えば `None`
/// - 後: 大文字と小文字も同じ、最初のものの番号 @kani(d3dcompiler_reflection_names) @test(sake::guests d3dreflectkin::the_default_host_matches_windows)
///
/// 篩型で絞らない: 名前はどの値でも (比べるだけ)
pub(super) fn named<'n>(mut names: impl Iterator<Item = &'n Name>, label: Option<&Vec<u8>>) -> Option<usize> {
    let label = label?;
    names.position(|name| name.text == *label)
}

/// `this` の反映と、その中で `pick` が選ぶ、名前が `text` のものの番号。
///
/// # 契約
/// - 拒む: 反映でないポインタなら `End`
/// - 後: 反映の情報が無いか、NULL か無い名前なら `None`。名前を読めなければ access violation の答え @test(sake::guests d3dreflectkin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地も中身もゲストのもの (読んで比べるだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, &str, (u32, Va), _) -> Result<Result<Option<(&Held, usize)>, Reply>, End>)]
fn find_named<'c>(
    ctx: &'c mut Ctx<'_, '_, D3dcompiler>,
    api: &'static str,
    (this, text): (u32, Va),
    pick: impl Fn(&Resources, Option<&Vec<u8>>) -> Option<usize>,
) -> Result<Result<Option<(&'c Held, usize)>, Reply>, End> {
    let label = match read_label(ctx, text)? {
        Ok(label) => label,
        Err(reply) => return Ok(Err(reply)),
    };
    let held = held(ctx, api, this)?;
    Ok(Ok(held.read.resources.as_ref().and_then(|found| pick(found, label.as_ref())).map(|index| (held, index))))
}

/// ID3D11ShaderReflection::GetConstantBufferByIndex。
///
/// # 契約
/// - 拒む: 反映でないポインタなら `End`
/// - 後: 番号の定数バッファ。無ければ、無い定数バッファのオブジェクト @test(sake::guests d3dreflect::the_default_host_matches_windows) @test(sake::guests d3dreflectkin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 無いもののオブジェクトを作る途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, (ComObject, Index)) -> Result<Reply, End>)]
pub(super) fn get_constant_buffer_by_index(ctx: &mut Ctx<'_, '_, D3dcompiler>, (this, index): (ComObject, Index)) -> Result<Reply, End> {
    let found = held(ctx, "ID3D11ShaderReflection::GetConstantBufferByIndex", this.0)?.owned.buffer(sake::guest::host_len(index.0));
    Nothing::or(ctx, found, |nothing| nothing.buffer)
}

/// ID3D11ShaderReflection::GetConstantBufferByName。
///
/// # 契約
/// - 拒む: 反映でないポインタなら `End`。名前を読めなければ access violation
/// - 後: 名前の定数バッファ。NULL か無い名前なら、無い定数バッファのオブジェクト @test(sake::guests d3dreflect::the_default_host_matches_windows) @test(sake::guests d3dreflectkin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 無いもののオブジェクトを作る途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_constant_buffer_by_name(ctx: &mut Ctx<'_, '_, D3dcompiler>, (this, text): (ComObject, Va)) -> Result<Reply, End> {
    let found = match find_named(ctx, "ID3D11ShaderReflection::GetConstantBufferByName", (this.0, text), |found, label| named(found.buffers.iter().map(|buffer| &buffer.name), label))? {
        Ok(found) => found.and_then(|(held, index)| held.owned.buffer(index)),
        Err(reply) => return Ok(reply),
    };
    Nothing::or(ctx, found, |nothing| nothing.buffer)
}

/// 割り当て `wanted` の D3D11_SHADER_INPUT_BIND_DESC (Direct3D 12 の IID で作った反映では、空間と番号の付いた D3D12_SHADER_INPUT_BIND_DESC) を書く。
///
/// # 契約
/// - 拒む: 反映でないポインタなら `End`
/// - 後: 無い割り当てと NULL の出力先は E_INVALIDARG で何も書かず、他は S_OK @test(sake::guests d3dreflect::the_default_host_matches_windows) @test(sake::guests d3dreflectkin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, &str, u32, _, Va) -> Result<Reply, End>)]
fn describe_binding(ctx: &mut Ctx<'_, '_, D3dcompiler>, api: &'static str, this: u32, wanted: impl Fn(&[Binding]) -> Option<usize>, out: Va) -> Result<Reply, End> {
    let held = held(ctx, api, this)?;
    let bindings = held.read.resources.as_ref().map(|found| found.bindings.as_slice()).absent(Absent::Omitted, &[]);
    let (Some(binding), true) = (wanted(bindings).and_then(|index| bindings.get(index)), out.get() != 0) else { return Ok(Reply::Return(E_INVALIDARG)) };
    let mut words = vec![address(held.block, Some(binding.name.place))];
    words.extend(binding.shape);
    if held.twelve {
        words.extend(binding.space);
    }
    describe(ctx, out, &words)
}

/// ID3D11ShaderReflection::GetResourceBindingDesc。
///
/// # 契約
/// - 拒む: 反映でないポインタなら `End`
/// - 後: 番号の割り当ての [`describe_binding`] の答え @test(sake::guests d3dreflect::the_default_host_matches_windows) @test(sake::guests d3dreflectkin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, (ComObject, Index, Va)) -> Result<Reply, End>)]
pub(super) fn get_resource_binding_desc(ctx: &mut Ctx<'_, '_, D3dcompiler>, (this, index, out): (ComObject, Index, Va)) -> Result<Reply, End> {
    describe_binding(ctx, "ID3D11ShaderReflection::GetResourceBindingDesc", this.0, |_| Some(sake::guest::host_len(index.0)), out)
}

/// ID3D11ShaderReflection::GetResourceBindingDescByName。
///
/// # 契約
/// - 拒む: 反映でないポインタなら `End`。名前を読めなければ access violation
/// - 後: 名前の割り当ての [`describe_binding`] の答え。NULL か無い名前なら E_INVALIDARG @test(sake::guests d3dreflect::the_default_host_matches_windows) @test(sake::guests d3dreflectkin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn get_resource_binding_desc_by_name(ctx: &mut Ctx<'_, '_, D3dcompiler>, (this, text, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    let label = match read_label(ctx, text)? {
        Ok(label) => label,
        Err(reply) => return Ok(reply),
    };
    describe_binding(ctx, "ID3D11ShaderReflection::GetResourceBindingDescByName", this.0, |bindings| named(bindings.iter().map(|binding| &binding.name), label.as_ref()), out)
}

/// 署名の要素 `parameter` の D3D11_SIGNATURE_PARAMETER_DESC。名前は入れ物の写しの先頭 `block` からの番地。
///
/// # 契約
/// - 後: 名前・意味の番号・レジスタ・決まった意味・要素の型・二つの要素の組・流れ・精度の順の語 @test(sake::guests d3dreflect::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地はどの値でも (足すだけ)
fn parameter_words(block: u32, parameter: &Parameter) -> [u32; 8] {
    [
        address(block, Some(parameter.name.place)),
        parameter.index,
        parameter.register,
        parameter.system,
        parameter.component,
        u32::from(parameter.masks),
        parameter.stream,
        parameter.precision,
    ]
}

/// 署名 `which` (入力 0・出力 1・パッチの定数 2) の `index` 番目の要素を書く。
///
/// # 契約
/// - 拒む: 反映でないポインタなら `End`
/// - 後: 無い要素と NULL の出力先は E_INVALIDARG で何も書かず、他は D3D11_SIGNATURE_PARAMETER_DESC と S_OK @test(sake::guests d3dreflect::the_default_host_matches_windows) @test(sake::guests d3dreflectkin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, &str, usize, (ComObject, Index, Va)) -> Result<Reply, End>)]
fn describe_parameter(ctx: &mut Ctx<'_, '_, D3dcompiler>, api: &'static str, which: usize, (this, index, out): (ComObject, Index, Va)) -> Result<Reply, End> {
    let held = held(ctx, api, this.0)?;
    let found = held.read.signatures.get(which).and_then(|one| one.get(sake::guest::host_len(index.0)));
    let (Some(parameter), true) = (found, out.get() != 0) else { return Ok(Reply::Return(E_INVALIDARG)) };
    let words = parameter_words(held.block, parameter);
    describe(ctx, out, &words)
}

/// ID3D11ShaderReflection::GetInputParameterDesc。
///
/// # 契約
/// - 拒む: 反映でないポインタなら `End`
/// - 後: 入力の [`describe_parameter`] の答え @test(sake::guests d3dreflect::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, (ComObject, Index, Va)) -> Result<Reply, End>)]
pub(super) fn get_input_parameter_desc(ctx: &mut Ctx<'_, '_, D3dcompiler>, args: (ComObject, Index, Va)) -> Result<Reply, End> {
    describe_parameter(ctx, "ID3D11ShaderReflection::GetInputParameterDesc", 0, args)
}

/// ID3D11ShaderReflection::GetOutputParameterDesc。
///
/// # 契約
/// - 拒む: 反映でないポインタなら `End`
/// - 後: 出力の [`describe_parameter`] の答え @test(sake::guests d3dreflect::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, (ComObject, Index, Va)) -> Result<Reply, End>)]
pub(super) fn get_output_parameter_desc(ctx: &mut Ctx<'_, '_, D3dcompiler>, args: (ComObject, Index, Va)) -> Result<Reply, End> {
    describe_parameter(ctx, "ID3D11ShaderReflection::GetOutputParameterDesc", 1, args)
}

/// ID3D11ShaderReflection::GetPatchConstantParameterDesc。
///
/// # 契約
/// - 拒む: 反映でないポインタなら `End`
/// - 後: パッチの定数の [`describe_parameter`] の答え @test(sake::guests d3dreflect::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, (ComObject, Index, Va)) -> Result<Reply, End>)]
pub(super) fn get_patch_constant_parameter_desc(ctx: &mut Ctx<'_, '_, D3dcompiler>, args: (ComObject, Index, Va)) -> Result<Reply, End> {
    describe_parameter(ctx, "ID3D11ShaderReflection::GetPatchConstantParameterDesc", 2, args)
}

/// ID3D11ShaderReflection::GetVariableByName。
///
/// # 契約
/// - 拒む: 反映でないポインタなら `End`。名前を読めなければ access violation
/// - 後: 全ての定数バッファを順に見た、名前の変数。NULL か無い名前なら、無い変数のオブジェクト @test(sake::guests d3dreflectkin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 無いもののオブジェクトを作る途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_variable_by_name(ctx: &mut Ctx<'_, '_, D3dcompiler>, (this, text): (ComObject, Va)) -> Result<Reply, End> {
    let found = match find_named(ctx, "ID3D11ShaderReflection::GetVariableByName", (this.0, text), |found, label| named(found.variables.iter().map(|variable| &variable.name), label))? {
        Ok(found) => found.and_then(|(held, index)| held.owned.variable(index)),
        Err(reply) => return Ok(reply),
    };
    Nothing::or(ctx, found, |nothing| nothing.variable)
}

/// 統計の数を答える方法を作る。
macro_rules! count {
    ($name:ident, $method:literal, $at:literal, $what:literal) => {
        #[doc = concat!("ID3D11ShaderReflection::", $method, " — ", $what, "。")]
        ///
        /// # 契約
        /// - 拒む: 反映でないポインタなら `End`
        /// - 後: 統計の区画の数 (区画が無ければ 0) @test(sake::guests d3dreflect::the_default_host_matches_windows) @test(sake::guests d3dreflectedge::the_default_host_matches_windows)
        /// - 変える: なし
        /// - 失敗: 何も変えない
        ///
        /// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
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

/// ID3D11ShaderReflection::GetNumInterfaceSlots。
///
/// # 契約
/// - 拒む: 反映でないポインタと、反映の情報の無いシェーダー ([`D3dcompilerCase::SlotsWithoutResources`]) なら `End`
/// - 後: インターフェイスの数 (5.0 より前は 0) @test(sake::guests d3dreflect::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn get_num_interface_slots(ctx: &mut Ctx<'_, '_, D3dcompiler>, (this,): (ComObject,)) -> Result<Reply, End> {
    const NAME: &str = "ID3D11ShaderReflection::GetNumInterfaceSlots";
    let found = held(ctx, NAME, this.0)?.read.resources.as_ref().ok_or(unsupported(NAME, D3dcompilerCase::SlotsWithoutResources))?;
    Ok(Reply::Return(found.slots))
}

/// ID3D11ShaderReflection::GetMinFeatureLevel。
///
/// # 契約
/// - 拒む: 反映でないポインタなら `End`
/// - 後: NULL の出力先と、知らない版は E_INVALIDARG で何も書かない。機能レベルのある版はそれと S_OK、無い古い版は -1 と S_FALSE @test(sake::guests d3dreflect::the_default_host_matches_windows) @test(sake::guests d3dreflectedge::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_min_feature_level(ctx: &mut Ctx<'_, '_, D3dcompiler>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    let level = held(ctx, "ID3D11ShaderReflection::GetMinFeatureLevel", this.0)?.read.level;
    let (word, answer) = match level {
        _ if out.get() == 0 => return Ok(Reply::Return(E_INVALIDARG)),
        Level::Unknown => return Ok(Reply::Return(E_INVALIDARG)),
        Level::Known(level) => (level, S_OK),
        Level::Ancient => (u32::MAX, S_FALSE),
    };
    Ok(match ctx.write_or_raise(out, &word.to_le_bytes())? {
        Ok(()) => Reply::Return(answer),
        Err(reply) => reply,
    })
}

/// ID3D11ShaderReflection::GetThreadGroupSize。
///
/// # 契約
/// - 拒む: 反映でないポインタなら `End`
/// - 後: 三つの大きさの積。NULL でない出力先には、それぞれの大きさを書く (宣言の無いシェーダーでは全て 0) @test(sake::guests d3dreflect::the_default_host_matches_windows) @test(sake::guests d3dreflectkin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, (ComObject, Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn get_thread_group_size(ctx: &mut Ctx<'_, '_, D3dcompiler>, (this, x, y, z): (ComObject, Va, Va, Va)) -> Result<Reply, End> {
    let group = held(ctx, "ID3D11ShaderReflection::GetThreadGroupSize", this.0)?.read.program.group;
    for (size, out) in group.iter().zip([x, y, z]) {
        if out.get() != 0 && let Err(reply) = ctx.write_or_raise(out, &size.to_le_bytes())? {
            return Ok(reply);
        }
    }
    Ok(Reply::Return(Group { sides: group }.threads()))
}

/// ID3D11ShaderReflection::GetRequiresFlags。
///
/// # 契約
/// - 拒む: 反映でないポインタなら `End`
/// - 後: 要る機能の 64 ビットの旗 @test(sake::guests d3dreflect::the_default_host_matches_windows) @test(sake::guests d3dreflectedge::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn get_requires_flags(ctx: &mut Ctx<'_, '_, D3dcompiler>, (this,): (ComObject,)) -> Result<Reply, End> {
    Ok(Reply::Return64(u64::from(held(ctx, "ID3D11ShaderReflection::GetRequiresFlags", this.0)?.read.needs)))
}
