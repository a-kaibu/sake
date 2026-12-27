//! IDirect3DDevice9::Reset の規則と、Reset に失敗して失われた装置の答え。
//!
//! 全て Windows 実機の記録 (guest/d3d9reset.golden) から。窓の装置は Reset に失敗したときだけ失われ、次の Reset が通るまで戻らない。

use crate::common::{D3D_OK, INVALIDCALL};

/// D3DERR_DEVICENOTRESET。
pub const DEVICE_NOT_RESET: u32 = 0x8876_0869;

/// TestCooperativeLevel の答え。
///
/// # 契約
/// - 後: 失われた装置なら D3DERR_DEVICENOTRESET、他は D3D_OK @test(sake::guests d3d9reset::the_default_host_matches_windows)
#[must_use]
pub const fn cooperative_level(lost: bool) -> u32 {
    if lost { DEVICE_NOT_RESET } else { D3D_OK }
}

/// D3DSWAPEFFECT_DISCARD。
const DISCARD: u32 = 1;
/// D3DSWAPEFFECT_COPY。
const COPY: u32 = 3;
/// 裏の面の最も多い数。
const MOST_BACKS: u32 = 3;
/// D3DFMT_A4R4G4B4 (裏の面にできない)。
const A4R4G4B4: u32 = 26;
/// 実機が拒んだ、形式でない値。
const NO_FORMAT: u32 = 0x7FFF_FFFF;
/// D3DPRESENTFLAG_DISCARD_DEPTHSTENCIL (自動の深度の面が要る)。
const DISCARD_DEPTH: u32 = 2;
/// D3DPRESENTFLAG_NOAUTOROTATE (窓の装置では拒まれる)。
const NO_AUTO_ROTATE: u32 = 8;
/// D3DPRESENT_INTERVAL_DEFAULT。
const INTERVAL_DEFAULT: u32 = 0;
/// D3DPRESENT_INTERVAL_ONE。
const INTERVAL_ONE: u32 = 1;
/// D3DPRESENT_INTERVAL_IMMEDIATE。
const INTERVAL_IMMEDIATE: u32 = 0x8000_0000;

/// 窓の装置の Reset が、D3DPRESENT_PARAMETERS の十四語 `words` を D3DERR_INVALIDCALL で拒むか。
///
/// # 契約
/// - 後: 窓に描く (Windowed が 1) 設定のうち、実機が拒んだ形式・裏の面の数・出し方・標本・旗・更新の速さ・間隔なら真。全画面の設定は偽 (呼ぶ側が測っていない設定として扱う) @kani(d3d9_reset_rules) @test(sake::guests d3d9reset::the_default_host_matches_windows)
#[must_use]
pub const fn refuses(words: &[u32; 14]) -> bool {
    let [_, _, format, count, samples, quality, swap, _, windowed, depth, _, flags, refresh, interval] = *words;
    if windowed != 1 {
        return false;
    }
    let shape = matches!(format, A4R4G4B4 | NO_FORMAT) || count > MOST_BACKS || swap == 0 || swap > COPY || (swap == COPY && count > 1);
    let multisample = if samples == 0 { quality != 0 } else { swap != DISCARD };
    let flagged = flags & NO_AUTO_ROTATE != 0 || (flags & DISCARD_DEPTH != 0 && depth == 0);
    let timed = refresh != 0 || !matches!(interval, INTERVAL_DEFAULT | INTERVAL_ONE | INTERVAL_IMMEDIATE);
    shape || multisample || flagged || timed
}

/// 失敗した窓の装置の Reset が書き戻す十四語。`display` は今の表示の形式。
///
/// # 契約
/// - 後: 裏の面の形式が 0 なら `display`。他の語は `words` のまま @kani(d3d9_reset_rules) @test(sake::guests d3d9reset::the_default_host_matches_windows)
#[must_use]
pub const fn failed_words(mut words: [u32; 14], display: u32) -> [u32; 14] {
    let [_, _, format, ..] = &mut words;
    if *format == 0 {
        *format = display;
    }
    words
}

/// 装置が D3DPRESENT_INTERVAL_ONE を使ったことがあるか。`before` はそれまで、`interval` は今決めた間隔。
///
/// # 契約
/// - 後: それまで使ったことがあるか、`interval` が D3DPRESENT_INTERVAL_ONE なら真 @kani(d3d9_reset_rules) @test(sake::guests d3d9reset::the_default_host_matches_windows)
#[must_use]
pub const fn used_interval_one(before: bool, interval: u32) -> bool {
    before || interval == INTERVAL_ONE
}

/// 通った Reset の前後の様子。
#[derive(Clone, Copy, Debug)]
pub struct Passed {
    /// 失われた装置を戻したか。
    pub was_lost: bool,
    /// Reset の前の [`used_interval_one`]。
    pub used: bool,
    /// 決めた間隔。
    pub interval: u32,
}

