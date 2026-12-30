//! 根の署名の直列化。

use sake_save::Save;
use sake_shader::dxbc::assemble;
use sake_winapi::args::Revision;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step, refuse_fault};

use super::{E_INVALIDARG, S_OK, put};
use crate::cases::D3d12Case;
use crate::root::desc::{self, Head, PARAMETER_LEN, VERSION_LEN};
use crate::root::verify::{Warning, verify};
use crate::root::{Asked, Body, Elements, Parameter, Root, Version, rts0};

/// この中身の、参照 1 の ID3DBlob を作り、そのポインタを返す頼み。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewBlob(pub Vec<u8>);

impl Ask for NewBlob {
    type Reply = u32;
}

/// 知らせの文の出力先と、終わりに返す値。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Report {
    /// 知らせの文の出力先 (NULL なら書かない)。
    errors: Va,
    /// 返す値。
    result: u32,
}

/// ID3DBlob を作った後の続き。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Writing {
    /// 塊を `out` へ渡してから、知らせの文を渡す。
    Container {
        /// 塊の出力先。
        out: Va,
        /// 知らせの文。
        said: Option<String>,
        /// 知らせの文の渡し方。
        report: Report,
    },
    /// 知らせの文を渡して終わる。
    Text(Report),
}

/// 一手の結果。
type Moved = Result<Step<NewBlob, Writing>, Halt>;

/// 直列化の結果。
#[derive(Debug, PartialEq, Eq)]
enum Serialized {
    /// 塊と、成功しても渡す知らせの文。
    Made(Vec<u8>, Option<&'static str>),
    /// 知らせの文のある失敗 (検査)。
    Refused(String),
    /// 知らせの文の無い失敗 (1.2 の形に直せない)。
    Unconverted,
}

/// 番地 `at` の並びのバイト。0 個なら番地に触れない。
fn array(guest: &mut Guest<'_>, at: u32, elements: Elements) -> Result<Vec<u8>, Halt> {
    let len = elements.bytes().ok_or(Halt::Refused(D3d12Case::UnreadableDescription.into()))?;
    refuse_fault(guest.read_vec(Va::new(at), sake_num::host_len(len)), D3d12Case::UnreadableDescription)
}

/// 番地 `at` の、版 `version` の D3D12_ROOT_SIGNATURE_DESC。1.2 の形に直した、検査の前の記述。
fn read_root(guest: &mut Guest<'_>, at: Va, version: Version) -> Result<Root<Asked>, Halt> {
    let [count, parameter_at, sampler_count, sampler_at, flags] = desc::words(&array(guest, at.get(), Elements { count: 1, each: PARAMETER_LEN })?);
    let mut parameters = Vec::new();
    for row in array(guest, parameter_at, Elements { count, each: PARAMETER_LEN })?.chunks_exact(sake_num::host_len(PARAMETER_LEN)) {
        let (visibility, head) = desc::head(desc::words(row), version);
        let body = match head {
            Head::Table { count, at } => Ok(Body::Table(desc::ranges(&array(guest, at, Elements { count, each: version.range_len() })?, version))),
            Head::Whole(body) => body,
        };
        parameters.push(Parameter { visibility, body });
    }
    let samplers = desc::samplers(&array(guest, sampler_at, Elements { count: sampler_count, each: version.sampler_len() })?, version);
    Ok(Root { parameters, samplers, flags })
}

/// 記述 `root` を版 `version` の塊にする。
///
/// # 契約
/// - 後: 1.1 までの版は、知らない種類のパラメーターがあれば検査の前に知らせの文無しで失敗する。検査の失敗は知らせの文 @test(sake::guests d3d12root::the_default_host_matches_windows)
fn serialized(root: Root<Asked>, version: Version) -> Result<Serialized, Halt> {
    const FULL: Halt = Halt::Exhausted(kome::Resource::BackingBytes);
    if !version.sampler_flagged() && root.parameters.iter().any(|parameter| parameter.body.is_err()) {
        return Ok(Serialized::Unconverted);
    }
    let verified = match verify(root) {
        Ok(verified) => verified,
        Err(fault) => return Ok(Serialized::Refused(fault.text())),
    };
    let part = rts0::encode(&verified, version).ok_or(FULL)?;
    let container = assemble(&[(rts0::TAG, &part)]).ok_or(FULL)?;
    Ok(Serialized::Made(container, verified.warning().map(Warning::text)))
}

/// 知らせの文 `said` を渡す。無ければ NULL を書き、出力先が NULL なら書かない。
fn tell(guest: &mut Guest<'_>, said: Option<String>, report: Report) -> Moved {
    if report.errors.get() != 0 {
        if let Some(text) = said {
            let mut bytes = text.into_bytes();
            bytes.push(0);
            return Ok(Step::Ask(NewBlob(bytes), Writing::Text(report)));
        }
        put(guest, report.errors, 0)?;
    }
    Ok(Step::Done(Answer::new(report.result)))
}

/// 塊と知らせの文の出力先。
#[derive(Clone, Copy)]
struct Outs {
    /// 塊。NULL でない。
    out: Va,
    /// 知らせの文。
    errors: Va,
}

/// 直列化の結果 `made` を渡す。`clears` なら失敗のとき塊の出力先に NULL を書く。
fn deliver(guest: &mut Guest<'_>, made: Serialized, clears: bool, Outs { out, errors }: Outs) -> Moved {
    let said = match made {
        Serialized::Made(container, warning) => {
            let report = Report { errors, result: S_OK };
            return Ok(Step::Ask(NewBlob(container), Writing::Container { out, said: warning.map(String::from), report }));
        }
        Serialized::Refused(text) => Some(text),
        Serialized::Unconverted => None,
    };
    if clears {
        put(guest, out, 0)?;
    }
    tell(guest, said, Report { errors, result: E_INVALIDARG })
}

/// 作った ID3DBlob `blob` を出力先へ書く。
fn written(mut guest: Guest<'_>, writing: Writing, blob: u32) -> Moved {
    match writing {
        Writing::Container { out, said, report } => {
            put(&mut guest, out, blob)?;
            tell(&mut guest, said, report)
        }
        Writing::Text(Report { errors, result }) => {
            put(&mut guest, errors, blob)?;
            Ok(Step::Done(Answer::new(result)))
        }
    }
}

/// D3D12SerializeRootSignature — 版 1.0 の記述を塊にする。
pub struct SerializeRootSignature;

impl Operation for SerializeRootSignature {
    type Args = (Va, Revision, Va, Va);
    type State<'a> = Guest<'a>;
    type Ask = NewBlob;
    type Next = Writing;

