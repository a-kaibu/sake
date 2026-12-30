//! 根の署名を読み戻す物と、その方法。

use sake_save::Save;
use sake_winapi::args::{ComObject, DataLength, Revision};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, Operation, Step, refuse_fault};

use super::{E_FAIL, E_INVALIDARG, Made, NewObject, S_OK, State, Wanted, publish, put, unmakeable};
use crate::cases::D3d12Case;
use crate::object::{Body, Described, Edition, Kind, Runtime};
use crate::root::desc::{VERSION_LEN, laid};
use crate::root::rts0::{Unread, decode};
use crate::root::{self, Layout, Root, Version};

/// 置く記述の大きさが 32 ビットに収まらない。
const FULL: Halt = Halt::Exhausted(kome::Resource::BackingBytes);

/// 区画とブロックを作った後の続き。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Reading {
    /// 塊の版。
    own: Version,
    /// 読んだ記述。
    root: Root<root::Body>,
    /// ブロックの中の並べ方。
    layout: Layout,
    /// 渡すポインタ。
    wanted: Wanted,
}

/// 記述 `root` の三つの版の並べ方。
fn layout(root: &Root<root::Body>) -> Option<Layout> {
    let mut sizes = [0; 3];
    for (size, version) in sizes.iter_mut().zip(Version::ALL) {
        *size = laid(root, version, 0)?.len();
    }
    Layout::of(sizes)
}

/// 塊を読む読み手を作る。`VERSIONED` なら版を選べる形。
pub struct CreateReader<const VERSIONED: bool>;

impl<const VERSIONED: bool> CreateReader<VERSIONED> {
    /// 作る読み手の形。
    const EDITION: Edition = if VERSIONED { Edition::Versioned } else { Edition::Plain };
}

/// D3D12CreateRootSignatureDeserializer。
pub type CreateRootSignatureDeserializer = CreateReader<false>;
/// D3D12CreateVersionedRootSignatureDeserializer。
pub type CreateVersionedRootSignatureDeserializer = CreateReader<true>;

impl<const VERSIONED: bool> Operation for CreateReader<VERSIONED> {
    type Args = (Va, DataLength, Va, Va);
    type State<'a> = State<'a>;
    type Ask = NewObject;
    type Next = Reading;

    /// # 契約
    /// - 拒む: 読めない塊、[`D3d12Case::ParametersOutside`] の塊なら止まる
    /// - 後: NULL の出力先は E_INVALIDARG。読めない並びの塊は NULL と E_INVALIDARG。答えない IID は NULL と E_NOINTERFACE @test(sake::guests d3d12back::the_default_host_matches_windows)
    fn start(mut state: State<'_>, (data, size, iid, out): Self::Args) -> Result<Step<NewObject, Reading>, Halt> {
        if out.get() == 0 {
            return Ok(Step::Done(Answer::new(E_INVALIDARG)));
        }
        let container = if data.get() == 0 { Vec::new() } else { refuse_fault(state.guest.read_vec(data, sake_num::host_len(size.0)), D3d12Case::UnreadableContainer)? };
        let (own, root) = match decode(&container, data.get()) {
            Ok(read) => read,
            Err(Unread::Refused) => {
                put(&mut state.guest, out, 0)?;
                return Ok(Step::Done(Answer::new(E_INVALIDARG)));
            }
            Err(Unread::Outside) => return Err(Halt::Refused(D3d12Case::ParametersOutside.into())),
        };
        let wanted = Wanted { iid: state.guest.read(iid)?, out };
        let kind = Kind::Reader(Self::EDITION);
        if let Some(refused) = unmakeable(&mut state.guest, kind, wanted)? {
            return Ok(Step::Done(Answer::new(refused)));
        }
        let layout = layout(&root).ok_or(FULL)?;
        Ok(Step::Ask(NewObject { kind, block: layout.len }, Reading { own, root, layout, wanted }))
    }

    /// # 契約
    /// - 後: 三つの版の D3D12_VERSIONED_ROOT_SIGNATURE_DESC をブロックに並べて持つ、参照 1 の読み手 @test(sake::guests d3d12back::the_default_host_matches_windows)
    fn resume(mut state: State<'_>, Reading { own, root, layout, wanted }: Reading, Made { faces, block }: Made) -> Result<Step<NewObject, Reading>, Halt> {
        let at = layout.placed(block).ok_or(FULL)?;
        for (place, version) in at.into_iter().zip(Version::ALL) {
            state.guest.write(Va::new(place), &laid(&root, version, place).ok_or(FULL)?)?;
        }
        publish(&mut state, faces, Body::Reader(Self::EDITION, Described { own, block, at }), wanted).map(Step::Done)
    }
}

/// ID3D12RootSignatureDeserializer::GetRootSignatureDesc。
///
/// # 契約
/// - 後: 版 1.0 に直した D3D12_ROOT_SIGNATURE_DESC の番地 (呼ぶ度に同じ) @test(sake::guests d3d12back::the_default_host_matches_windows)
///
/// # Errors
/// 生きている読み手のポインタでない。
pub fn get_root_signature_desc(runtime: &mut Runtime, (this,): (ComObject,)) -> Result<Answer, Halt> {
    let described = runtime.as_reader(this.0)?;
    Ok(Answer::new(described.place(Version::V10).wrapping_add(VERSION_LEN)))
}

/// ID3D12VersionedRootSignatureDeserializer::GetRootSignatureDescAtVersion。
///
/// # 契約
/// - 後: 頼まれた版の D3D12_VERSIONED_ROOT_SIGNATURE_DESC の番地 (呼ぶ度に同じ) と S_OK。知らない版は出力先に触れず E_FAIL @test(sake::guests d3d12back::the_default_host_matches_windows)
///
/// # Errors
/// 生きている読み手のポインタでない。出力先に書けない。
pub fn get_root_signature_desc_at_version(mut state: State<'_>, (this, number, out): (ComObject, Revision, Va)) -> Result<Answer, Halt> {
    let described = state.runtime.as_reader(this.0)?;
    let Some(version) = Version::of(number.0) else { return Ok(Answer::new(E_FAIL)) };
    put(&mut state.guest, out, described.place(version))?;
    Ok(Answer::new(S_OK))
}

/// ID3D12VersionedRootSignatureDeserializer::GetUnconvertedRootSignatureDesc。
///
/// # 契約
/// - 後: 塊の版の D3D12_VERSIONED_ROOT_SIGNATURE_DESC の番地 @test(sake::guests d3d12back::the_default_host_matches_windows)
///
/// # Errors
/// 生きている読み手のポインタでない。
pub fn get_unconverted_root_signature_desc(runtime: &mut Runtime, (this,): (ComObject,)) -> Result<Answer, Halt> {
    let described = runtime.as_reader(this.0)?;
    Ok(Answer::new(described.place(described.own)))
}
