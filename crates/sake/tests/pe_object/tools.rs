//! 比べる像と、番地の幅ごとの object の形。

use object::pe::{IMAGE_REL_BASED_DIR64, IMAGE_REL_BASED_HIGHLOW, ImageNtHeaders32, ImageNtHeaders64};
use object::read::pe::{ImageNtHeaders, PeFile};
use sake::pe::{Image, Width, parse, parse_dll};

/// sake の番地の幅と、同じ形の object のヘッダ。
pub trait Shape: Width {
    type Headers: ImageNtHeaders;
    /// 番地の幅の再配置の種類。
    const ADDRESS: u16;
}

impl Shape for u32 {
    type Headers = ImageNtHeaders32;
    const ADDRESS: u16 = IMAGE_REL_BASED_HIGHLOW;
}

impl Shape for u64 {
    type Headers = ImageNtHeaders64;
    const ADDRESS: u16 = IMAGE_REL_BASED_DIR64;
}

pub type Pe<'a, A> = PeFile<'a, <A as Shape>::Headers>;

/// 試験のゲストの実行ファイルと DLL。
pub const EXES: [(&str, &[u8]); 13] = [
    ("loadstr", sake_testkit::LOADSTR),
    ("dll", sake_testkit::DLL),
    ("headless", sake_testkit::HEADLESS),
    ("exit_during_read", sake_testkit::EXIT_DURING_READ),
    ("window", sake_testkit::WINDOW),
    ("gdi", sake_testkit::GDI),
    ("audio", sake_testkit::AUDIO),
    ("input", sake_testkit::INPUT),
    ("gui", sake_testkit::GUI),
    ("ddraw", sake_testkit::DDRAW),
    ("compute", sake_testkit::COMPUTE),
    ("tls", sake_testkit::TLS),
    ("critsec", sake_testkit::CRITSEC),
];

pub const DLLS: [(&str, &[u8]); 2] = [("dllbase", sake_testkit::DLLBASE), ("dllmod", sake_testkit::DLLMOD)];

/// x64 (PE32+) の実行ファイルと DLL。
pub const EXES64: [(&str, &[u8]); 2] = [("shape", sake_testkit::x64::SHAPE), ("shape の低い形", sake_testkit::x64::SHAPE_LOW)];

pub const DLLS64: [(&str, &[u8]); 1] = [("parts64", sake_testkit::x64::PARTS)];

pub fn index(value: u32) -> usize {
    usize::try_from(value).unwrap()
}

pub fn read<A: Width>(file: &[u8], dll: bool) -> Option<Image<A>> {
    if dll { parse_dll(file).ok() } else { parse(file).ok() }
}