/// 通った Reset が、最後のエラーを 0 にするか。
///
/// # 契約
/// - 後: 失われた装置を戻したか、装置が初めて D3DPRESENT_INTERVAL_ONE を使うなら真。他は最後のエラーは変わらない @kani(d3d9_reset_rules) @test(sake::guests d3d9reset::the_default_host_matches_windows)
#[must_use]
pub const fn clears_last_error(Passed { was_lost, used, interval }: Passed) -> bool {
    was_lost || (!used && interval == INTERVAL_ONE)
}

/// 装置の作った、アプリが参照を持ちうる物。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Held {
    /// 裏の面か自動の深度の面。
    DeviceSurface,
    /// ゲストの作った面・テクスチャ・頂点とインデックスのバッファ。
    Resource {
        /// 置き場所が D3DPOOL_DEFAULT か。
        default_pool: bool,
    },
    /// 装置と共に作った 0 番のスワップチェーン。
    ImplicitChain,
    /// 足したスワップチェーン。
    AdditionalChain,
    /// 状態のブロック。
    StateBlock,
    /// クエリ。
    Query,
    /// 頂点かピクセルのシェーダー。
    Shader,
    /// 頂点の宣言。
    Declaration,
}

impl Held {
    /// アプリがこの物の参照を持ったままだと、Reset が失敗するか。
    ///
    /// # 契約
    /// - 後: 装置の面・DEFAULT の資源・足したスワップチェーン・状態のブロック・クエリなら真 @test(sake::guests d3d9reset::the_default_host_matches_windows)
    #[must_use]
    pub const fn blocks_reset(self) -> bool {
        match self {
            Held::DeviceSurface | Held::AdditionalChain | Held::StateBlock | Held::Query => true,
            Held::Resource { default_pool } => default_pool,
            Held::ImplicitChain | Held::Shader | Held::Declaration => false,
        }
    }
}

/// 失われた装置の物の方法の振る舞い。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WhileLost {
    /// 失われていない装置と同じに動く。
    Runs,
    /// 何も書かず、何も変えず、この値を返す。
    Answers(u32),
}

/// 何もせず 0 を返す方法。
static ZERO: [&str; 4] = [
    "IDirect3DDevice9::GetAvailableTextureMem",
    "IDirect3DDevice9::ShowCursor",
    "IDirect3DDevice9::GetNumberOfSwapChains",
    "IDirect3DDevice9::GetSoftwareVertexProcessing",
];

/// 失われていないときと同じに動く方法。AddRef と Release はどのインターフェイスでも同じ。
static RUNS: [&str; 3] = [
    "IDirect3DDevice9::TestCooperativeLevel",
    "IDirect3DDevice9::Reset",
    "IDirect3DDevice9::GetDirect3D",
];

