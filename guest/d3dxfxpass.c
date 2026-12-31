/*
 * ID3DXEffect の Begin、BeginPass、CommitChanges、EndPass、End が装置に何を呼ぶか。
 *
 * 効果は実機の ID3DXEffectCompiler で作り、中身の語を書き出してから、同じ中身で D3DXCreateEffect する。
 */
#define D3DXFXPASS
#include "d3dxfx.c"

IMPORT HRESULT WINAPI D3DXCreateEffectCompiler(const char *, DWORD, const void *, void *, DWORD, void **, void **);

typedef const void *(WINAPI *POINTER_OF)(void *);
typedef DWORD(WINAPI *SIZE_OF)(void *);
typedef HRESULT(WINAPI *COMPILE)(void *, DWORD, void **, void **);
typedef HRESULT(WINAPI *BYTES_AT)(void *, D3DXHANDLE, const void *, DWORD);
typedef HRESULT(WINAPI *OUT_OF)(void *, void *);
typedef HRESULT(WINAPI *BEGIN)(void *, UINT *, DWORD);
typedef HRESULT(WINAPI *PASS)(void *, UINT);
typedef HRESULT(WINAPI *EFFECT_PLAIN)(void *);
typedef HRESULT(WINAPI *CHOOSE)(void *, D3DXHANDLE);
typedef HRESULT(WINAPI *NEXT)(void *, D3DXHANDLE, D3DXHANDLE *);
typedef HRESULT(WINAPI *OBJECT_AT)(void *, D3DXHANDLE, void *);
typedef D3DXHANDLE(WINAPI *CURRENT_OF)(void *);

#define EFFECT_WORDS 16384

int _fltused = 1;

static const char STATES_SOURCE[] =
    "float4 color = {0.25,0.5,0.75,1}; int zfunc = 2; int stencil = 7; float fog = 0.5; texture tex; texture tex2;"
    "float4x4 world = {1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16}; float3 dir = {0,0,1};"
    "sampler smp = sampler_state { Texture = <tex>; MinFilter = Linear; MagFilter = Point; AddressU = Clamp; MaxAnisotropy = 4;"
    " BorderColor = 0x80402010; MipMapLodBias = 0.25; };"
    "technique states { pass p0 {"
    " ZEnable = true; FillMode = Wireframe; AlphaBlendEnable = true; SrcBlend = SrcAlpha; DestBlend = InvSrcAlpha;"
    " FogStart = <fog>; FogColor = 0xff102030; ZFunc = (zfunc + 1); StencilRef = <stencil>; ColorWriteEnable = Red|Blue;"
    " Sampler[0] = <smp>; Texture[1] = <tex2>; ColorOp[0] = Modulate; ColorArg1[0] = Texture; TexCoordIndex[1] = 1;"
    " AddressV[2] = Mirror; BumpEnvMat00[0] = 1.5;"
    " }"
    " pass p1 { ZEnable = false; Sampler[1] = <smp>; MaterialAmbient = <color>; LightEnable[1] = false; } }"
    "technique empty { pass p {} }";

static const char FIXED_SOURCE[] =
    "float4 color = {0.25,0.5,0.75,1}; int zfunc = 2; int stencil = 7; float fog = 0.5; texture tex; texture tex2;"
    "float4x4 world = {1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16}; float3 dir = {0,0,1};"
    "sampler smp = sampler_state { Texture = <tex>; MinFilter = Linear; MagFilter = Point; AddressU = Clamp; MaxAnisotropy = 4;"
    " BorderColor = 0x80402010; MipMapLodBias = 0.25; };"
    "technique fixed { pass p0 {"
    " WorldTransform[0] = <world>; ViewTransform = (world); ProjectionTransform = <world>; TextureTransform[1] = <world>;"
    " MaterialDiffuse = <color>; MaterialPower = <fog>; MaterialEmissive = (color * 2);"
    " LightType[0] = Directional; LightDirection[0] = <dir>; LightDiffuse[0] = <color>; LightRange[1] = 100; LightEnable[0] = true;"
    " ClipPlaneEnable = 1; FVF = XYZ|Diffuse; PatchSegments = 1.5; PointSize = 3; VertexShader = null; PixelShader = null; }"
    " }";