    /// # 契約
    /// - 後: 記述か塊の出力先が NULL なら何にも触れず E_INVALIDARG。版が 1 でないときと検査の失敗は、塊の出力先に触れず知らせの文と E_INVALIDARG @test(sake::guests d3d12root::the_default_host_matches_windows)
    fn start(mut guest: Guest<'_>, (desc, number, out, errors): Self::Args) -> Moved {
        if desc.get() == 0 || out.get() == 0 {
            return Ok(Step::Done(Answer::new(E_INVALIDARG)));
        }
        let made = if number.0 == Version::V10.number() {
            serialized(read_root(&mut guest, desc, Version::V10)?, Version::V10)?
        } else {
            Serialized::Refused(format!("D3DSerializeRootSignature: unsupported root signature version ({})\n", number.0))
        };
        deliver(&mut guest, made, false, Outs { out, errors })
    }

    fn resume(guest: Guest<'_>, writing: Writing, blob: u32) -> Moved {
        written(guest, writing, blob)
    }
}

/// D3D12SerializeVersionedRootSignature — 版の付いた記述を、その版の塊にする。
pub struct SerializeVersionedRootSignature;

impl Operation for SerializeVersionedRootSignature {
    type Args = (Va, Va, Va);
    type State<'a> = Guest<'a>;
    type Ask = NewBlob;
    type Next = Writing;

    /// # 契約
    /// - 後: 記述か塊の出力先が NULL なら何にも触れず E_INVALIDARG。失敗は塊の出力先に NULL を書き、知らない版は知らせの文の出力先にも NULL を書く @test(sake::guests d3d12root::the_default_host_matches_windows)
    fn start(mut guest: Guest<'_>, (desc, out, errors): Self::Args) -> Moved {
        if desc.get() == 0 || out.get() == 0 {
            return Ok(Step::Done(Answer::new(E_INVALIDARG)));
        }
        let [number] = desc::words(&array(&mut guest, desc.get(), Elements { count: 1, each: VERSION_LEN })?);
        let made = match Version::of(number) {
            Some(version) => serialized(read_root(&mut guest, desc.wrapping_add(VERSION_LEN), version)?, version)?,
            None => Serialized::Unconverted,
        };
        deliver(&mut guest, made, true, Outs { out, errors })
    }

    fn resume(guest: Guest<'_>, writing: Writing, blob: u32) -> Moved {
        written(guest, writing, blob)
    }
}
