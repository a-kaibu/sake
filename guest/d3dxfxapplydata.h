/* [`d3dxfxapply.c`] が作る効果のソース。状態の全ての名前を一度ずつ書く。 */
static const char SOURCE_0[] =
    "technique t { pass p { ZEnable = 1; FillMode = 2; ShadeMode = 3; ZWriteEnable = 4; AlphaTestEnable = 5; "
    "LastPixel = 6; SrcBlend = 7; DestBlend = 8; CullMode = 9; ZFunc = 10; AlphaRef = 11; AlphaFunc = 12; "
    "DitherEnable = 13; AlphaBlendEnable = 14; FogEnable = 15; SpecularEnable = 16; FogColor = 17; FogTableMode = "
    "18; FogStart = 19; FogEnd = 20; FogDensity = 21; RangeFogEnable = 22; StencilEnable = 23; StencilFail = 24; "
    "StencilZFail = 25; StencilPass = 26; StencilFunc = 27; StencilRef = 28; StencilMask = 29; StencilWriteMask = "
    "30; TextureFactor = 31; Wrap0 = 32; Wrap1 = 33; Wrap2 = 34; Wrap3 = 35; Wrap4 = 36; Wrap5 = 37; Wrap6 = 38; "
    "Wrap7 = 39; Wrap8 = 40; Wrap9 = 41; Wrap10 = 42; Wrap11 = 43; Wrap12 = 44; Wrap13 = 45; Wrap14 = 46; Wrap15 = "
    "47; Clipping = 48; Lighting = 49; Ambient = 50; FogVertexMode = 51; ColorVertex = 52; LocalViewer = 53; "
    "NormalizeNormals = 54; DiffuseMaterialSource = 55; SpecularMaterialSource = 56; AmbientMaterialSource = 57; "
    "EmissiveMaterialSource = 58; VertexBlend = 59; ClipPlaneEnable = 60; PointSize = 61; PointSize_Min = 62; "
    "PointSpriteEnable = 63; PointScaleEnable = 64; PointScale_A = 65; PointScale_B = 66; PointScale_C = 67; "
    "MultiSampleAntialias = 68; MultiSampleMask = 69; PatchEdgeStyle = 70; DebugMonitorToken = 71; PointSize_Max = "
    "72; IndexedVertexBlendEnable = 73; ColorWriteEnable = 74; TweenFactor = 75; BlendOp = 76; PositionDegree = 77; "
    "NormalDegree = 78; ScissorTestEnable = 79; SlopeScaleDepthBias = 80; AntialiasedLineEnable = 81; "
    "MinTessellationLevel = 82; MaxTessellationLevel = 83; AdaptiveTess_X = 84; AdaptiveTess_Y = 85; AdaptiveTess_Z "
    "= 86; AdaptiveTess_W = 87; EnableAdaptiveTessellation = 88; TwoSidedStencilMode = 89; CCW_StencilFail = 90; "
    "CCW_StencilZFail = 91; CCW_StencilPass = 92; CCW_StencilFunc = 93; ColorWriteEnable1 = 94; ColorWriteEnable2 = "
    "95; ColorWriteEnable3 = 96; BlendFactor = 97; SRGBWriteEnable = 98; DepthBias = 99; SeparateAlphaBlendEnable = "
    "100; SrcBlendAlpha = 101; DestBlendAlpha = 102; BlendOpAlpha = 103; } }";
static const char SOURCE_1[] =
    "technique t { pass p { ColorOp[1] = 1; ColorArg0[1] = 2; ColorArg1[1] = 3; ColorArg2[1] = 4; AlphaOp[1] = 5; "
    "AlphaArg0[1] = 6; AlphaArg1[1] = 7; AlphaArg2[1] = 8; ResultArg[1] = 9; BumpEnvMat00[1] = 10; BumpEnvMat01[1] "
    "= 11; BumpEnvMat10[1] = 12; BumpEnvMat11[1] = 13; TexCoordIndex[1] = 14; BumpEnvLScale[1] = 15; "
    "BumpEnvLOffset[1] = 16; TextureTransformFlags[1] = 17; Constant[1] = 18; PatchSegments = 3; FVF = 18; } }";
static const char SOURCE_2[] =
    "texture tex; sampler s = sampler_state { Texture = <tex>; AddressU = 1; AddressV = 2; AddressW = 3; "
    "BorderColor = 4; MagFilter = 5; MinFilter = 6; MipFilter = 7; MipMapLodBias = 8; MaxMipLevel = 9; "
    "MaxAnisotropy = 10; SRGBTexture = 11; }; technique t { pass p { Sampler[1] "
    "= <s>; AddressU[2] = 20; AddressV[2] = 21; AddressW[2] = 22; BorderColor[2] = 23; MagFilter[2] = 24; "
    "MinFilter[2] = 25; MipFilter[2] = 26; MipMapLodBias[2] = 27; MaxMipLevel[2] = 28; MaxAnisotropy[2] = 29; "
    "SRGBTexture[2] = 30; } }";
