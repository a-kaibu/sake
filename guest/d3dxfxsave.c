/*
 * 状態を保存する Begin の後の End が、装置のどの値を戻すか (本物の装置)。Begin と End の間に全ての値を書き換え、End の後で
 * 元に戻っている値を書く。
 */
#include "d3d9target.h"
#include "d3d9states.h"

IMPORT HRESULT WINAPI D3DXCreateEffect(void *device, const void *data, UINT length, const void *defines, void *include, DWORD flags, void *pool, void **effect, void **errors);
IMPORT HRESULT WINAPI D3DXCreateEffectCompiler(const char *, UINT, const void *, void *, DWORD, void **, void **);

typedef const void *(WINAPI *POINTER_OF)(void *);
typedef DWORD(WINAPI *SIZE_OF)(void *);
typedef HRESULT(WINAPI *COMPILE)(void *, DWORD, void **, void **);
typedef HRESULT(WINAPI *BEGIN)(void *, UINT *, DWORD);
typedef HRESULT(WINAPI *PASS)(void *, UINT);
typedef HRESULT(WINAPI *PLAIN)(void *);
typedef HRESULT(WINAPI *OBJECT)(void *, const char *, void *);

static const char NONE[] = "technique t { pass p { ZEnable = true; } }\n";

static const char FIXED[] =
    "texture tex; texture tex2; float4x4 world = {1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16}; float4 color = {0.25,0.5,0.75,1};\n"
    "technique t {\n"
    "  pass p0 { ZEnable = true; FillMode = 2; FogStart = 1.5; ClipPlaneEnable = 1; ColorOp[0] = Modulate; TexCoordIndex[3] = 1;\n"
    "    Sampler[1] = sampler_state { Texture = <tex>; MinFilter = Linear; }; Texture[4] = <tex2>;\n"
    "    WorldTransform[0] = <world>; ViewTransform = <world>; TextureTransform[2] = <world>; MaterialDiffuse = <color>;\n"
    "    LightType[1] = Directional; LightEnable[1] = true; FVF = XYZ; PatchSegments = 1.5; }\n"
    "  pass p1 { ZWriteEnable = false; ColorArg2[1] = Diffuse; AddressU[2] = Clamp; LightDiffuse[2] = <color>; } }\n";

static const char SHADERS[] =
    "float4 a : register(c10) = {1,2,3,4}; float4 k[3]; int n = 2; bool flag = true; texture tex;\n"
    "sampler s2 : register(s2) = sampler_state { Texture = <tex>; MinFilter = Linear; };\n"
    "sampler sv = sampler_state { Texture = <tex>; };\n"
    "float4 vs(float4 p : POSITION) : POSITION { float4 o = p + a + k[2]; [loop] for (int i = 0; i < n; i++) o += a;\n"
    "  if (flag) o += tex2Dlod(sv, p); return o; }\n"
    "float4 ps(float2 t : TEXCOORD0) : COLOR { float4 c = tex2D(s2, t) + k[1]; if (flag) c *= 2; return c; }\n"
    "technique t { pass p0 { VertexShader = compile vs_3_0 vs(); PixelShader = compile ps_3_0 ps();\n"
    "  VertexShaderConstantF[30] = <a>; PixelShaderConstantB[5] = <flag>; PixelShaderConstantI[3] = <n>; } }\n";

static const char PIXEL_ONLY[] = "float4 c; float4 ps() : COLOR { return c; }\n"
    "technique t { pass p { PixelShader = compile ps_2_0 ps(); } }\n";

static const DWORD VERTEX_CODE[] = {0xfffe0101, 0x0000001f, 0x80000000, 0x900f0000, 0x00000001, 0xc00f0000, 0x90e40000, 0x0000ffff};
static const DWORD PIXEL_CODE[] = {0xffff0200, 0x02000001, 0x800f0800, 0xa0e40000, 0x0000ffff};

static void *vertex_shader;
static void *pixel_shader;
static DWORD effect_data[4096];

