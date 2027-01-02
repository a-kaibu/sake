/*
 * 1D のテクスチャと並びの比べる標本 (SampleCmp と SampleCmpLevelZero)。装置は「Microsoft Basic Render Driver」。
*/
#include "d3d11paint.h"

IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);

typedef DWORD(WINAPI *COMPILE)(const void *source, DWORD size, const char *name, const void *defines, void *include, const char *entry, const char *target, DWORD flags, DWORD more, void **code, void **errors);
typedef void *(WINAPI *BLOB_DATA)(void *blob);
typedef DWORD(WINAPI *BLOB_SIZE)(void *blob);

static const char SOURCE[] =
    "Texture1D<float> t : register(t0); Texture1DArray<float> a : register(t1); SamplerComparisonState k : register(s0);\n"
    "struct IN { float4 p : SV_Position; float4 a : TEXCOORD0; };\n"
    "float4 plain_(IN i) : SV_Target { return t.SampleCmp(k, i.a.x, i.a.y); }\n"
    "float4 zero_(IN i) : SV_Target { return t.SampleCmpLevelZero(k, i.a.x, i.a.y); }\n"
    "float4 moved_(IN i) : SV_Target { return t.SampleCmp(k, i.a.x * 3, 0.4, -3); }\n"
    "float4 zeromoved_(IN i) : SV_Target { return t.SampleCmpLevelZero(k, i.a.x, 0.6, 5); }\n"
    "float4 array_(IN i) : SV_Target { return a.SampleCmp(k, float2(i.a.x, i.a.y * 3), i.a.x * 0.5); }\n"
    "float4 arrayzero_(IN i) : SV_Target { return a.SampleCmpLevelZero(k, float2(i.a.x, i.a.y * 3), 0.5); }\n"
    "float4 arraymoved_(IN i) : SV_Target { return a.SampleCmpLevelZero(k, float2(i.a.x * 2, 1.5), i.a.y, 2); }\n";

static const char *const PIXELS[] = {"plain_", "zero_", "moved_", "zeromoved_", "array_", "arrayzero_", "arraymoved_"};

static COMPILE compile;

static const void *build(const char *entry, DWORD *size) {
    void *code = NULL, *errors = NULL;
    must(entry, compile(SOURCE, sizeof SOURCE - 1, NULL, NULL, NULL, entry, "ps_4_1", 0, 0, &code, &errors));
    *size = SLOT(BLOB_SIZE, code, 4)(code);
    return SLOT(BLOB_DATA, code, 3)(code);
}

void entry(void) {
    /* 取り方 (点、線形、段の間も線形)、折り返し方、比べ方。 */
    static const DWORD MODES[][3] = {{0x80, 1, 2}, {0x94, 1, 2}, {0x95, 1, 4}, {0x95, 3, 5}, {0x94, 2, 7}, {0x94, 4, 4}, {0x80, 4, 3}, {0x94, 3, 6}, {0x95, 1, 1}, {0x95, 1, 8}};
    static float texels[3 * 32];
    /* 幅、段の数、並びの数、形式、使い方、結び付け。 */
    DWORD lone[8] = {16, 4, 1, SMALL_REAL, USAGE_DEFAULT, BIND_SRV, 0, 0};
    DWORD many[8] = {16, 4, 3, SMALL_REAL, USAGE_DEFAULT, BIND_SRV, 0, 0};
    static const DWORD STARTS[] = {0, 16, 24, 28};
    INITIAL data[12];
    TARGET into;
    void *made[2], *views[2];
    DWORD at, mode, size;
    HANDLE library;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    open_paint();
    library = LoadLibraryA("d3dcompiler_47.dll");
    compile = (COMPILE)GetProcAddress(library, "D3DCompile");
    for (at = 0; at < MANY(texels); at++) {
        texels[at] = (float)(next() & 0xFF) / 255.0f;
    }
    for (at = 0; at < 12; at++) {
        data[at].memory = texels + (at / 4) * 32 + STARTS[at % 4];
        data[at].pitch = 64;
        data[at].slice = 0;
    }
    must("texture1d", DEV(MAKE_DATA, DEVICE3_CREATE_TEXTURE_1D)(device, lone, data, &made[0]));
    must("texture1ds", DEV(MAKE_DATA, DEVICE3_CREATE_TEXTURE_1D)(device, many, data, &made[1]));
    for (at = 0; at < 2; at++) {
        must("srv", DEV(MAKE_VIEW, DEVICE3_CREATE_SHADER_RESOURCE_VIEW)(device, made[at], NULL, &views[at]));
    }
    into = target(8, 8, FLOATS);
    CTX(SLOTS_CALL, CONTEXT2_PS_SET_SHADER_RESOURCES)(context, 0, 2, views);
    for (mode = 0; mode < MANY(MODES); mode++) {
        DWORD address = MODES[mode][1];
        /* 外の色は赤 0.25、緑 0.5、青 0.75、アルファ 1。 */
        DWORD desc3[13] = {MODES[mode][0], address, address, address, 0, 1, MODES[mode][2], 0x3e800000, 0x3f000000, 0x3f400000, 0x3f800000, 0, 0x7F7FFFFF};
        void *sampler = state(DEVICE3_CREATE_SAMPLER_STATE, desc3);
        CTX(SLOTS_CALL, CONTEXT2_PS_SET_SAMPLERS)(context, 0, 1, &sampler);
        put_value("mode", mode);
        done();
        for (at = 0; at < MANY(PIXELS); at++) {
            const void *code = build(PIXELS[at], &size);
            use(shader(code, size));
            clear(&into, 9, 9, 9, 9);
            whole(0.5f, -0.31f, -0.17f, 1.29f, 1.43f, 0, 0);
            show(PIXELS[at], &into, 1);
        }
    }
    ExitProcess(42);
}
