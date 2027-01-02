/*
 * 四つのテクセルをまとめて読む (Gather、gather4)。装置は「Microsoft Basic Render Driver」。
*/
#include "d3d11paint.h"

IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);

typedef DWORD(WINAPI *COMPILE)(const void *source, DWORD size, const char *name, const void *defines, void *include, const char *entry, const char *target, DWORD flags, DWORD more, void **code, void **errors);
typedef void *(WINAPI *BLOB_DATA)(void *blob);
typedef DWORD(WINAPI *BLOB_SIZE)(void *blob);

static const char SOURCE[] =
    "Texture2D t : register(t0); Texture2DArray a : register(t1); TextureCube c : register(t2); Texture2D<float> d : register(t3);\n"
    "SamplerState s : register(s0); SamplerComparisonState k : register(s1);\n"
    "struct IN { float4 p : SV_Position; float4 a : TEXCOORD0; };\n"
    "float4 red_(IN i) : SV_Target { return t.Gather(s, i.a.xy); }\n"
    "float4 moved_(IN i) : SV_Target { return t.Gather(s, i.a.xy, int2(-3, 2)); }\n"
    "float4 array_(IN i) : SV_Target { return a.Gather(s, float3(i.a.xy, i.a.x * 2)); }\n"
    "float4 cube_(IN i) : SV_Target { return c.Gather(s, float3(i.a.xy * 2 - 1, 0.7)); }\n"
    "float4 green_(IN i) : SV_Target { return t.GatherGreen(s, i.a.xy); }\n"
    "float4 blue_(IN i) : SV_Target { return t.GatherBlue(s, i.a.xy, int2(1, 1)); }\n"
    "float4 alpha_(IN i) : SV_Target { return t.GatherAlpha(s, i.a.xy); }\n"
    "float4 given_(IN i) : SV_Target { return t.Gather(s, i.a.xy, int2(i.p.xy) * 9 - 30); }\n"
    "float4 four_(IN i) : SV_Target { return t.GatherRed(s, i.a.xy, int2(0, 0), int2(2, 0), int2(0, 3), int2(-4, -5)); }\n"
    "float4 less_(IN i) : SV_Target { return d.GatherCmp(k, i.a.xy, 0.5); }\n"
    "float4 lessmoved_(IN i) : SV_Target { return d.GatherCmpRed(k, i.a.xy, i.a.y, int2(2, -1)); }\n"
    "float4 lessgiven_(IN i) : SV_Target { return d.GatherCmp(k, i.a.xy, 0.4, int2(i.p.xy) - 4); }\n";

/* 名前と、それを作れる一番古い版。 */
static const char *const PIXELS[] = {"red_", "moved_", "array_", "cube_", "green_", "blue_", "alpha_", "given_", "four_", "less_", "lessmoved_", "lessgiven_"};
static const DWORD OLDEST[] = {0, 0, 0, 0, 1, 1, 1, 1, 1, 1, 1, 1};
static const char *const VERSIONS[] = {"ps_4_1", "ps_5_0"};

static COMPILE compile;

static const void *build(const char *entry, const char *version, DWORD *size) {
    void *code = NULL, *errors = NULL;
    must(entry, compile(SOURCE, sizeof SOURCE - 1, NULL, NULL, NULL, entry, version, 0, 0, &code, &errors));
    *size = SLOT(BLOB_SIZE, code, 4)(code);
    return SLOT(BLOB_DATA, code, 3)(code);
}

void entry(void) {
    /* 折り返し・端・鏡・外の色。 */
    static const DWORD MODES[] = {1, 3, 2, 4};
    static DWORD texels[64 * 2], faces[64 * 6];
    static float depths[64];
    TEXTURE2 real = {8, 8, 1, 1, SMALL_REAL, 1, 0, USAGE_DEFAULT, BIND_SRV, 0, 0};
    INITIAL lone[1] = {{depths, 32, 0}};
    TEXTURE2 flat = {8, 8, 1, 1, BYTES, 1, 0, USAGE_DEFAULT, BIND_SRV, 0, 0};
    TEXTURE2 many = {8, 8, 1, 2, BYTES, 1, 0, USAGE_DEFAULT, BIND_SRV, 0, 0};
    TEXTURE2 cube = {8, 8, 1, 6, BYTES, 1, 0, USAGE_DEFAULT, BIND_SRV, 0, MISC_CUBE};
    INITIAL one[1] = {{texels, 32, 0}};
    INITIAL two[2] = {{texels, 32, 0}, {texels + 64, 32, 0}};
    INITIAL six[6];
    TARGET into;
    void *memory[4], *views[4], *pickers[2];
    DWORD at, mode, version, size;
    HANDLE library;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    open_paint();
    library = LoadLibraryA("d3dcompiler_47.dll");
    compile = (COMPILE)GetProcAddress(library, "D3DCompile");
    for (at = 0; at < MANY(texels); at++) {
        texels[at] = next() ^ (next() << 16);
    }
    for (at = 0; at < MANY(faces); at++) {
        faces[at] = next() ^ (next() << 16);
    }
    for (at = 0; at < MANY(depths); at++) {
        depths[at] = (float)(next() & 0xFF) / 255.0f;
    }
    for (at = 0; at < 6; at++) {
        six[at].memory = faces + 64 * at;
        six[at].pitch = 32;
        six[at].slice = 0;
    }
    memory[0] = texture(&flat, one);
    memory[1] = texture(&many, two);
    memory[2] = texture(&cube, six);
    memory[3] = texture(&real, lone);
    for (at = 0; at < 4; at++) {
        must("srv", DEV(MAKE_VIEW, DEVICE3_CREATE_SHADER_RESOURCE_VIEW)(device, memory[at], NULL, &views[at]));
    }
    into = target(8, 8, FLOATS);
    CTX(SLOTS_CALL, CONTEXT2_PS_SET_SHADER_RESOURCES)(context, 0, 4, views);
    for (mode = 0; mode < MANY(MODES); mode++) {
        DWORD address = MODES[mode];
        /* 外の色は赤 0.25、緑 0.5、青 0.75、アルファ 1。比べ方は小さい (D3D11_COMPARISON_LESS)。 */
        DWORD plain[13] = {0x15, address, address, address, 0, 1, 1, 0x3e800000, 0x3f000000, 0x3f400000, 0x3f800000, 0, 0x7F7FFFFF};
        DWORD compare[13] = {0x95, address, address, address, 0, 1, 2, 0x3e800000, 0x3f000000, 0x3f400000, 0x3f800000, 0, 0x7F7FFFFF};
        pickers[0] = state(DEVICE3_CREATE_SAMPLER_STATE, plain);
        pickers[1] = state(DEVICE3_CREATE_SAMPLER_STATE, compare);
        CTX(SLOTS_CALL, CONTEXT2_PS_SET_SAMPLERS)(context, 0, 2, pickers);
        put_value("mode", mode);
        done();
        for (version = 0; version < MANY(VERSIONS); version++) {
            put_value("version", version);
            done();
            for (at = 0; at < MANY(PIXELS); at++) {
                if (OLDEST[at] > version) {
                    continue;
                }
                const void *code = build(PIXELS[at], VERSIONS[version], &size);
                use(shader(code, size));
                clear(&into, 9, 9, 9, 9);
                whole(0.5f, -0.31f, -0.17f, 1.29f, 1.43f, 0, 0);
                show(PIXELS[at], &into, 1);
            }
        }
    }
    ExitProcess(42);
}