static void dump(const char *name, DWORD count) {
    DWORD i, j;
    put(name);
    put("\r\n");
    for (i = 0; i < count; i += 8) {
        put("  ");
        for (j = i; j < i + 8 && j < count; j++) {
            put(" ");
            put_hex(effect_data[j]);
        }
        put("\r\n");
    }
}

static DWORD compile(const char *name, const char *source, DWORD length) {
    void *compiler = NULL, *errors = NULL, *made = NULL;
    const DWORD *from;
    DWORD i, count;
    line("compiler", D3DXCreateEffectCompiler(source, length, NULL, NULL, 0, &compiler, &errors));
    if (compiler == NULL) {
        return 0;
    }
    line("compile", SLOT(COMPILE, compiler, 59)(compiler, 0, &made, &errors));
    if (made == NULL) {
        return 0;
    }
    count = SLOT(SIZE_OF, made, 4)(made) / 4;
    from = SLOT(POINTER_OF, made, 3)(made);
    for (i = 0; i < count && i < 4096; i++) {
        effect_data[i] = from[i];
    }
    dump(name, count);
    return count * 4;
}

/* 装置の外の値: シェーダーと、頂点のサンプラーの 257 段目。 */
static void outside(DWORD which) {
    call1(92, which == 0 ? 0 : (DWORD)vertex_shader);
    call1(107, which == 0 ? 0 : (DWORD)pixel_shader);
    call3(DEVICE9_SET_SAMPLER_STATE, 257, 6, 1 + which);
    call3(DEVICE9_SET_SAMPLER_STATE, 257, 1, 1 + which);
    call2(DEVICE9_SET_TEXTURE, 257, (DWORD)textures[which]);
}

static void outside_after(const char *name) {
    void *vertex = NULL, *pixel = NULL, *texture = NULL;
    DWORD words[5];
    call1(93, (DWORD)&vertex);
    call1(108, (DWORD)&pixel);
    call3(DEVICE9_GET_SAMPLER_STATE, 257, 6, (DWORD)&words[2]);
    call3(DEVICE9_GET_SAMPLER_STATE, 257, 1, (DWORD)&words[3]);
    call2(DEVICE9_GET_TEXTURE, 257, (DWORD)&texture);
    words[0] = vertex == NULL ? 0 : (vertex == vertex_shader ? 1 : 2);
    words[1] = pixel == NULL ? 0 : (pixel == pixel_shader ? 1 : 2);
    words[4] = texture == NULL ? 0 : (texture == textures[0] ? 1 : (texture == textures[1] ? 2 : 3));
    d3d_words(name, 0, words, 5);
    if (vertex != NULL) {
        SLOT(CALL0, vertex, D3D9_RELEASE)(vertex);
    }
    if (pixel != NULL) {
        SLOT(CALL0, pixel, D3D9_RELEASE)(pixel);
    }
    if (texture != NULL) {
        SLOT(CALL0, texture, D3D9_RELEASE)(texture);
    }
}

static void refs(const char *name) {
    DWORD words[3];
    words[0] = count_of(dev);
    words[1] = count_of(textures[0]);
    words[2] = count_of(textures[1]);
    d3d_words(name, 0, words, 3);
}

static void passes(void *effect, UINT count) {
    UINT i;
    for (i = 0; i < count; i++) {
        line("BeginPass", SLOT(PASS, effect, 64)(effect, i));
        line("EndPass", SLOT(PLAIN, effect, 66)(effect));
    }
}

/* フラグ `flags` の Begin と End の間に全ての値を書き換え、次に全てのパスを通す。 */
static void restored(DWORD bytes, DWORD flags) {
    void *effect = NULL, *errors = NULL;
    UINT count = 0;
    line("flags", flags);
    give_all(0);
    outside(0);
    line("create", D3DXCreateEffect(dev, effect_data, bytes, NULL, NULL, 0, NULL, &effect, &errors));
    if (effect == NULL) {
        return;
    }
    SLOT(OBJECT, effect, 52)(effect, "tex", textures[0]);
    SLOT(OBJECT, effect, 52)(effect, "tex2", textures[1]);
    refs("made");
    line("Begin", SLOT(BEGIN, effect, 63)(effect, &count, flags));
    refs("begun");
    give_all(1);
    outside(1);
    line("End", SLOT(PLAIN, effect, 67)(effect));
    same_as("untouched", values[0], values[1]);
    outside_after("untouched.outside");
    give_all(0);
    outside(0);
    line("Begin", SLOT(BEGIN, effect, 63)(effect, &count, flags));
    passes(effect, count);
    line("End", SLOT(PLAIN, effect, 67)(effect));
    same_as("passed", values[0], values[1]);
    outside_after("passed.outside");
    refs("ended");
    line("Release", SLOT(CALL0, effect, D3D9_RELEASE)(effect));
    refs("released");
}

