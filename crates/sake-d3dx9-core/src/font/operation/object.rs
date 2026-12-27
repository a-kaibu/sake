//! ID3DXFont の方法。

use sake_winapi::args::ComObject;
use sake_winapi::guest::Va;
use sake_winapi::step::{Halt, Step};

use super::{FontCase, draw, Function, Next, Request, Screen, Stepped, done};
use crate::sprite::operation::{INVALIDCALL, Method};
use crate::unknown::{self, E_NOINTERFACE};

/// IID_ID3DXFont {D79DBB70-5F21-4D36-BBC2-FF525C213CDC}。
const IID_FONT: [u32; 4] = [0xD79D_BB70, 0x4D36_5F21, 0x52FF_C2BB, 0xDC3C_215C];
/// IUnknown の AddRef の欄。
const ADD_REF: u32 = 1;

/// ID3DXFont::QueryInterface。
pub struct QueryInterface;

impl Function for QueryInterface {
    type Args = (ComObject, Va, Va);

    fn begin(screen: &mut Screen<'_>, (this, iid, out): Self::Args) -> Stepped {
        screen.font(this.0)?;
        if !unknown::wants(&mut screen.guest, iid, IID_FONT)? {
            screen.guest.write(out, &[0; 4])?;
            return done(E_NOINTERFACE);
        }
        screen.guest.write(out, &this.0.to_le_bytes())?;
        let font = screen.font(this.0)?;
        font.references = font.references.saturating_add(1);
        done(0)
    }
}

/// ID3DXFont::AddRef。
pub struct AddRef;

impl Function for AddRef {
    type Args = (ComObject,);

    fn begin(screen: &mut Screen<'_>, (this,): Self::Args) -> Stepped {
        let font = screen.font(this.0)?;
        font.references = font.references.saturating_add(1);
        done(font.references)
    }
}

/// ID3DXFont::Release。
pub struct Release;

impl Function for Release {
    type Args = (ComObject,);

    fn begin(screen: &mut Screen<'_>, (this,): Self::Args) -> Stepped {
        let font = screen.font(this.0)?;
        font.references = font.references.saturating_sub(1);
        let left = font.references;
        if left != 0 {
            return done(left);
        }
        let font = screen.fonts.each.remove(&this.0).ok_or(Halt::Refused(FontCase::NotFont.into()))?;
        let textures = font.atlas.textures.iter().rev().copied().collect();
        let released_sprite = font.sprite;
        Ok(Step::Ask(Request::Close { object: this.0, font: Box::new(font) }, Next::Released { textures, sprite: released_sprite }))
    }
}

/// ID3DXFont::GetDevice。
pub struct GetDevice;

impl Function for GetDevice {
    type Args = (ComObject, Va);

    fn begin(screen: &mut Screen<'_>, (this, out): Self::Args) -> Stepped {
        let device = screen.font(this.0)?.device;
        if out.get() == 0 {
            return done(INVALIDCALL);
        }
        let method = Method { object: device, slot: ADD_REF, args: Vec::new(), frees: None };
        Ok(Step::Ask(Request::Call(method), Next::GiveDevice { device, out: out.get() }))
    }
}

/// ID3DXFont::GetDescW。
pub struct GetDescW;

impl Function for GetDescW {
    type Args = (ComObject, Va);

    fn begin(screen: &mut Screen<'_>, (this, out): Self::Args) -> Stepped {
        let bytes = screen.font(this.0)?.desc.wide_bytes();
        if out.get() == 0 {
            return done(INVALIDCALL);
        }
        screen.guest.write(out, &bytes)?;
        done(0)
    }
}

/// ID3DXFont::GetDescA。
pub struct GetDescA;

impl Function for GetDescA {
    type Args = (ComObject, Va);

    fn begin(screen: &mut Screen<'_>, (this, out): Self::Args) -> Stepped {
        let page = screen.page;
        let desc = screen.font(this.0)?.desc;
        if out.get() == 0 {
            return done(INVALIDCALL);
        }
        let bytes = desc.ansi_bytes(page).ok_or(Halt::Refused(FontCase::UnreadableName.into()))?;
        screen.guest.write(out, &bytes)?;
        done(0)
    }
}

/// 寸法を聞く。
fn metrics(screen: &mut Screen<'_>, (this, out): (ComObject, Va), ansi: bool) -> Stepped {
    let font = screen.font(this.0)?.clone();
    Ok(Step::Ask(Request::Metrics { font: Box::new(font), ansi }, Next::Metrics { out: out.get() }))
}

/// ID3DXFont::GetTextMetricsW。
pub struct GetTextMetricsW;

impl Function for GetTextMetricsW {
    type Args = (ComObject, Va);

    fn begin(screen: &mut Screen<'_>, args: Self::Args) -> Stepped {
        metrics(screen, args, false)
    }
}

/// ID3DXFont::GetTextMetricsA。
pub struct GetTextMetricsA;

impl Function for GetTextMetricsA {
    type Args = (ComObject, Va);

    fn begin(screen: &mut Screen<'_>, args: Self::Args) -> Stepped {
        metrics(screen, args, true)
    }
}

/// ID3DXFont::GetDC。
pub struct GetDc;

impl Function for GetDc {
    type Args = (ComObject,);

    fn begin(screen: &mut Screen<'_>, (this,): Self::Args) -> Stepped {
        done(screen.font(this.0)?.dc)
    }
}

/// ID3DXFont::OnLostDevice。自分のスプライトがあれば伝える。
pub struct OnLostDevice;

impl Function for OnLostDevice {
    type Args = (ComObject,);

    fn begin(screen: &mut Screen<'_>, (this,): Self::Args) -> Stepped {
        let sprite = screen.font(this.0)?.sprite;
        draw::notice(screen, sprite, draw::Notice::Lost)
    }
}

/// ID3DXFont::OnResetDevice。
pub struct OnResetDevice;

impl Function for OnResetDevice {
    type Args = (ComObject,);

    fn begin(screen: &mut Screen<'_>, (this,): Self::Args) -> Stepped {
        let sprite = screen.font(this.0)?.sprite;
        draw::notice(screen, sprite, draw::Notice::Reset)
    }
}
