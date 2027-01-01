/*
 * ずれ (int2・int3 の offset) のある標本。装置は「Microsoft Basic Render Driver」。
 */
#include "d3d11paint.h"

IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);

typedef DWORD(WINAPI *COMPILE)(const void *source, DWORD size, const char *name, const void *defines, void *include, const char *entry, const char *target, DWORD flags, DWORD more, void **code, void **errors);
typedef void *(WINAPI *BLOB_DATA)(void *blob);
typedef DWORD(WINAPI *BLOB_SIZE)(void *blob);
typedef struct { DWORD width, height, depth, mips, format, usage, bind, cpu, misc; } TEXTURE3;

static const char SOURCE[] =
    "Texture2D t : register(t0); Texture3D v : register(t1); SamplerState s : register(s0);\n"
    "struct IN { float4 p : SV_Position; float4 a : TEXCOORD0; };\n"
    "float4 near_(IN i) : SV_Target { return t.Sample(s, i.a.xy, int2(-1, 2)); }\n"
    "float4 level_(IN i) : SV_Target { return t.SampleLevel(s, i.a.xy, 1.3, int2(7, -8)); }\n"
    "float4 grad_(IN i) : SV_Target { return t.SampleGrad(s, i.a.xy, float2(0.3, 0), float2(0, 0.3), int2(3, 1)); }\n"
    "float4 bias_(IN i) : SV_Target { return t.SampleBias(s, i.a.xy * 2, 0.7, int2(-4, -4)); }\n"
    "float4 volume_(IN i) : SV_Target { return v.Sample(s, float3(i.a.xy, i.a.x * 0.5 + 0.1), int3(1, -2, 1)); }\n";

static const char *const PIXELS[] = {"near_", "level_", "grad_", "bias_", "volume_"};

static COMPILE compile;

static const void *build(const char *entry, DWORD *size) {
    void *code = NULL, *errors = NULL;
    must(entry, compile(SOURCE, sizeof SOURCE - 1, NULL, NULL, NULL, entry, "ps_4_0", 0, 0, &code, &errors));
    *size = SLOT(BLOB_SIZE, code, 4)(code);
    return SLOT(BLOB_DATA, code, 3)(code);
}

void entry(void) {
    /* 点・線形の順の、折り返し・端・鏡・外の色。 */
    static const DWORD MODES[][2] = {{0, 1}, {0x15, 1}, {0x15, 3}, {0x15, 2}, {0x15, 4}, {0, 4}};
    static DWORD texels[64 + 16 + 4 + 1], cube[64 + 8 + 1];
    TEXTURE2 desc = {8, 8, 4, 1, BYTES, 1, 0, USAGE_DEFAULT, BIND_SRV, 0, 0};
    TEXTURE3 volume = {4, 4, 4, 3, BYTES, USAGE_DEFAULT, BIND_SRV, 0, 0};
    INITIAL data[4] = {{texels, 32, 0}, {texels + 64, 16, 0}, {texels + 80, 8, 0}, {texels + 84, 4, 0}};
    INITIAL solid[3] = {{cube, 16, 64}, {cube + 64, 8, 16}, {cube + 72, 4, 4}};
    TARGET into;
    void *memory, *views[2], *deep = NULL;
    DWORD at, mode, size;
    HANDLE library;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    open_paint();
    library = LoadLibraryA("d3dcompiler_47.dll");
    compile = (COMPILE)GetProcAddress(library, "D3DCompile");
    for (at = 0; at < MANY(texels); at++) {
        texels[at] = next() * 0x101u;
    }
    for (at = 0; at < MANY(cube); at++) {
        cube[at] = next() * 0x101u;
    }
    memory = texture(&desc, data);
    must("srv", DEV(MAKE_VIEW, DEVICE3_CREATE_SHADER_RESOURCE_VIEW)(device, memory, NULL, &views[0]));
    must("texture3d", DEV(MAKE_DATA, DEVICE3_CREATE_TEXTURE_3D)(device, &volume, solid, &deep));
    must("srv3d", DEV(MAKE_VIEW, DEVICE3_CREATE_SHADER_RESOURCE_VIEW)(device, deep, NULL, &views[1]));
    into = target(8, 8, FLOATS);
    CTX(SLOTS_CALL, CONTEXT2_PS_SET_SHADER_RESOURCES)(context, 0, 2, views);
    for (mode = 0; mode < MANY(MODES); mode++) {
        DWORD address = MODES[mode][1];
        /* 外の色は赤 0.25、緑 0.5、青 0.75、アルファ 1。 */
        DWORD desc3[13] = {MODES[mode][0], address, address, address, 0, 1, 1, 0x3e800000, 0x3f000000, 0x3f400000, 0x3f800000, 0, 0x7F7FFFFF};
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