/* 一度目の Begin が状態を保存しないときと、二度目で変えるとき。 */
static void changed_flags(DWORD bytes, DWORD first, DWORD second) {
    void *effect = NULL, *errors = NULL;
    UINT count = 0;
    line("first", first);
    line("second", second);
    give_all(0);
    outside(0);
    D3DXCreateEffect(dev, effect_data, bytes, NULL, NULL, 0, NULL, &effect, &errors);
    if (effect == NULL) {
        return;
    }
    SLOT(OBJECT, effect, 52)(effect, "tex", textures[0]);
    line("Begin", SLOT(BEGIN, effect, 63)(effect, &count, first));
    line("End", SLOT(PLAIN, effect, 67)(effect));
    refs("first.refs");
    line("Begin", SLOT(BEGIN, effect, 63)(effect, &count, second));
    give_all(1);
    outside(1);
    line("End", SLOT(PLAIN, effect, 67)(effect));
    same_as("second", values[0], values[1]);
    outside_after("second.outside");
    refs("second.refs");
    line("Release", SLOT(CALL0, effect, D3D9_RELEASE)(effect));
}

static void one(const char *name, const char *source, DWORD length) {
    static const DWORD flags[] = {0, 1, 2, 4, 6};
    DWORD bytes = compile(name, source, length), i;
    if (bytes == 0) {
        return;
    }
    for (i = 0; i < 5; i++) {
        restored(bytes, flags[i]);
    }
    changed_flags(bytes, 1, 0);
    changed_flags(bytes, 6, 0);
    changed_flags(bytes, 0, 6);
}

void entry(void) {
    static const DWORD lists[2][6] = {
        {0x00000000u, 0x00000002u, 0x000C0000u, 0x000A0004u, 0xFFu, 0x11u},
        {0x00000000u, 0x00000002u, 0x000C0000u, 0x00050001u, 0xFFu, 0x11u},
    };
    static const DWORD colors[256];
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3dxfxsave: start\r\n");
    open_device(64, 48);
    for (i = 0; i < 2; i++) {
        textures[i] = texture_of(16, 16, 0, D3DFMT_X8R8G8B8, MANAGED);
        SLOT(CALL6, dev, DEVICE9_CREATE_VERTEX_BUFFER)(dev, 112, 0, 0, MANAGED, (DWORD)&buffers[i], 0);
        SLOT(CALL6, dev, DEVICE9_CREATE_INDEX_BUFFER)(dev, 112, 0, 101, MANAGED, (DWORD)&indices[i], 0);
        call2(DEVICE9_CREATE_VERTEX_DECLARATION, (DWORD)lists[i], (DWORD)&declarations[i]);
        call2(DEVICE9_SET_PALETTE_ENTRIES, i + 1, (DWORD)colors);
    }
    call2(91, (DWORD)VERTEX_CODE, (DWORD)&vertex_shader);
    call2(106, (DWORD)PIXEL_CODE, (DWORD)&pixel_shader);
    give_all(0);
    line("values", take_all(values[0]));
    give_all(1);
    take_all(values[1]);
    one("none", NONE, sizeof NONE - 1);
    one("fixed", FIXED, sizeof FIXED - 1);
    one("shaders", SHADERS, sizeof SHADERS - 1);
    one("pixel", PIXEL_ONLY, sizeof PIXEL_ONLY - 1);
    put("d3dxfxsave: end\r\n");
    ExitProcess(42);
}