static const char SHADERS_SOURCE[] =
    "float4x4 wvp = {1,0,0,0, 0,1,0,0, 0,0,1,0, 0,0,0,1}; float4 tint = {0.5,0.25,0.125,1}; float time = 2; float4 arr[3] = {1,2,3,4,5,6,7,8,9,10,11,12};"
    "int count = 2; bool flag = true; float3x3 small = {1,2,3,4,5,6,7,8,9}; texture tex; sampler smp = sampler_state { Texture = <tex>; MinFilter = Linear; };"
    "struct V { float4 p : POSITION; float2 t : TEXCOORD0; };"
    "V vs(V i) { V o; o.p = mul(i.p, wvp) + arr[1] * sin(time) + float4(mul(i.t.xyx, small), 0); o.t = i.t; return o; }"
    "float4 ps(float2 t : TEXCOORD0) : COLOR { float4 c = tex2D(smp, t) * tint * (time * 2 + 1); if (flag) c += arr[2]; for (int k = 0; k < count; k++) c += arr[0]; return c; }"
    "float4 ps2(float2 t : TEXCOORD0, uniform float k) : COLOR { return tex2D(smp, t) * k; }"
    "technique t { pass p0 { VertexShader = compile vs_3_0 vs(); PixelShader = compile ps_3_0 ps(); }"
    " pass p1 { PixelShader = compile ps_2_0 ps2(0.75); VertexShaderConstantF[10] = <tint>; VertexShaderConstant4[12] = <wvp>;"
    " PixelShaderConstant1[5] = <tint>; VertexShaderConstantI[2] = <count>; PixelShaderConstantB[3] = <flag>; } }";

static DWORD compiled[EFFECT_WORDS];


static void dump(const char *name, const DWORD *data, DWORD count) {
    DWORD i;
    put(name);
    for (i = 0; i < count; i++) {
        put(i % 8 == 0 ? "\r\n   " : " ");
        put_hex(data[i]);
    }
    put("\r\n");
}

static void fx_data(DWORD slot, const DWORD *a) {
    switch (slot) {
    case 44: /* SetTransform */
        words("matrix", (const DWORD *)a[1], 16);
        break;
    case 49: /* SetMaterial */
        words("material", (const DWORD *)a[0], 17);
        break;
    case 51: /* SetLight */
        words("light", (const DWORD *)a[1], 26);
        break;
    case 55: /* SetClipPlane */
        words("plane", (const DWORD *)a[1], 4);
        break;
    case 70: /* ValidateDevice */
        *(DWORD *)a[0] = 1;
        break;
    case 92: /* SetVertexShader */
    case 107: /* SetPixelShader */
        line("shader", a[0] == 0 ? 0 : (DWORD)((const Shader *)a[0] - made_shaders) + 1);
        break;
    case 94:
    case 109:
    case 96:
    case 111: /* Set*ShaderConstant F と I */
        words("constants", (const DWORD *)a[1], 4 * a[2]);
        break;
    case 98:
    case 113: /* Set*ShaderConstantB */
        words("constants", (const DWORD *)a[1], a[2]);
        break;
    default:
        break;
    }
}

static DWORD compile(const char *name, const char *source, DWORD length) {
    void *compiler = NULL, *errors = NULL, *made = NULL;
    DWORD i, count;
    const DWORD *from;
    said("compiler", D3DXCreateEffectCompiler(source, length, NULL, NULL, 0, &compiler, &errors));
    if (compiler == NULL) {
        if (errors != NULL) {
            put((const char *)METHOD(errors, 3, POINTER_OF)(errors));
        }
        return 0;
    }
    errors = NULL;
    said("compile", METHOD(compiler, 59, COMPILE)(compiler, 0, &made, &errors));
    if (made == NULL) {
        if (errors != NULL) {
            put((const char *)METHOD(errors, 3, POINTER_OF)(errors));
        }
        return 0;
    }
    count = METHOD(made, 4, SIZE_OF)(made) / 4;
    from = METHOD(made, 3, POINTER_OF)(made);
    for (i = 0; i < count && i < EFFECT_WORDS; i++) {
        compiled[i] = from[i];
    }
    dump(name, compiled, count);
    return count * 4;
}