/// 何も書かず D3DERR_INVALIDCALL を返す方法。
pub static REFUSED: [&str; 86] = [
    "IDirect3DDevice9::GetBackBuffer",
    "IDirect3DDevice9::GetSwapChain",
    "IDirect3DDevice9::GetRenderTarget",
    "IDirect3DDevice9::GetDepthStencilSurface",
    "IDirect3DDevice9::GetDeviceCaps",
    "IDirect3DDevice9::GetCreationParameters",
    "IDirect3DDevice9::GetDisplayMode",
    "IDirect3DDevice9::GetRasterStatus",
    "IDirect3DDevice9::SetDialogBoxMode",
    "IDirect3DDevice9::CreateAdditionalSwapChain",
    "IDirect3DDevice9::CreateTexture",
    "IDirect3DDevice9::CreateCubeTexture",
    "IDirect3DDevice9::CreateVertexBuffer",
    "IDirect3DDevice9::CreateIndexBuffer",
    "IDirect3DDevice9::CreateRenderTarget",
    "IDirect3DDevice9::CreateDepthStencilSurface",
    "IDirect3DDevice9::CreateOffscreenPlainSurface",
    "IDirect3DDevice9::CreateStateBlock",
    "IDirect3DDevice9::CreateQuery",
    "IDirect3DDevice9::CreateVertexDeclaration",
    "IDirect3DDevice9::CreateVertexShader",
    "IDirect3DDevice9::CreatePixelShader",
    "IDirect3DDevice9::BeginScene",
    "IDirect3DDevice9::EndScene",
    "IDirect3DDevice9::Clear",
    "IDirect3DDevice9::Present",
    "IDirect3DDevice9::ColorFill",
    "IDirect3DDevice9::UpdateSurface",
    "IDirect3DDevice9::UpdateTexture",
    "IDirect3DDevice9::GetRenderTargetData",
    "IDirect3DDevice9::StretchRect",
    "IDirect3DDevice9::SetRenderTarget",
    "IDirect3DDevice9::SetDepthStencilSurface",
    "IDirect3DDevice9::DrawPrimitive",
    "IDirect3DDevice9::DrawIndexedPrimitive",
    "IDirect3DDevice9::DrawPrimitiveUP",
    "IDirect3DDevice9::DrawIndexedPrimitiveUP",
    "IDirect3DDevice9::BeginStateBlock",
    "IDirect3DDevice9::EndStateBlock",
    "IDirect3DDevice9::SetRenderState",
    "IDirect3DDevice9::GetRenderState",
    "IDirect3DDevice9::SetTransform",
    "IDirect3DDevice9::GetTransform",
    "IDirect3DDevice9::MultiplyTransform",
    "IDirect3DDevice9::SetViewport",
    "IDirect3DDevice9::GetViewport",
    "IDirect3DDevice9::SetScissorRect",
    "IDirect3DDevice9::GetScissorRect",
    "IDirect3DDevice9::SetMaterial",
    "IDirect3DDevice9::GetMaterial",
    "IDirect3DDevice9::SetLight",
    "IDirect3DDevice9::GetLight",
    "IDirect3DDevice9::LightEnable",
    "IDirect3DDevice9::GetLightEnable",
    "IDirect3DDevice9::SetClipPlane",
    "IDirect3DDevice9::GetClipPlane",
    "IDirect3DDevice9::SetClipStatus",
    "IDirect3DDevice9::GetClipStatus",
    "IDirect3DDevice9::SetTexture",
    "IDirect3DDevice9::GetTexture",
    "IDirect3DDevice9::SetTextureStageState",
    "IDirect3DDevice9::GetTextureStageState",
    "IDirect3DDevice9::SetSamplerState",
    "IDirect3DDevice9::GetSamplerState",
    "IDirect3DDevice9::SetPaletteEntries",
    "IDirect3DDevice9::GetPaletteEntries",
    "IDirect3DDevice9::SetCurrentTexturePalette",
    "IDirect3DDevice9::GetCurrentTexturePalette",
    "IDirect3DDevice9::SetSoftwareVertexProcessing",
    "IDirect3DDevice9::SetNPatchMode",
    "IDirect3DDevice9::SetFVF",
    "IDirect3DDevice9::GetFVF",
    "IDirect3DDevice9::SetVertexDeclaration",
    "IDirect3DDevice9::GetVertexDeclaration",
    "IDirect3DDevice9::SetVertexShader",
    "IDirect3DDevice9::SetPixelShader",
    "IDirect3DDevice9::SetVertexShaderConstantF",
    "IDirect3DDevice9::GetVertexShaderConstantF",
    "IDirect3DDevice9::SetStreamSource",
    "IDirect3DDevice9::GetStreamSource",
    "IDirect3DDevice9::SetStreamSourceFreq",
    "IDirect3DDevice9::GetStreamSourceFreq",
    "IDirect3DDevice9::SetIndices",
    "IDirect3DDevice9::GetIndices",
    "IDirect3DDevice9::SetPixelShaderConstantF",
    "IDirect3DDevice9::GetPixelShaderConstantF",
];

/// 何も書かず D3DERR_INVALIDCALL を返す、装置のほかの物の方法と、整数と真偽の定数を据える装置の方法。
pub static REFUSED_OTHERS: [&str; 18] = [
    "IDirect3DDevice9::SetVertexShaderConstantI",
    "IDirect3DDevice9::SetVertexShaderConstantB",
    "IDirect3DDevice9::SetPixelShaderConstantI",
    "IDirect3DDevice9::SetPixelShaderConstantB",
    "IDirect3DSurface9::LockRect",
    "IDirect3DSurface9::UnlockRect",
    "IDirect3DSurface9::GetDesc",
    "IDirect3DTexture9::LockRect",
    "IDirect3DTexture9::UnlockRect",
    "IDirect3DVertexBuffer9::Lock",
    "IDirect3DVertexBuffer9::Unlock",
    "IDirect3DSwapChain9::Present",
    "IDirect3DSwapChain9::GetBackBuffer",
    "IDirect3DSwapChain9::GetPresentParameters",
    "IDirect3DStateBlock9::Capture",
    "IDirect3DStateBlock9::Apply",
    "IDirect3DQuery9::Issue",
    "IDirect3DQuery9::GetData",
];

/// 失われた装置の物の方法 `method` の振る舞い。
///
/// # 契約
/// - 拒む: 実機で測っていない方法なら `None`
/// - 後: AddRef・Release と [`RUNS`] は動き、[`ZERO`] は 0、[`REFUSED`] と [`REFUSED_OTHERS`] は D3DERR_INVALIDCALL @test(sake::guests d3d9reset::the_default_host_matches_windows)
#[must_use]
pub fn while_lost(method: &str) -> Option<WhileLost> {
    let shared = method.ends_with("::AddRef") || method.ends_with("::Release");
    if shared || RUNS.contains(&method) {
        Some(WhileLost::Runs)
    } else if ZERO.contains(&method) {
        Some(WhileLost::Answers(D3D_OK))
    } else if REFUSED.contains(&method) || REFUSED_OTHERS.contains(&method) {
        Some(WhileLost::Answers(INVALIDCALL))
    } else {
        None
    }
}

#[cfg(test)]
mod tests;
