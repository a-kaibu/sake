//! アダプタと出力のオブジェクトを渡す方法 (EnumAdapters・EnumOutputs・GetAdapter)。

use sake_save::Save;
use sake_winapi::args::{ComObject, Index};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::{ADAPTERS, INVALID_CALL, Machine, SOFTWARE, adapter, face_of};
use crate::faces::{Face, Shape};
use crate::lives::Id;
use crate::object::Kind;
use crate::watches::Watches;
use crate::object::lookup::{self, device, missing};
use crate::object::making::{Making, Which};
use crate::object::unknown::counting::wanted_iid;

/// DXGI_ERROR_NOT_FOUND。
const NOT_FOUND: u32 = 0x887A_0002;
/// E_NOINTERFACE。
const E_NOINTERFACE: u32 = 0x8000_4002;

/// 面の番地を書く続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Handing {
    out: u32,
}

/// 一歩。
type Handed = Result<Step<Making, Handing>, Halt>;

/// 見せる相手 `which` を頼み、番地を `out` へ書く。
const fn hand(which: Which, out: Va) -> Handed {
    Ok(Step::Ask(Making { which, face: Face::Main, then: None }, Handing { out: out.get() }))
}

/// 出力先に NULL を書いて DXGI_ERROR_NOT_FOUND。
fn none(mut machine: Machine<'_>, out: Va) -> Handed {
    machine.guest.write(out, &0u32.to_le_bytes())?;
    Ok(Step::Done(Answer::new(NOT_FOUND)))
}

/// アダプタを一つ尋ねる。
fn adapters(machine: Machine<'_>, (this, index, out): (ComObject, Index, Va)) -> Handed {
    let factory = face_of(machine.objects, this)?;
    if out.get() == 0 {
        return Ok(Step::Done(Answer::new(INVALID_CALL)));
    }
    let Some(index) = usize::try_from(index.0).ok().filter(|index| *index < ADAPTERS.len()) else { return none(machine, out) };
    new_adapter(factory, index, out)
}

/// 工場 `factory` の、列挙の番号 `index` の新しいアダプタを渡す。
fn new_adapter(factory: Id, index: usize, out: Va) -> Handed {
    hand(Which::New { kind: Box::new(Kind::Adapter { index, watches: Watches::default() }), parents: vec![factory], held: Vec::new() }, out)
}

/// 出力を一つ尋ねる。
fn outputs(machine: Machine<'_>, (this, index, out): (ComObject, Index, Va)) -> Handed {
    let (id, listed) = adapter(machine.objects, this)?;
    if index.0 != 0 || !ADAPTERS.get(listed).is_some_and(|adapter| adapter.output) {
        return none(machine, out);
    }
    hand(Which::New { kind: Box::new(Kind::Output), parents: vec![id], held: Vec::new() }, out)
}

/// DXGI_ERROR_INVALID_CALL か DXGI_ERROR_NOT_FOUND で終える前に、出力先を NULL にする。
fn refused(mut machine: Machine<'_>, out: Va, code: u32) -> Handed {
    machine.guest.write(out, &0u32.to_le_bytes())?;
    Ok(Step::Done(Answer::new(code)))
}

/// 列挙の番号 `found` のアダプタを新しく作り、`wanted` の IID の面を `out` へ渡す。
fn chosen(mut machine: Machine<'_>, (factory, found): (Id, Option<usize>), wanted: Va, out: Va) -> Handed {
    let Some(index) = found else { return none(machine, out) };
    let name = wanted_iid(&mut machine.guest, wanted)?;
    if name.and_then(|name| Shape::Adapter.answer(name)).is_none() {
        return refused(machine, out, E_NOINTERFACE);
    }
    new_adapter(factory, index, out)
}

/// LUID のアダプタを尋ねる。
fn by_luid(machine: Machine<'_>, (this, low, high, wanted, out): (ComObject, LuidLow, LuidHigh, Va, Va)) -> Handed {
    let factory = face_of(machine.objects, this)?;
    if out.get() == 0 {
        return Ok(Step::Done(Answer::new(INVALID_CALL)));
    }
    let bytes = (u64::from(high.0) << 32 | u64::from(low.0)).to_le_bytes();
    let found = ADAPTERS.iter().position(|adapter| adapter.which.luid().bytes() == bytes);
    chosen(machine, (factory, found), wanted, out)
}

/// ソフトウェアの描画器のアダプタを尋ねる。
fn warp(machine: Machine<'_>, (this, wanted, out): (ComObject, Va, Va)) -> Handed {
    let factory = face_of(machine.objects, this)?;
    if out.get() == 0 {
        return Ok(Step::Done(Answer::new(INVALID_CALL)));
    }
    chosen(machine, (factory, Some(SOFTWARE)), wanted, out)
}

/// 好みの順のアダプタを尋ねる。順はどの好みでも列挙の順。
fn by_preference(machine: Machine<'_>, (this, index, _, wanted, out): (ComObject, Index, GpuPreference, Va, Va)) -> Handed {
    let factory = face_of(machine.objects, this)?;
    if out.get() == 0 {
        return Ok(Step::Done(Answer::new(INVALID_CALL)));
    }
    let found = usize::try_from(index.0).ok().filter(|index| *index < ADAPTERS.len());
    chosen(machine, (factory, found), wanted, out)
}

