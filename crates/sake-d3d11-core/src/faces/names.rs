//! DXGI と Direct3D 11 のインターフェイスの IID。
//!
//! QueryInterface・GetParent・GetBuffer が受ける IID を名前に変える。名前の無い IID はどのインターフェイスでもなく、
//! どのオブジェクトも答えない (guest/dxgifirst.golden の nothing、guest/d3d11device.golden の other)。

use sake_num::guid;

use super::Iid;

/// IID と名前の表。
const NAMES: [([u8; 16], Iid); 115] = [
    (guid(0x00000000_0000_0000_C000_000000000046), Iid::Unknown),
    (guid(0xAEC22FB8_76F3_4639_9BE0_28EB43A67A2E), Iid::DxgiObject),
    (guid(0x3D3E0379_F9DE_4D58_BB6C_18D62992F1A6), Iid::DxgiDeviceSubObject),
    (guid(0x7B7166EC_21C7_44AE_B21A_C9AE321AE369), Iid::DxgiFactory),
    (guid(0x770AAE78_F26F_4DBA_A829_253C83D1B387), Iid::DxgiFactory1),
    (guid(0x50C83A1C_E072_4C48_87B0_3630FA36A6D0), Iid::DxgiFactory2),
    (guid(0x2411E7E1_12AC_4CCF_BD14_9798E8534DC0), Iid::DxgiAdapter),
    (guid(0x29038F61_3839_4626_91FD_086879011A05), Iid::DxgiAdapter1),
    (guid(0x0AA1AE0A_FA0E_4B84_8644_E05FF8E5ACB5), Iid::DxgiAdapter2),
    (guid(0xAE02EEDB_C735_4690_8D52_5A8DC20213AA), Iid::DxgiOutput),
    (guid(0x310D36A0_D2E7_4C0A_AA04_6A9D23B8886A), Iid::DxgiSwapChain),
    (guid(0x790A45F7_0D42_4876_983A_0A55CFE6F4AA), Iid::DxgiSwapChain1),
    (guid(0xA8BE2AC4_199F_4946_B331_79599FB98DE7), Iid::DxgiSwapChain2),
    (guid(0x94D99BDB_F1F8_4AB0_B236_7DA0170EDAB1), Iid::DxgiSwapChain3),
    (guid(0x54EC77FA_1377_44E6_8C32_88FD5F44C84C), Iid::DxgiDevice),
    (guid(0x77DB970F_6276_48BA_BA28_070143B4392C), Iid::DxgiDevice1),
    (guid(0x05008617_FBFD_4051_A790_144884B4F6A9), Iid::DxgiDevice2),
    (guid(0x6007896C_3244_4AFD_BF18_A6D3BEDA5023), Iid::DxgiDevice3),
    (guid(0x035F3AB4_482E_4E50_B41F_8A7F8BD8960B), Iid::DxgiResource),
    (guid(0x30961379_4609_4A41_998E_54FE567EE0C1), Iid::DxgiResource1),
    (guid(0x9D8E1289_D7B3_465F_8126_250E349AF85D), Iid::DxgiKeyedMutex),
    (guid(0xCAFCB56C_6AC3_4889_BF47_9E23BBD260EC), Iid::DxgiSurface),
    (guid(0x4AE63092_6327_4C1B_80AE_BFE12EA32B86), Iid::DxgiSurface1),
    (guid(0xABA496DD_B617_4CB8_A866_BC44D7EB1FA2), Iid::DxgiSurface2),
    (guid(0xDB6F6DDB_AC77_4E88_8253_819DF9BBF140), Iid::Device),
    (guid(0xA04BFB29_08EF_43D6_A49C_A9BDBDCBE686), Iid::Device1),
    (guid(0x9D06DFFA_D1E5_4D07_83A8_1BB123F2F841), Iid::Device2),
    (guid(0xA05C8C37_D2C6_4732_B3A0_9CE0B0DC9AE6), Iid::Device3),
    (guid(0xC0BFA96C_E089_44FB_8EAF_26F8796190DA), Iid::DeviceContext),
    (guid(0xBB2C6FAA_B5FB_4082_8E6B_388B8CFA90E1), Iid::DeviceContext1),
    (guid(0x420D5B32_B90C_4DA4_BEF0_359F6A24A83A), Iid::DeviceContext2),
    (guid(0xB2DAAD8B_03D4_4DBF_95EB_32AB4B63D0AB), Iid::Annotation),
    (guid(0x1841E5C8_16B0_489B_BCC8_44CFB0D5DEAE), Iid::DeviceChild),
    (guid(0xDC8E63F3_D12B_4952_B47B_5E45026A862D), Iid::Resource),
    (guid(0x48570B85_D1EE_4FCD_A250_EB350722B037), Iid::Buffer),
    (guid(0x9B7E4C02_342C_4106_A19F_4F2704F689F0), Iid::D3d10Buffer),
    (guid(0xF8FB5C27_C6B3_4F75_A4C8_439AF2EF564C), Iid::Texture1D),
    (guid(0x6F15AAF2_D208_4E89_9AB4_489535D34F9C), Iid::Texture2D),
    (guid(0x037E866E_F56D_4357_A8AF_9DABBE6E250E), Iid::Texture3D),
    (guid(0x839D1216_BB2E_412B_B7F4_A9DBEBE08ED1), Iid::View),
    (guid(0xB0E06FE0_8192_4E1A_B1CA_36D7414710B2), Iid::ShaderResourceView),
    (guid(0xDFDBA067_0B8D_4865_875B_D7B4516CC164), Iid::RenderTargetView),
    (guid(0x9FDAC92A_1876_48C3_AFAD_25B94F84A9B6), Iid::DepthStencilView),
    (guid(0x28ACF509_7F5C_48F6_8611_F316010A6380), Iid::UnorderedAccessView),
    (guid(0x7B3B6153_A886_4544_AB37_6537C8500403), Iid::UnorderedAccessView1),
    (guid(0x75B68FAA_347D_4159_8F45_A0640F01CD9A), Iid::BlendState),
    (guid(0xCC86FABE_DA55_401D_85E7_E3C9DE2877E9), Iid::BlendState1),
    (guid(0x9BB4AB81_AB1A_4D8F_B506_FC04200B6EE7), Iid::RasterizerState),
    (guid(0x1217D7A6_5039_418C_B042_9CBE256AFD6E), Iid::RasterizerState1),
    (guid(0x03823EFB_8D8F_4E1C_9AA2_F64BB2CBFDF1), Iid::DepthStencilState),
    (guid(0xDA6FEA51_564C_4487_9810_F0D0F9B4E3A5), Iid::SamplerState),
    (guid(0x4B35D0CD_1E15_4258_9C98_1B1333F6DD3B), Iid::Asynchronous),
    (guid(0xD6C00747_87B7_425E_B84D_44D108560AFD), Iid::Query),
    (guid(0x9EB576DD_9F77_4D86_81AA_8BAB5FE490E2), Iid::Predicate),
    (guid(0xA24BC4D1_769E_43F7_8013_98FF566C18E2), Iid::CommandList),
    (guid(0x5C1E0D8A_7C23_48F9_8C59_A92958CEFF11), Iid::ContextState),
    (guid(0xDDF57CBA_9543_46E4_A12B_F207A0FE7FED), Iid::ClassLinkage),
    (guid(0xA6CD7FAA_B0B7_4A2F_9436_8662A65797CB), Iid::ClassInstance),
    (guid(0xE4819DDC_4CF0_4025_BD26_5DE82A3E07B7), Iid::InputLayout),
    (guid(0x3B301D64_D678_4289_8897_22F8928B72F3), Iid::VertexShader),
    (guid(0xEA82E40D_51DC_4F33_93D4_DB7C9125AE8C), Iid::PixelShader),
    (guid(0x38325B96_EFFB_4022_BA02_2E795B70275C), Iid::GeometryShader),
    (guid(0x8E5C6061_628A_4C8E_8264_BBE45CB3D5DD), Iid::HullShader),
    (guid(0xF582C508_0F36_490C_9977_31EECE268CFA), Iid::DomainShader),
    (guid(0x4F5B196E_C2BD_495E_BD01_1FDED38E4969), Iid::ComputeShader),
    // IDXGIFactory3
    (guid(0x25483823_CD46_4C7D_86CA_47AA95B837BD), Iid::DxgiFactory3),
    // IDXGIFactory4
    (guid(0x1BC6EA02_EF36_464F_BF0C_21CA39E5168A), Iid::DxgiFactory4),
    // IDXGIFactory5
    (guid(0x7632E1F5_EE65_4DCA_87FD_84CD75F8838D), Iid::DxgiFactory5),
    // IDXGIFactory6
    (guid(0xC1B6694F_FF09_44A9_B03C_77900A0A1D17), Iid::DxgiFactory6),
    // IDXGIFactory7
    (guid(0xA4966EED_76DB_44DA_84C1_EE9A7AFB20A8), Iid::Later),
    // IDXGIAdapter3
    (guid(0x645967A4_1392_4310_A798_8053CE3E93FD), Iid::DxgiAdapter3),
    // IDXGIAdapter4
    (guid(0x3C8D99D1_4FBF_4181_A82C_AF66BF7BD24E), Iid::DxgiAdapter4),
    // IDXGIOutput1
    (guid(0x00CDDEA8_939B_4B83_A340_A685226666CC), Iid::Later),
    // IDXGIOutput2
    (guid(0x595E39D1_2724_4663_99B1_DA969DE28364), Iid::Later),
    // IDXGIOutput3
    (guid(0x8A6BB301_7E7E_41F4_A8E0_5B32F7F99B18), Iid::Later),
    // IDXGIOutput4
    (guid(0xDC7DCA35_2196_414D_9F53_617884032A60), Iid::Later),
    // IDXGIOutput5
    (guid(0x80A07424_AB52_42EB_833C_0C42FD282D98), Iid::Later),
    // IDXGIOutput6
    (guid(0x068346E8_AAEC_4B84_ADD7_137F513F77A1), Iid::Later),
    // IDXGISwapChain4
    (guid(0x3D585D5A_BD4A_489E_B1F4_3DBCB6452FFB), Iid::Later),
    // IDXGIDevice4
    (guid(0x95B4F95F_D8DA_4CA4_9EE6_3B76D5968A10), Iid::Later),
    // ID3D11Device4
    (guid(0x8992AB71_02E6_4B8D_BA48_B056DCDA42C4), Iid::Later),
    // ID3D11Device5
    (guid(0x8FFDE202_A0E7_45DF_9E01_E837801B5EA0), Iid::Later),
    // ID3D11DeviceContext3
    (guid(0xB4E3C01D_E79E_4637_91B2_510E9F4C9B8F), Iid::Later),
    // ID3D11DeviceContext4
    (guid(0x917600DA_F58C_4C33_98D8_3E15B390FA24), Iid::Later),
    // ID3D11Texture2D1
    (guid(0x51218251_1E33_4617_9CCB_4D3A4367E7BB), Iid::Texture2D1),
    // ID3D11Texture3D1
    (guid(0x0C711683_2853_4846_9BB0_F3E60639E46A), Iid::Texture3D1),
    // ID3D11RasterizerState2
    (guid(0x6FBD02FB_209F_46C4_B059_2ED15586A6AC), Iid::RasterizerState2),
    // ID3D11ShaderResourceView1
    (guid(0x91308B87_9040_411D_8C67_C39253CE3802), Iid::ShaderResourceView1),
    // ID3D11RenderTargetView1
    (guid(0xFFBE2E23_F011_418A_AC56_5CEED7C5B94B), Iid::RenderTargetView1),
    // ID3D11Query1
    (guid(0x631B4766_36DC_461D_8DB6_C47E13E60916), Iid::Query1),
    // ID3D10Device
    (guid(0x9B7E4C0F_342C_4106_A19F_4F2704F689F0), Iid::Device10),
    // ID3D10Device1
    (guid(0x9B7E4C8F_342C_4106_A19F_4F2704F689F0), Iid::Device10_1),
    // ID3D10Multithread
    (guid(0x9B7E4E00_342C_4106_A19F_4F2704F689F0), Iid::Multithread),
    // ID3D10DeviceChild
    (guid(0x9B7E4C00_342C_4106_A19F_4F2704F689F0), Iid::DeviceChild10),
    // ID3D10Resource
    (guid(0x9B7E4C01_342C_4106_A19F_4F2704F689F0), Iid::Resource10),
    // ID3D10Texture1D
    (guid(0x9B7E4C03_342C_4106_A19F_4F2704F689F0), Iid::Texture1D10),
    // ID3D10Texture2D
    (guid(0x9B7E4C04_342C_4106_A19F_4F2704F689F0), Iid::Texture2D10),
    // ID3D10Texture3D
    (guid(0x9B7E4C05_342C_4106_A19F_4F2704F689F0), Iid::Texture3D10),
    // ID3D10ShaderResourceView
    (guid(0x9B7E4C07_342C_4106_A19F_4F2704F689F0), Iid::ShaderResourceView10),
    // ID3D10RenderTargetView
    (guid(0x9B7E4C08_342C_4106_A19F_4F2704F689F0), Iid::RenderTargetView10),
    // ID3D10DepthStencilView
    (guid(0x9B7E4C09_342C_4106_A19F_4F2704F689F0), Iid::DepthStencilView10),
    // ID3D10VertexShader
    (guid(0x9B7E4C0A_342C_4106_A19F_4F2704F689F0), Iid::VertexShader10),
    // ID3D10InputLayout
    (guid(0x9B7E4C0B_342C_4106_A19F_4F2704F689F0), Iid::InputLayout10),
    // ID3D10SamplerState
    (guid(0x9B7E4C0C_342C_4106_A19F_4F2704F689F0), Iid::SamplerState10),
    // ID3D10Asynchronous
    (guid(0x9B7E4C0D_342C_4106_A19F_4F2704F689F0), Iid::Asynchronous10),
    // ID3D10Query
    (guid(0x9B7E4C0E_342C_4106_A19F_4F2704F689F0), Iid::Query10),
    // ID3D10Predicate
    (guid(0x9B7E4C10_342C_4106_A19F_4F2704F689F0), Iid::Predicate10),
    // ID3D10ShaderResourceView1
    (guid(0x9B7E4C87_342C_4106_A19F_4F2704F689F0), Iid::ShaderResourceView10_1),
    // ID3D10DepthStencilState
    (guid(0x2B4B1CC8_A4AD_41F8_8322_CA86FC3EC675), Iid::DepthStencilState10),
    // ID3D10BlendState
    (guid(0xEDAD8D19_8A35_4D6D_8566_2EA276CDE161), Iid::BlendState10),
    // ID3D10BlendState1
    (guid(0xEDAD8D99_8A35_4D6D_8566_2EA276CDE161), Iid::BlendState10_1),
    // ID3D10RasterizerState
    (guid(0xA2A07292_89AF_4345_BE2E_C53D9FBB6E9F), Iid::RasterizerState10),
    // ID3D10View
    (guid(0xC902B03F_60A7_49BA_9936_2A3AB37A7E33), Iid::View10),
    // ID3D10PixelShader
    (guid(0x4968B601_9D00_4CDE_8346_8E7F675819B6), Iid::PixelShader10),
    // ID3D10GeometryShader
    (guid(0x6316BE88_54CD_4040_AB44_20461BC81F68), Iid::GeometryShader10),
];

/// IID の 16 バイトの名前。
///
/// # 契約
/// - 拒む: 表に無い IID は `None`
/// - 後: 表の名前 @test(sake::guests d3d11device::the_default_host_matches_windows) @test(sake_d3d11_core::faces::names::tests::every_name_is_found_once)
#[must_use]
pub fn iid(bytes: &[u8; 16]) -> Option<Iid> {
    NAMES.iter().find(|(known, _)| known == bytes).map(|(_, name)| *name)
}

#[cfg(test)]
mod tests {
    use super::{NAMES, iid};

    /// 表の IID は全て違い、引くとその名前になる。
    #[test]
    fn every_name_is_found_once() {
        for (at, (bytes, name)) in NAMES.iter().enumerate() {
            assert_eq!(iid(bytes), Some(*name));
            assert!(NAMES.iter().skip(at.saturating_add(1)).all(|(other, _)| other != bytes), "{name:?}");
        }
        assert_eq!(iid(&[0x5A; 16]), None);
    }
}
