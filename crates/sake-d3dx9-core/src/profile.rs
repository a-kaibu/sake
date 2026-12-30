//! シェーダーのプロファイルの名前 (装置の D3DCAPS9 から) と、D3DXCheckVersion の規則。
//!
//! 規則は、好きな D3DCAPS9 を返す装置を d3dx9_35 に渡して測った (guest/d3dxprofile.golden)。

/// D3DCAPS9 の語の数。
pub const CAPS_WORDS: usize = 76;

/// D3D_SDK_VERSION (デバッグの旗 0x8000_0000 は問わない)。
const D3D_SDK: u32 = 32;
/// D3DX_SDK_VERSION (d3dx9_35)。
const D3DX_SDK: u32 = 35;

/// D3DXCheckVersion に渡す版。
#[derive(Clone, Copy, Debug)]
pub struct Versions {
    /// Direct3D の版。
    pub d3d: u32,
    /// D3DX の版。
    pub d3dx: u32,
}

/// D3DXCheckVersion が真を返すか。
///
/// # 契約
/// - 後: Direct3D の版が 32 (最上位の旗は問わない) で D3DX の版が 35 なら真 @test(sake::guests d3dxprofile::the_default_host_matches_windows)
#[must_use]
pub const fn sdk_matches(Versions { d3d, d3dx }: Versions) -> bool {
    d3d & 0x7FFF_FFFF == D3D_SDK && d3dx == D3DX_SDK
}

/// d3dx9_35 が返すプロファイルの名前。
#[derive(Clone, Copy, Debug, PartialEq, Eq, sake_save::Save)]
pub enum Profile {
    /// vs_1_1。
    Vs11,
    /// vs_2_0。
    Vs20,
    /// vs_2_a。
    Vs2a,
    /// vs_3_0。
    Vs30,
    /// ps_1_1。
    Ps11,
    /// ps_1_2。
    Ps12,
    /// ps_1_3。
    Ps13,
    /// ps_1_4。
    Ps14,
    /// ps_2_0。
    Ps20,
    /// ps_2_a。
    Ps2a,
    /// ps_2_b。
    Ps2b,
    /// ps_3_0。
    Ps30,
}

impl Profile {
    /// 全ての名前。
    pub const ALL: [Profile; 12] = [
        Profile::Vs11,
        Profile::Vs20,
        Profile::Vs2a,
        Profile::Vs30,
        Profile::Ps11,
        Profile::Ps12,
        Profile::Ps13,
        Profile::Ps14,
        Profile::Ps20,
        Profile::Ps2a,
        Profile::Ps2b,
        Profile::Ps30,
    ];

    /// 名前の文字列。
    #[must_use]
    pub const fn text(self) -> &'static str {
        match self {
            Profile::Vs11 => "vs_1_1",
            Profile::Vs20 => "vs_2_0",
            Profile::Vs2a => "vs_2_a",
            Profile::Vs30 => "vs_3_0",
            Profile::Ps11 => "ps_1_1",
            Profile::Ps12 => "ps_1_2",
            Profile::Ps13 => "ps_1_3",
            Profile::Ps14 => "ps_1_4",
            Profile::Ps20 => "ps_2_0",
            Profile::Ps2a => "ps_2_a",
            Profile::Ps2b => "ps_2_b",
            Profile::Ps30 => "ps_3_0",
        }
    }
}

/// どちらのシェーダーの名前を問うか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// 頂点シェーダー。
    Vertex,
    /// 画素シェーダー。
    Pixel,
}

/// D3DCAPS9 の語のうち、名前を決めるもの。2.0 の能力の欄は INT なので符号つきで比べる。
struct Read {
    /// シェーダーの版の下の 16 ビット (主と副の版)。上の種類の印は見られない。
    version: u32,
    /// 2.0 の能力の旗。
    flags: u32,
    /// 動的な流れの制御の深さ (頂点だけが使う)。
    dynamic: i32,
    /// 一時レジスタの数。
    temps: i32,
}

const fn read(caps: &[u32; CAPS_WORDS], kind: Kind) -> Read {
    match kind {
        Kind::Vertex => Read { version: caps[49] & 0xFFFF, flags: caps[62], dynamic: caps[63].cast_signed(), temps: caps[64].cast_signed() },
        Kind::Pixel => Read { version: caps[51] & 0xFFFF, flags: caps[66], dynamic: 0, temps: caps[68].cast_signed() },
    }
}

/// D3DXGetVertexShaderProfile・D3DXGetPixelShaderProfile の答え。名前の無い版は `None`。
///
/// # 契約
/// - 後: 版と 2.0 の能力で決まる名前 @test(sake::guests d3dxprofile::the_default_host_matches_windows) @test(only_the_listed_words_decide_the_name)
#[must_use]
pub const fn profile(caps: &[u32; CAPS_WORDS], kind: Kind) -> Option<Profile> {
    let Read { version, flags, dynamic, temps } = read(caps, kind);
    match kind {
        Kind::Vertex => match version {
            0x0101 => Some(Profile::Vs11),
            0x0200..=0x02FF => {
                let extended = flags & 1 != 0 && dynamic >= 24 && temps >= 13;
                Some(if extended { Profile::Vs2a } else { Profile::Vs20 })
            }
            0x0300.. => Some(Profile::Vs30),
            _ => None,
        },
        Kind::Pixel => match version {
            0x0101 => Some(Profile::Ps11),
            0x0102 => Some(Profile::Ps12),
            0x0103 => Some(Profile::Ps13),
            0x0104 => Some(Profile::Ps14),
            0x0200..=0x02FF => Some(if flags & 0x1F == 0x1F && temps >= 22 {
                Profile::Ps2a
            } else if flags & 0x10 != 0 && temps >= 32 {
                Profile::Ps2b
            } else {
                Profile::Ps20
            }),
            0x0300.. => Some(Profile::Ps30),
            _ => None,
        },
    }
}

#[cfg(test)]
mod tests;
