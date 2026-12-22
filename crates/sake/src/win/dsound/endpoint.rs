//! 音を出す装置とその GUID。

use crate::win::ole32::com::guid;

/// 列挙する一つの音の出力装置。
#[derive(Debug)]
pub(super) struct EnumDevice {
    /// 装置の GUID。既定の装置では NULL。
    pub(super) guid: Option<[u8; 16]>,
    /// 説明 (cp932)。終端の 0 は呼ぶときに足す。
    pub(super) desc: &'static [u8],
    /// モジュールの名 (実機は endpoint の GUID)。終端の 0 は呼ぶときに足す。
    pub(super) module: &'static [u8],
}

/// 808 の実機が列挙した装置 (数・名前・GUID は機械と言語で変わるので、dsound.golden は必ずある最初の一次の装置の形と数が 1 以上であることだけを確かめる)。
pub(super) const ENUM_DEVICES: [EnumDevice; 5] = [
    EnumDevice { guid: None, desc: b"\x83\x76\x83\x89\x83\x43\x83\x7d\x83\x8a\x20\x83\x54\x83\x45\x83\x93\x83\x68\x20\x83\x68\x83\x89\x83\x43\x83\x6f\x81\x5b", module: b"" },
    EnumDevice { guid: Some(guid(0x2571_fc66, 0x5cb5, 0x4d97, [0xa4, 0x3c, 0xd0, 0x76, 0x01, 0xd2, 0x07, 0xb6])), desc: b"\x6d\x61\x69\x6e\x20\x28\x4e\x56\x49\x44\x49\x41\x20\x48\x69\x67\x68\x20\x44\x65\x66\x69\x6e\x69\x74\x69\x6f\x6e\x20\x41\x75\x64\x69\x6f\x29", module: b"\x7b\x30\x2e\x30\x2e\x30\x2e\x30\x30\x30\x30\x30\x30\x30\x30\x7d\x2e\x7b\x32\x35\x37\x31\x66\x63\x36\x36\x2d\x35\x63\x62\x35\x2d\x34\x64\x39\x37\x2d\x61\x34\x33\x63\x2d\x64\x30\x37\x36\x30\x31\x64\x32\x30\x37\x62\x36\x7d" },
    EnumDevice { guid: Some(guid(0x4f03_083e, 0xa3c1, 0x4a9f, [0x80, 0xe4, 0x36, 0x4a, 0x21, 0xcc, 0xb5, 0xcc])), desc: b"\x83\x58\x83\x73\x81\x5b\x83\x4a\x81\x5b\x20\x28\x53\x74\x65\x61\x6d\x20\x53\x74\x72\x65\x61\x6d\x69\x6e\x67\x20\x4d\x69\x63\x72\x6f\x70\x68\x6f\x6e\x65\x29", module: b"\x7b\x30\x2e\x30\x2e\x30\x2e\x30\x30\x30\x30\x30\x30\x30\x30\x7d\x2e\x7b\x34\x66\x30\x33\x30\x38\x33\x65\x2d\x61\x33\x63\x31\x2d\x34\x61\x39\x66\x2d\x38\x30\x65\x34\x2d\x33\x36\x34\x61\x32\x31\x63\x63\x62\x35\x63\x63\x7d" },
    EnumDevice { guid: Some(guid(0x5fb9_3532, 0xa765, 0x4cac, [0x9d, 0x14, 0x58, 0x65, 0x29, 0x1d, 0x8a, 0x10])), desc: b"\x83\x58\x83\x73\x81\x5b\x83\x4a\x81\x5b\x20\x28\x53\x74\x65\x61\x6d\x20\x53\x74\x72\x65\x61\x6d\x69\x6e\x67\x20\x53\x70\x65\x61\x6b\x65\x72\x73\x29", module: b"\x7b\x30\x2e\x30\x2e\x30\x2e\x30\x30\x30\x30\x30\x30\x30\x30\x7d\x2e\x7b\x35\x66\x62\x39\x33\x35\x33\x32\x2d\x61\x37\x36\x35\x2d\x34\x63\x61\x63\x2d\x39\x64\x31\x34\x2d\x35\x38\x36\x35\x32\x39\x31\x64\x38\x61\x31\x30\x7d" },
    EnumDevice { guid: Some(guid(0xe8b3_fafb, 0x42b4, 0x418f, [0xbe, 0x4a, 0x82, 0xda, 0x44, 0xd4, 0x8a, 0x1f])), desc: b"left speaker (NVIDIA High Definition Audio)", module: b"{0.0.0.00000000}.{e8b3fafb-42b4-418f-be4a-82da44d48a1f}" },
];

/// どの装置も指さない代わりに既定の装置を指す GUID: 全て 0 (体験版 4025)、DSDEVID_DefaultPlayback、DSDEVID_DefaultVoicePlayback
/// (guest/dsguid.golden。録音の側の DSDEVID_DefaultCapture・DSDEVID_DefaultVoiceCapture は音を出す装置でない)。
const DEFAULTS: [[u8; 16]; 3] = [
    [0; 16],
    guid(0xdef0_0000, 0x9c6d, 0x47ed, [0xaa, 0xf1, 0x4d, 0xda, 0x8f, 0x2b, 0x5c, 0x03]),
    guid(0xdef0_0002, 0x9c6d, 0x47ed, [0xaa, 0xf1, 0x4d, 0xda, 0x8f, 0x2b, 0x5c, 0x03]),
];

/// `wanted` が音を出す装置を指すか。
///
/// # 契約
/// - 後: 既定の装置を指す GUID か、列挙の知らせる装置の GUID なら真 @test(sake::guests dsguid::the_default_host_matches_windows) @kani(dsound_device_guids)
///
/// 篩型で絞らない: GUID はどのバイトの列でも (比べるだけ)
#[flux_rs::spec(fn([u8; 16]) -> bool)]
pub(super) fn plays(wanted: [u8; 16]) -> bool {
    DEFAULTS.contains(&wanted) || ENUM_DEVICES.iter().any(|device| device.guid == Some(wanted))
}

#[cfg(kani)]
mod proofs;