static const char SOURCE_3[] =
    "float4x4 m = {1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16}; float4 v = {1,2,3,4}; technique t { pass p { "
    "ProjectionTransform = <m>; ViewTransform = <m>; WorldTransform[1] = <m>; TextureTransform[2] = <m>; "
    "} }";
static const char SOURCE_4[] =
    "technique t { pass p { MaterialAmbient = {1,2,3,4}; MaterialDiffuse = {2,3,4,5}; MaterialEmissive = {3,4,5,6}; "
    "MaterialPower = 4; MaterialSpecular = {5,6,7,8}; LightAmbient[1] = {1,2,3,4}; LightAttenuation0[1] = 2; "
    "LightAttenuation1[1] = 3; LightAttenuation2[1] = 4; LightDiffuse[1] = {5,6,7,8}; LightDirection[1] = {6,7,8}; "
    "LightFalloff[1] = 7; LightPhi[1] = 8; LightPosition[1] = {9,10,11}; LightRange[1] = 10; LightSpecular[1] = "
    "{11,12,13,14}; LightTheta[1] = 12; LightType[1] = 13; LightEnable[1] = 14; } }";
static const char SOURCE_5[] =
    "technique t { pass p { LightDiffuse[3] = {1,2,3,4}; MaterialPower = 5; } }";
static const char SOURCE_6[] =
    "technique t { pass p { VertexShaderConstant[1] = {1,2,3,4}; VertexShaderConstant1[3] = {5,6,7,8}; "
    "VertexShaderConstantF[4] = {9,10,11,12}; VertexShaderConstantB[1] = true; VertexShaderConstantI[2] = "
    "{1,2,3,4}; PixelShaderConstant[1] = {1,2,3,4}; PixelShaderConstant2[3] = {1,2,3,4,5,6,7,8}; "
    "PixelShaderConstantF[4] = {9,10,11,12}; PixelShaderConstantB[1] = true; PixelShaderConstantI[2] = {1,2,3,4}; "
    "VertexShader = NULL; PixelShader = NULL; Texture[3] = NULL; } }";
static const char SOURCE_7[] =
    "texture tex; sampler s = sampler_state { Texture = <tex>; ElementIndex = 3; }; technique t { pass p { "
    "Sampler[1] = <s>; } }";
static const char SOURCE_8[] =
    "texture tex; sampler s = sampler_state { Texture = <tex>; DMapOffset = 3; }; technique t { pass p { Sampler[1] "
    "= <s>; } }";
static const char SOURCE_9[] =
    "float f = 2.5; float z = 0.25; int k = 3; bool b = true; technique t { pass p { ZEnable = <f>; ZWriteEnable = "
    "<z>; FogStart = <k>; FogEnd = <b>; ZFunc = <b>; LightEnable[1] = <f>; FVF = <f>; PatchSegments = <k>; } }";
static const char COMMIT_TEXT[] =
    "texture tex; texture tex2; float4 color = {1,2,3,4}; int size = 3; int flag = 1; int low = 2; sampler s = "
    "sampler_state { Texture = <tex>; MinFilter = <low>; MagFilter = Linear; }; technique t { pass p { "
    "MaterialDiffuse = <color>; LightDiffuse[1] = <color>; ZFunc = <size>; LightEnable[1] = <flag>; Sampler[0] = "
    "<s>; LightSpecular[2] = <color>; FogColor = <size>; MaterialPower = <size>; } }";
static const Source COMMIT = {"commit", COMMIT_TEXT, sizeof COMMIT_TEXT - 1};
static const Source SOURCES[] = {
    {"render states", SOURCE_0, sizeof SOURCE_0 - 1},
    {"stage states", SOURCE_1, sizeof SOURCE_1 - 1},
    {"sampler states", SOURCE_2, sizeof SOURCE_2 - 1},
    {"transforms", SOURCE_3, sizeof SOURCE_3 - 1},
    {"lights", SOURCE_4, sizeof SOURCE_4 - 1},
    {"light alone", SOURCE_5, sizeof SOURCE_5 - 1},
    {"constants", SOURCE_6, sizeof SOURCE_6 - 1},
    {"element index", SOURCE_7, sizeof SOURCE_7 - 1},
    {"sampler offset", SOURCE_8, sizeof SOURCE_8 - 1},
    {"conversions", SOURCE_9, sizeof SOURCE_9 - 1},
};
