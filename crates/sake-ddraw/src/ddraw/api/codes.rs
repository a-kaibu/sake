//! DirectDraw の戻り値と旗の値。


pub(in crate::ddraw) const DD_OK: u32 = 0;
pub(in crate::ddraw) const E_NOTIMPL: u32 = 0x8000_4001;
/// 表示装置か表示の合成が、写すための面を作れない。
pub(in crate::ddraw) const E_OUTOFMEMORY: u32 = 0x8007_000e;
pub(in crate::ddraw) const E_INVALIDARG: u32 = 0x8007_0057;
pub(in crate::ddraw) const DDERR_INVALIDPARAMS: u32 = 0x8007_0057;
/// 参照機に無い装置の GUID。
pub(in crate::ddraw) const DDERR_INVALIDDIRECTDRAWGUID: u32 = 0x8876_0231;
pub(in crate::ddraw) const DDERR_INVALIDRECT: u32 = 0x8876_0096;
pub(in crate::ddraw) const DDERR_SURFACEBUSY: u32 = 0x8876_01AE;
pub(in crate::ddraw) const DDERR_NOCOOPERATIVELEVELSET: u32 = 0x8876_00D4;
pub(in crate::ddraw) const DDERR_NOEXCLUSIVEMODE: u32 = 0x8876_00E1;
pub(in crate::ddraw) const DDERR_PRIMARYSURFACEALREADYEXISTS: u32 = 0x8876_0234;
pub(in crate::ddraw) const DDERR_NOPALETTEATTACHED: u32 = 0x8876_023C;
pub(in crate::ddraw) const DDERR_NOTLOCKED: u32 = 0x8876_0248;
pub(in crate::ddraw) const DDERR_NOTFLIPPABLE: u32 = 0x8876_0246;
pub(in crate::ddraw) const DDERR_NODC: u32 = 0x8876_024A;
pub(in crate::ddraw) const DDERR_DCALREADYCREATED: u32 = 0x8876_026C;
pub(in crate::ddraw) const DDERR_INVALIDCAPS: u32 = 0x8876_0064;
pub(in crate::ddraw) const DDERR_INVALIDPIXELFORMAT: u32 = 0x8876_0091;

pub(in crate::ddraw) const DDERR_NOTFOUND: u32 = 0x8876_00FF;
pub(in crate::ddraw) const DDERR_MOREDATA: u32 = 0x8876_02B2;

pub(in crate::ddraw) const DDSCL_NORMAL: u32 = 0x8;
pub(in crate::ddraw) const DDSCL_FULLSCREEN: u32 = 0x1;
pub(in crate::ddraw) const DDSCL_EXCLUSIVE: u32 = 0x10;
pub(in crate::ddraw) const DDFLIP_WAIT: u32 = 0x1;
pub(in crate::ddraw) const DDFLIP_EVEN: u32 = 0x2;
pub(in crate::ddraw) const DDFLIP_ODD: u32 = 0x4;
pub(in crate::ddraw) const DDFLIP_NOVSYNC: u32 = 0x8;
pub(in crate::ddraw) const DDFLIP_INTERVAL2: u32 = 0x0200_0000;
pub(in crate::ddraw) const DDSD_CAPS: u32 = 0x1;
pub(in crate::ddraw) const DDSD_HEIGHT: u32 = 0x2;
pub(in crate::ddraw) const DDSD_WIDTH: u32 = 0x4;
pub(in crate::ddraw) const DDSD_PITCH: u32 = 0x8;
/// 行の幅の欄が全体のバイト数である。
pub(in crate::ddraw) const DDSD_LINEARSIZE: u32 = 0x8_0000;
pub(in crate::ddraw) const DDSD_PIXELFORMAT: u32 = 0x1000;
pub(in crate::ddraw) const DDSD_BACKBUFFERCOUNT: u32 = 0x20;
pub(in crate::ddraw) const DDLOCK_WAIT: u32 = 0x1;
pub(in crate::ddraw) const DDLOCK_READONLY: u32 = 0x10;
pub(in crate::ddraw) const DDLOCK_WRITEONLY: u32 = 0x20;
pub(in crate::ddraw) const DDLOCK_NOSYSLOCK: u32 = 0x800;
pub(in crate::ddraw) const DDLOCK_DONOTWAIT: u32 = 0x4000;
pub(in crate::ddraw) const DDERR_NOCOLORKEY: u32 = 0x8876_00d7;
pub(in crate::ddraw) const DDERR_BLTFASTCANTCLIP: u32 = 0x8876_023e;
pub(in crate::ddraw) const DDERR_NOCLIPLIST: u32 = 0x8876_00cd;
pub(in crate::ddraw) const DDERR_NOCLIPPERATTACHED: u32 = 0x8876_0238;
pub(in crate::ddraw) const DDBLTFAST_WAIT: u32 = 0x10;
pub(in crate::ddraw) const DDCKEY_SRCBLT: u32 = 0x8;
pub(in crate::ddraw) const DDCKEY_DESTBLT: u32 = 0x2;
pub(in crate::ddraw) const DDCKEY_COLORSPACE: u32 = 0x1;
pub(in crate::ddraw) const DDCKEY_DESTOVERLAY: u32 = 0x4;
pub(in crate::ddraw) const DDCKEY_SRCOVERLAY: u32 = 0x10;
pub(in crate::ddraw) const DDERR_NOCOLORKEYHW: u32 = 0x8876_00dc;

/// DDERR_UNSUPPORTED (E_NOTIMPL)。
pub(in crate::ddraw) const DDERR_UNSUPPORTED: u32 = 0x8000_4001;

/// CoCreateInstance で作る物の、Initialize の前の方法の答え (guest/ddcom.golden)。
pub(in crate::ddraw) const CO_E_NOTINITIALIZED: u32 = 0x8004_01f0;