/// 装置を作ったアダプタを尋ねる。
fn owner(machine: Machine<'_>, (this, out): (ComObject, Va)) -> Handed {
    let (found, _) = device(machine.objects, this.0)?;
    let parent = lookup::object_of(machine.objects, found)?.parents().first().copied().ok_or_else(|| missing("装置の持ち主がアダプタでない"))?;
    hand(Which::Known(parent), out)
}

/// アダプタか出力を渡す方法の操作。
macro_rules! handing {
    ($($(#[$doc:meta])* $name:ident($args:ty) = $body:ident;)*) => {$(
        $(#[$doc])*
        pub struct $name;

        impl Operation for $name {
            type Args = $args;
            type State<'a> = Machine<'a>;
            type Ask = Making;
            type Next = Handing;

            fn start(machine: Machine<'_>, args: Self::Args) -> Handed {
                $body(machine, args)
            }

            fn resume(mut machine: Machine<'_>, next: Handing, address: u32) -> Handed {
                machine.guest.write(Va::new(next.out), &address.to_le_bytes())?;
                Ok(Step::Done(Answer::new(0)))
            }
        }
    )*};
}

sake_winapi::word_args!(u32, |raw| raw;
    /// LUID の下の語。
    LuidLow,
    /// LUID の上の語。
    LuidHigh,
    /// DXGI_GPU_PREFERENCE。
    GpuPreference,
);
sake_winapi::portable_low!(LuidLow, LuidHigh, GpuPreference);

handing! {
    /// IDXGIFactory4::EnumAdapterByLuid。
    ///
    /// # 契約
    /// - 拒む: 工場でない、読めない IID、書けない出力先
    /// - 後: 出力先が NULL なら DXGI_ERROR_INVALID_CALL。無い LUID は NULL を書いて DXGI_ERROR_NOT_FOUND、アダプタの答えない IID は NULL を書いて E_NOINTERFACE。他は新しいアダプタを渡して S_OK @test(sake_d3d11_core::object::machine::tests::an_adapter_is_found_by_its_luid) @test(sake::guests dxgilater::the_default_host_matches_windows)
    EnumAdapterByLuid((ComObject, LuidLow, LuidHigh, Va, Va)) = by_luid;
    /// IDXGIFactory4::EnumWarpAdapter。
    ///
    /// # 契約
    /// - 拒む: 工場でない、読めない IID、書けない出力先
    /// - 後: ソフトウェアの描画器のアダプタを渡して S_OK。出力先と IID の扱いは [`EnumAdapterByLuid`] と同じ @test(sake::guests dxgilater::the_default_host_matches_windows)
    EnumWarpAdapter((ComObject, Va, Va)) = warp;
    /// IDXGIFactory6::EnumAdapterByGpuPreference。
    ///
    /// # 契約
    /// - 拒む: 工場でない、読めない IID、書けない出力先
    /// - 後: どの好みでも列挙の順のアダプタを渡して S_OK、無い番号は NULL を書いて DXGI_ERROR_NOT_FOUND @test(sake::guests dxgilater::the_default_host_matches_windows)
    EnumAdapterByGpuPreference((ComObject, Index, GpuPreference, Va, Va)) = by_preference;
    /// IDXGIFactory::EnumAdapters と IDXGIFactory1::EnumAdapters1 (仮想関数の表はどちらも同じ面を返す)。
    ///
    /// # 契約
    /// - 拒む: 面でないか、書けない出力先
    /// - 後: 番号のアダプタがあれば、尋ねるごとに新しい、工場の参照を一つ持つオブジェクトで S_OK。終わりの番号は NULL を書いて DXGI_ERROR_NOT_FOUND。出力先が NULL なら DXGI_ERROR_INVALID_CALL @test(sake_d3d11_core::object::machine::tests::adapters_are_handed_out_in_order) @test(sake::guests dxgifirst::the_default_host_matches_windows)
    EnumAdapters((ComObject, Index, Va)) = adapters;
    /// IDXGIAdapter::EnumOutputs。
    ///
    /// # 契約
    /// - 拒む: アダプタでないか、書けない出力先
    /// - 後: 画面の出力のあるアダプタの 0 番は、アダプタの参照を一つ持つ新しい出力で S_OK。他は NULL を書いて DXGI_ERROR_NOT_FOUND @test(sake_d3d11_core::object::machine::tests::adapters_are_handed_out_in_order) @test(sake::guests dxgifirst::the_default_host_matches_windows)
    EnumOutputs((ComObject, Index, Va)) = outputs;
    /// IDXGIDevice::GetAdapter。
    ///
    /// # 契約
    /// - 拒む: 装置の面でないか、書けない出力先
    /// - 後: アダプタの主な面を書き、参照を一つ増やして S_OK @test(sake_d3d11_core::object::machine::tests::adapters_are_handed_out_in_order) @test(sake::guests d3d11swap::the_default_host_matches_windows)
    GetAdapter((ComObject, Va)) = owner;
}