static UINT begin(const char *what, DWORD flags) {
    UINT passes = 99;
    put(what);
    said("", METHOD(effect, 63, BEGIN)(effect, &passes, flags));
    line("passes", passes);
    return passes;
}

static void pass(UINT at) {
    line("BeginPass", at);
    said("BeginPass", METHOD(effect, 64, PASS)(effect, at));
}

static void plain(const char *name, DWORD slot) {
    put(name);
    said("", METHOD(effect, slot, EFFECT_PLAIN)(effect));
}

static void set_float(const char *name, float value) {
    D3DXHANDLE at = METHOD(effect, 9, NAMED_OF)(effect, NULL, name);
    put("set ");
    put(name);
    put("\r\n");
    METHOD(effect, 20, BYTES_AT)(effect, at, &value, 4);
}

/* テクニックの全てを順に通す。 */
static void run(const char *what, DWORD flags) {
    UINT passes, i;
    put(what);
    put("\r\n");
    passes = begin("Begin", flags);
    for (i = 0; i < passes; i++) {
        pass(i);
        plain("CommitChanges same", 65);
        plain("EndPass", 66);
    }
    plain("End", 67);
}

static void scenes(const char *source_name, const char *source, DWORD length, const char *changed) {
    void *errors = NULL;
    D3DXHANDLE technique = NULL, next = NULL;
    DWORD i, bytes;
    bytes = compile(source_name, source, length);
    if (bytes == 0) {
        return;
    }
    effect = NULL;
    said("D3DXCreateEffect", D3DXCreateEffect(&device, compiled, bytes, NULL, NULL, 0, NULL, &effect, &errors));
    if (effect == NULL) {
        return;
    }
    for (i = 0; i < 2; i++) {
        const char *const names[] = {"tex", "tex2"};
        D3DXHANDLE at = METHOD(effect, 9, NAMED_OF)(effect, NULL, names[i]);
        if (at != NULL) {
            METHOD(effect, 52, OBJECT_AT)(effect, at, &textures[i]);
        }
    }
    /* Begin の前の呼び出し。 */
    plain("End early", 67);
    plain("EndPass early", 66);
    plain("CommitChanges early", 65);
    said("BeginPass early", METHOD(effect, 64, PASS)(effect, 0));
    run("run 0", 0);
    run("run again", 0);
    run("run DONOTSAVESTATE", 1);
    run("run DONOTSAVESHADERSTATE", 2);
    run("run DONOTSAVESAMPLERSTATE", 4);
    /* 値を変えての CommitChanges と、順の外れた呼び出し。 */
    begin("Begin", 0);
    begin("Begin twice", 0);
    pass(0);
    said("BeginPass twice", METHOD(effect, 64, PASS)(effect, 1));
    set_float(changed, 4.0f);
    plain("CommitChanges changed", 65);
    plain("CommitChanges after", 65);
    plain("End inside", 67);
    plain("EndPass after End", 66);
    begin("Begin null", 1);
    said("BeginPass past", METHOD(effect, 64, PASS)(effect, 9));
    plain("End", 67);
    said("Begin no out", METHOD(effect, 63, BEGIN)(effect, NULL, 0));
    plain("End", 67);
    said("Validate", METHOD(effect, 60, CHOOSE)(effect, METHOD(effect, 59, CURRENT_OF)(effect)));
    said("Validate null", METHOD(effect, 60, CHOOSE)(effect, NULL));
    do {
        said("FindNextValidTechnique", METHOD(effect, 61, NEXT)(effect, technique, &next));
        handle("next", next);
        technique = next;
    } while (technique != NULL);
    plain("OnLostDevice", 69);
    plain("OnResetDevice", 70);
    line("Release", ((DWORD(WINAPI *)(void *))(*(void ***)effect)[2])(effect));
}

void entry(void) {
    (void)plain_font;
    (void)queried;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    page = 4;
    scenes("states effect", STATES_SOURCE, sizeof STATES_SOURCE - 1, "fog");
    scenes("fixed effect", FIXED_SOURCE, sizeof FIXED_SOURCE - 1, "fog");
    scenes("shaders effect", SHADERS_SOURCE, sizeof SHADERS_SOURCE - 1, "time");
    put("d3dxfxpass: end\r\n");
    ExitProcess(42);
}
