/*
 * テクスチャの大きさを読む (GetDimensions、resinfo)。装置は「Microsoft Basic Render Driver」。
*/
#include "d3d11paint.h"

IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);

typedef DWORD(WINAPI *COMPILE)(const void *source, DWORD size, const char *name, const void *defines, void *include, const char *entry, const char *target, DWORD flags, DWORD more, void **code, void **errors);
typedef void *(WINAPI *BLOB_DATA)(void *blob);
typedef DWORD(WINAPI *BLOB_SIZE)(void *blob);
typedef struct { DWORD width, height, depth, mips, format, usage, bind, cpu, misc; } TEXTURE3;

static const char SOURCE[] =
    "Texture1D a : register(t0); Texture1DArray b : register(t1); Texture2D c : register(t2);\n"
    "Texture2DArray d : register(t3); Texture3D e : register(t4); TextureCube f : register(t5);\n"
    "Texture2D g : register(t6); Texture2D none : register(t7);\n"
    "float4 one(float4 p : SV_Position) : SV_Target { uint w, n; a.GetDimensions(uint(p.x), w, n); return float4(w, n, 7, 7); }\n"
    "float4 ones(float4 p : SV_Position) : SV_Target { uint w, s, n; b.GetDimensions(uint(p.x), w, s, n); return float4(w, s, n, 7); }\n"
    "float4 two(float4 p : SV_Position) : SV_Target { uint w, h, n; c.GetDimensions(uint(p.x), w, h, n); return float4(w, h, n, 7); }\n"
    "float4 twos(float4 p : SV_Position) : SV_Target { uint w, h, s, n; d.GetDimensions(uint(p.x), w, h, s, n); return float4(w, h, s, n); }\n"
    "float4 deep(float4 p : SV_Position) : SV_Target { uint w, h, s, n; e.GetDimensions(uint(p.x), w, h, s, n); return float4(w, h, s, n); }\n"
    "float4 cube(float4 p : SV_Position) : SV_Target { uint w, h, n; f.GetDimensions(uint(p.x), w, h, n); return float4(w, h, n, 7); }\n"
    "float4 part(float4 p : SV_Position) : SV_Target { uint w, h, n; g.GetDimensions(uint(p.x), w, h, n); return float4(w, h, n, 7); }\n"
    "float4 empty(float4 p : SV_Position) : SV_Target { uint w, h, n; none.GetDimensions(uint(p.x), w, h, n); return float4(w, h, n, 7); }\n"
    "float4 reals(float4 p : SV_Position) : SV_Target { float w, h, s, n; e.GetDimensions(uint(p.x), w, h, s, n); return float4(w, h, s, n); }\n"
    "float4 inverse(float4 p : SV_Position) : SV_Target { float w, h, s, n; e.GetDimensions(uint(p.x), w, h, s, n); return float4(1 / w, 1 / h, 1 / s, n); }\n"
    "float4 turned(float4 p : SV_Position) : SV_Target { float w, h, s, n; d.GetDimensions(uint(p.x), w, h, s, n); return float4(1 / w, 1 / h, s, n); }\n"
    "float4 flipped(float4 p : SV_Position) : SV_Target { float w, s, n; b.GetDimensions(uint(p.x), w, s, n); return float4(1 / w, s, n, 7); }\n"
    "float4 hollow(float4 p : SV_Position) : SV_Target { float w, h, n; none.GetDimensions(uint(p.x), w, h, n); return float4(1 / w, 1 / h, n, 7); }\n"
    "float4 plain(float4 p : SV_Position) : SV_Target { float w, h; c.GetDimensions(w, h); return float4(w, h, p.x, 7); }\n";

static const char *const PIXELS[] = {"one", "ones", "two", "twos", "deep", "cube", "part", "empty", "reals", "inverse", "plain", "turned", "flipped", "hollow"};
static const char *const VERSIONS[] = {"ps_4_0", "ps_5_0"};

static COMPILE compile;

static const void *build(const char *entry, const char *version, DWORD *size) {
    void *code = NULL, *errors = NULL;
    must(entry, compile(SOURCE, sizeof SOURCE - 1, NULL, NULL, NULL, entry, version, 0, 0, &code, &errors));
    *size = SLOT(BLOB_SIZE, code, 4)(code);
    return SLOT(BLOB_DATA, code, 3)(code);
}

void entry(void) {
    TEXTURE2 flat = {12, 5, 3, 1, BYTES, 1, 0, USAGE_DEFAULT, BIND_SRV, 0, 0};
    TEXTURE2 many = {12, 5, 3, 7, BYTES, 1, 0, USAGE_DEFAULT, BIND_SRV, 0, 0};
    TEXTURE2 faces = {16, 16, 5, 6, BYTES, 1, 0, USAGE_DEFAULT, BIND_SRV, 0, MISC_CUBE};
    /* 幅、段、並びの数、形式、使い方、結び付け。 */
    DWORD line1[8] = {20, 3, 1, BYTES, USAGE_DEFAULT, BIND_SRV, 0, 0};
    DWORD lines[8] = {20, 5, 9, BYTES, USAGE_DEFAULT, BIND_SRV, 0, 0};
    TEXTURE3 volume = {24, 10, 6, 4, BYTES, USAGE_DEFAULT, BIND_SRV, 0, 0};
    /* 2D の絵の 1 段目から 2 段だけの見方。 */
    DWORD narrow[5] = {BYTES, 4, 1, 2, 0};
    void *made[6], *views[8] = {0};
    TARGET into;
    DWORD at, version, size;
    HANDLE library;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    open_paint();
    library = LoadLibraryA("d3dcompiler_47.dll");
    compile = (COMPILE)GetProcAddress(library, "D3DCompile");
    must("texture1d", DEV(MAKE_DATA, DEVICE3_CREATE_TEXTURE_1D)(device, line1, NULL, &made[0]));
    must("texture1ds", DEV(MAKE_DATA, DEVICE3_CREATE_TEXTURE_1D)(device, lines, NULL, &made[1]));
    made[2] = texture(&flat, NULL);
    made[3] = texture(&many, NULL);
    must("texture3d", DEV(MAKE_DATA, DEVICE3_CREATE_TEXTURE_3D)(device, &volume, NULL, &made[4]));
    made[5] = texture(&faces, NULL);
    for (at = 0; at < 6; at++) {
        must("srv", DEV(MAKE_VIEW, DEVICE3_CREATE_SHADER_RESOURCE_VIEW)(device, made[at], NULL, &views[at]));
    }
    must("narrow", DEV(MAKE_VIEW, DEVICE3_CREATE_SHADER_RESOURCE_VIEW)(device, made[2], narrow, &views[6]));
    into = target(8, 1, FLOATS);
    CTX(SLOTS_CALL, CONTEXT2_PS_SET_SHADER_RESOURCES)(context, 0, 8, views);
    for (version = 0; version < MANY(VERSIONS); version++) {
        put_value("version", version);
        done();
        for (at = 0; at < MANY(PIXELS); at++) {
            const void *code = build(PIXELS[at], VERSIONS[version], &size);
            use(shader(code, size));
            clear(&into, 9, 9, 9, 9);
            whole(0.5f, 0, 0, 1, 1, 0, 0);
            show(PIXELS[at], &into, 1);
        }
    }
    ExitProcess(42);
}
