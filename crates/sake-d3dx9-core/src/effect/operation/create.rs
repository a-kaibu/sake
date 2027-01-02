//! D3DXCreateEffect (guest/d3dxfx.golden)。

use sake_ordered::BTreeMap;
use sake_winapi::args::{ComObject, DataLength, Flags};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Operation, Step};

use super::{Created, EffectCase, Next, Request, Screen, Stepped, clone, refused, resumed, run, script};
use crate::effect::parse::{self, Refusal};
use crate::effect::{Effect, image, written};
use crate::sprite::operation::{Answered, INVALIDCALL};

/// D3DXFX_NOT_CLONEABLE。
const NOT_CLONEABLE: u32 = 1 << 11;

/// D3DXCreateEffect。
pub struct Create;

impl Operation for Create {
    type Args = (ComObject, Va, DataLength, Va, Va, Flags, Va, Va, Va);
    type State<'a> = Screen<'a>;
    type Ask = Request;
    type Next = Next;

    fn start(mut screen: Screen<'_>, (device, data, DataLength(length), defines, include, Flags(flags), pool, out, errors): Self::Args) -> Stepped {
        if device.0 == 0 || data.get() == 0 || length == 0 {
            return Ok(Step::Done(Answer::new(INVALIDCALL)));
        }
        let cloning = match flags {
            0 => Some(clone::Cloning::Allowed),
            NOT_CLONEABLE => Some(clone::Cloning::Forbidden),
            _ => None,
        };
        let Some(cloning) = cloning else { return Err(refused(EffectCase::CreateArguments)) };
        if defines.get() != 0 || include.get() != 0 || pool.get() != 0 || out.get() == 0 {
            return Err(refused(EffectCase::CreateArguments));
        }
        screen.guest.write(out, &[0; 4])?;
        if errors.get() != 0 {
            screen.guest.write(errors, &[0; 4])?;
        }
        let mut bytes = vec![0; sake_num::host_len(length)];
        screen.guest.read_into(data, &mut bytes)?;
        let table = parse::parse(&bytes).map_err(|refusal| {
            refused(match refusal {
                Refusal::Source => EffectCase::SourceText,
                Refusal::Broken => EffectCase::BrokenEffect,
            })
        })?;
        let (block, offsets) = image::build(&table).ok_or(refused(EffectCase::BrokenEffect))?;
        let handles = table.items().ok_or(refused(EffectCase::BrokenEffect))?;
        let script = script::created(&table.creation).ok_or(refused(EffectCase::BrokenEffect))?;
        let created = vec![0; table.shaders.len()];
        let effect = Effect { overwritten: sake_ordered::BTreeSet::new(), table, block: 0, image: offsets, handles: 0, device: device.0, references: 1, validation: None, probe: None, declared: None, coverage: BTreeMap::new(), cloning, blocks: BTreeMap::new(), created, script, values: written::Values::default(), technique: 0, copies: BTreeMap::new(), run: run::Run::default(), parameter_blocks: Vec::new(), manager: 0 };
        let created = Created { effect, block, handles, inherited: Vec::new() };
        Ok(Step::Ask(Request::Create(Box::new(created)), Next { effect: 0, publish: out.get(), answer: 0, made: None }))
    }

    fn resume(screen: Screen<'_>, next: Next, reply: Answered) -> Stepped {
        resumed(screen, next, &reply)
    }
}
