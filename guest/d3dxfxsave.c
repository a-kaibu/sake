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

#define PS(body) "float4 c; int n = 2; bool b = true; float4 ps() : COLOR { float4 o = c; " body " return o; }\n"
#define ONE(states) "technique t { pass p { " states " } }\n"
#define LOOPS "[loop] for (int i = 0; i < n; i++) o += c; [branch] if (b) o *= 2;"
static const char PS20[] = PS("") ONE("PixelShader = compile ps_2_0 ps();");
static const char PS30[] = PS(LOOPS) ONE("PixelShader = compile ps_3_0 ps();");
static const char PS_F[] = PS(LOOPS) ONE("PixelShader = compile ps_3_0 ps(); PixelShaderConstantF[8] = <c>;");
static const char PS_B[] = PS(LOOPS) ONE("PixelShader = compile ps_3_0 ps(); PixelShaderConstantB[5] = <b>;");
static const char PS_AFTER[] = PS(LOOPS) ONE("PixelShaderConstantF[8] = <c>; PixelShader = compile ps_3_0 ps();");
static const char VS30[] = "float4 a : register(c10); int n = 2; bool b = true; float s = 2;\n"
    "float4 vs(float4 p : POSITION) : POSITION { float4 o = p + a + s * 3; [loop] for (int i = 0; i < n; i++) o += a;\n"
    "  [branch] if (b) o *= 2; return o; }\n" ONE("VertexShader = compile vs_3_0 vs();");
static const char ONLY_STATES[] = "float4 c = {1,2,3,4}; int n = 2; bool b = true;\n"
    ONE("VertexShaderConstantF[8] = <c>; PixelShaderConstantI[2] = <n>; PixelShaderConstantB[3] = <b>;");
static const char SAMPLED[] = ONE("MinFilter[3] = Linear;");
static const char STAGED[] = ONE("ColorOp[2] = Modulate;");
static const char TEXTURED[] = "texture tex;\n" ONE("Texture[3] = <tex>;");
static const char SAMPLERS[] = "texture tex; texture tex2;\n"
    "sampler s2 : register(s2) = sampler_state { Texture = <tex>; MinFilter = Linear; };\n"
    "sampler sv = sampler_state { Texture = <tex2>; MinFilter = Linear; };\n"
    "float4 vs(float4 p : POSITION) : POSITION { return p + tex2Dlod(sv, p); }\n"
    "float4 ps(float2 t : TEXCOORD0) : COLOR { return tex2D(s2, t); }\n"
    ONE("VertexShader = compile vs_3_0 vs(); PixelShader = compile ps_3_0 ps();");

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

static void *created_effect(DWORD bytes) {
    void *effect = NULL, *errors = NULL;
    D3DXCreateEffect(dev, effect_data, bytes, NULL, NULL, 0, NULL, &effect, &errors);
    if (effect != NULL) {
        SLOT(OBJECT, effect, 52)(effect, "tex", textures[0]);
        SLOT(OBJECT, effect, 52)(effect, "tex2", textures[1]);
    }
    return effect;
}

/* Begin と End の一回。`run` はパスを通すか、そうでなければ全ての値を書き換える。 */
static void round_of(void *effect, const char *name, int run) {
    UINT count = 0;
    give_all(0);
    outside(0);
    line("Begin", SLOT(BEGIN, effect, 63)(effect, &count, 0));
    if (run) {
        passes(effect, count);
    } else {
        give_all(1);
        outside(1);
    }
    line("End", SLOT(PLAIN, effect, 67)(effect));
    refs("refs");
    same_as(name, values[0], values[1]);
    outside_after("outside");
}

static void one(const char *name, const char *source, DWORD length) {
    DWORD bytes = compile(name, source, length);
    void *effect;
    if (bytes == 0 || (effect = created_effect(bytes)) == NULL) {
        return;
    }
    round_of(effect, "first", 0);
    round_of(effect, "passed", 1);
    round_of(effect, "again", 0);
    round_of(effect, "repassed", 1);
    line("Release", SLOT(CALL0, effect, D3D9_RELEASE)(effect));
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
    one("ps20", PS20, sizeof PS20 - 1);
    one("ps30", PS30, sizeof PS30 - 1);
    one("ps_f", PS_F, sizeof PS_F - 1);
    one("ps_b", PS_B, sizeof PS_B - 1);
    one("ps_after", PS_AFTER, sizeof PS_AFTER - 1);
    one("vs30", VS30, sizeof VS30 - 1);
    one("only_states", ONLY_STATES, sizeof ONLY_STATES - 1);
    one("sampled", SAMPLED, sizeof SAMPLED - 1);
    one("staged", STAGED, sizeof STAGED - 1);
    one("textured", TEXTURED, sizeof TEXTURED - 1);
    one("samplers", SAMPLERS, sizeof SAMPLERS - 1);
    put("d3dxfxsave: end\r\n");
    ExitProcess(42);
}
