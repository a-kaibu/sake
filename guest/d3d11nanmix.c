/*
 * 非数と無限大を含むテクスチャの標本の答え。どのテクセルと段が混ざるか、どの非数が残るか。装置は「Microsoft Basic Render Driver」。
 */
#include "d3d11paint.h"

IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);

typedef DWORD(WINAPI *COMPILE)(const void *source, DWORD size, const char *name, const void *defines, void *include, const char *entry, const char *target, DWORD flags, DWORD more, void **code, void **errors);
typedef void *(WINAPI *BLOB_DATA)(void *blob);
typedef DWORD(WINAPI *BLOB_SIZE)(void *blob);
typedef struct { DWORD width, height, depth, mips, format, usage, bind, cpu, misc; } TEXTURE3;

static const char SOURCE[] =
    "Texture2D<float4> t : register(t0); SamplerState s : register(s0);\n"
    "float4 spread_(float4 p : SV_Position) : SV_Target {\n"
    "  uint i = uint(p.x) + 16 * uint(p.y);\n"
    "  float2 at = float2((i * 5 + i / 16 * 3) % 32, (i * 7 + i / 8) % 32) / 32.0;\n"
    "  return t.SampleLevel(s, at, (i % 9) * 0.25);\n"
    "}\n";

static COMPILE compile;
static DWORD pool[256];

static const void *build(const char *entry, const char *target, DWORD *size) {
    void *code = NULL, *errors = NULL;
    must(entry, compile(SOURCE, sizeof SOURCE - 1, NULL, NULL, NULL, entry, target, 0, 0, &code, &errors));
    *size = SLOT(BLOB_SIZE, code, 4)(code);
    return SLOT(BLOB_DATA, code, 3)(code);
}

/* 大きさ 4x4・段 3。およそ 6 テクセル要素に一つが非数か無限大。非数の仮数は段・列と行・要素で違う。 */
static void *scattered(DWORD start) {
    TEXTURE2 desc = {4, 4, 3, 1, 2, 1, 0, USAGE_DEFAULT, BIND_SRV, 0, 0};
    INITIAL data[3];
    DWORD at = 0, mip, x, y, part;
    void *view = NULL;
    seed = start;
    for (mip = 0; mip < 3; mip++) {
        DWORD edge = 4 >> mip;
        data[mip].memory = pool + at;
        data[mip].pitch = edge * 16;
        data[mip].slice = edge * edge * 16;
        for (y = 0; y < edge; y++) {
            for (x = 0; x < edge; x++) {
                for (part = 0; part < 4; part++) {
                    DWORD chance = (next() >> 3) % 24;
                    DWORD finite = 0x3f800000 + (next() & 0x7fffff);
                    pool[at++] = chance < 3 ? 0x7fc00000 | mip << 12 | (y * 4 + x) << 4 | part : chance == 3 ? 0x7f800000 : chance == 4 ? 0xff800000 : finite;
                }
            }
        }
    }
    must("srv", DEV(MAKE_VIEW, DEVICE3_CREATE_SHADER_RESOURCE_VIEW)(device, texture(&desc, data), NULL, &view));
    return view;
}

/* 大きさ `width` x `height`・段 1 の、無限大と非数を並べたテクスチャ。テクセル i の要素は +∞・-∞・1・非数を i だけ回した並び。 */
static void *lone(DWORD width, DWORD height) {
    TEXTURE2 desc = {width, height, 1, 1, 2, 1, 0, USAGE_DEFAULT, BIND_SRV, 0, 0};
    INITIAL data[1];
    DWORD x, part;
    void *view = NULL;
    static const DWORD VALUES[] = {0x7f800000, 0xff800000, 0x3f800000, 0x7fc00100};
    for (x = 0; x < width * height; x++) {
        for (part = 0; part < 4; part++) {
            pool[x * 4 + part] = VALUES[(x + part) % 4];
        }
    }
    data[0].memory = pool;
    data[0].pitch = width * 16;
    data[0].slice = width * height * 16;
    must("srv", DEV(MAKE_VIEW, DEVICE3_CREATE_SHADER_RESOURCE_VIEW)(device, texture(&desc, data), NULL, &view));
    return view;
}

void entry(void) {
    static const DWORD FILTERS[] = {0x15, 0x14, 0x11, 0x10, 0x04, 0x01, 0x00, 0x55};
    static const char *const NAMES[] = {"f15", "f14", "f11", "f10", "f04", "f01", "f00", "f55"};
    static DWORD SAMPLER[13] = {0, 1, 1, 1, 0, 4, 1, 0, 0, 0, 0, 0, 0x7f7fffff};
    void *samplers[8], *spread, *view;
    TARGET to;
    HANDLE module;
    const void *code;
    DWORD size, filter, start;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d11nanmix: start\r\n");
    open_paint();
    module = LoadLibraryA("d3dcompiler_47.dll");
    compile = (COMPILE)GetProcAddress(module, "D3DCompile");
    code = build("spread_", "ps_4_0", &size);
    spread = shader(code, size);
    for (filter = 0; filter < MANY(FILTERS); filter++) {
        SAMPLER[0] = FILTERS[filter];
        must("sampler", DEV(MAKE, DEVICE3_CREATE_SAMPLER_STATE)(device, SAMPLER, &samplers[filter]));
    }
    to = target(16, 4, 2);
    for (start = 1; start <= 3; start++) {
        view = scattered(start);
        CTX(SLOTS_CALL, CONTEXT2_PS_SET_SHADER_RESOURCES)(context, 0, 1, &view);
        for (filter = 0; filter < MANY(FILTERS); filter++) {
            CTX(SLOTS_CALL, CONTEXT2_PS_SET_SAMPLERS)(context, 0, 1, &samplers[filter]);
            clear(&to, 7, 7, 7, 7);
            use(spread);
            whole(0.5f, 0, 0, 1, 1, 0, 0);
            show(NAMES[filter], &to, 1);
        }
    }
    for (start = 0; start < 3; start++) {
        static const DWORD SIZES[3][2] = {{1, 1}, {4, 1}, {1, 4}};
        view = lone(SIZES[start][0], SIZES[start][1]);
        CTX(SLOTS_CALL, CONTEXT2_PS_SET_SHADER_RESOURCES)(context, 0, 1, &view);
        for (filter = 0; filter < MANY(FILTERS); filter++) {
            CTX(SLOTS_CALL, CONTEXT2_PS_SET_SAMPLERS)(context, 0, 1, &samplers[filter]);
            clear(&to, 7, 7, 7, 7);
            use(spread);
            whole(0.5f, 0, 0, 1, 1, 0, 0);
            show("lone", &to, 1);
        }
    }
    put("d3d11nanmix: end\r\n");
    ExitProcess(42);
}
