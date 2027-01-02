/*
 * 画素の段で読むバッファ (型のある・構造の・生の) と、その大きさの問い (bufinfo)。装置は「Microsoft Basic Render Driver」。
*/
#include "d3d11paint.h"

IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);

typedef DWORD(WINAPI *COMPILE)(const void *source, DWORD size, const char *name, const void *defines, void *include, const char *entry, const char *target, DWORD flags, DWORD more, void **code, void **errors);
typedef void *(WINAPI *BLOB_DATA)(void *blob);
typedef DWORD(WINAPI *BLOB_SIZE)(void *blob);

static const char SOURCE[] =
    "struct PAIR { float2 first; uint second; };\n"
    "Buffer<float4> t : register(t0); Buffer<uint4> u : register(t1); StructuredBuffer<PAIR> r : register(t2); ByteAddressBuffer b : register(t3); Buffer<int4> s : register(t4);\n"
    "struct IN { float4 p : SV_Position; float4 a : TEXCOORD0; };\n"
    "int at(IN i) { return int(i.p.x) + int(i.p.y) * 8 - 3; }\n"
    "float4 typed_(IN i) : SV_Target { return t.Load(at(i)); }\n"
    "float4 swizzled_(IN i) : SV_Target { return t[at(i)].wzyx; }\n"
    "uint4 whole_(IN i) : SV_Target { return u.Load(at(i)); }\n"
    "int4 signed_(IN i) : SV_Target { return s.Load(at(i)); }\n"
    "uint4 pair_(IN i) : SV_Target { PAIR p = r[at(i)]; return uint4(asuint(p.first), p.second, asuint(p.first.y)); }\n"
    "uint4 raw_(IN i) : SV_Target { return b.Load4(at(i) * 4); }\n"
    "uint4 byte_(IN i) : SV_Target { return uint4(b.Load(at(i) * 4 + 4), b.Load2(at(i) * 8), 7); }\n"
    "uint4 count_(IN i) : SV_Target { uint a, c, d, e, f; t.GetDimensions(a); u.GetDimensions(c); r.GetDimensions(d, e); b.GetDimensions(f); return uint4(a + c * 256, d, e, f); }\n"
    "uint4 signedcount_(IN i) : SV_Target { uint a; s.GetDimensions(a); return uint4(a, a * 2, 0, 1); }\n";

static const char *const PIXELS[] = {"typed_", "swizzled_", "whole_", "signed_", "pair_", "raw_", "byte_", "count_", "signedcount_"};
/* 描く先の形: 小数 (2)、符号の無い整数 (3)、符号のある整数 (4)。 */
static const DWORD INTO[] = {0, 0, 1, 2, 1, 1, 1, 1, 1};

static COMPILE compile;

static const void *build(const char *entry, DWORD *size) {
    void *code = NULL, *errors = NULL;
    must(entry, compile(SOURCE, sizeof SOURCE - 1, NULL, NULL, NULL, entry, "ps_5_0", 0, 0, &code, &errors));
    *size = SLOT(BLOB_SIZE, code, 4)(code);
    return SLOT(BLOB_DATA, code, 3)(code);
}

static void *filled(DWORD size, DWORD misc, DWORD stride, const void *words) {
    DWORD desc[6] = {size, USAGE_DEFAULT, BIND_SRV, 0, misc, stride};
    INITIAL data = {words, 0, 0};
    void *made = NULL;
    must("buffer", DEV(MAKE_DATA, DEVICE3_CREATE_BUFFER)(device, desc, &data, &made));
    return made;
}

/* 形、次元 (1 はバッファ、11 は旗のあるバッファ)、最初、数、旗。 */
static void *seen(void *resource, DWORD format, DWORD dimension, DWORD first, DWORD many, DWORD flags) {
    DWORD desc[6] = {format, dimension, first, many, flags, 0};
    void *view = NULL;
    must("srv", DEV(MAKE_VIEW, DEVICE3_CREATE_SHADER_RESOURCE_VIEW)(device, resource, desc, &view));
    return view;
}

void entry(void) {
    /* 型のある読みの形 (小数・符号の無い整数・符号のある整数) と、見せる最初と数。 */
    static const DWORD FORMATS[][3] = {{2, 3, 4}, {28, 42, 59}, {10, 30, 14}, {41, 62, 43}, {24, 57, 38}, {26, 7, 64}, {87, 36, 32}, {34, 12, 18}, {61, 25, 52}, {6, 17, 8}, {11, 50, 43}, {13, 42, 43}, {16, 42, 43}, {31, 42, 43}, {35, 42, 43}, {37, 42, 43}, {49, 42, 43}, {51, 42, 43}, {54, 42, 43}, {56, 42, 43}, {58, 42, 43}, {63, 42, 43}};
    static const DWORD SHOWN[][2] = {{0, 64}, {5, 20}};
    static DWORD words[1024];
    TARGET into[3];
    void *data, *pairs, *bytes, *views[5], *none[5] = {NULL, NULL, NULL, NULL, NULL};
    DWORD at, format, shown, size;
    HANDLE library;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    open_paint();
    library = LoadLibraryA("d3dcompiler_47.dll");
    compile = (COMPILE)GetProcAddress(library, "D3DCompile");
    for (at = 0; at < MANY(words); at++) {
        words[at] = next() ^ (next() << 16);
    }
    data = filled(sizeof words, 0, 0, words);
    pairs = filled(40 * 12, 0x40, 12, words);
    bytes = filled(256, 0x20, 0, words);
    into[0] = target(8, 8, FLOATS);
    into[1] = target(8, 8, 3);
    into[2] = target(8, 8, 4);
    for (shown = 0; shown < 3; shown++) {
        put_value("shown", shown);
        done();
        for (format = 0; format < MANY(FORMATS); format++) {
            if (shown < 2) {
                DWORD first = SHOWN[shown][0], many = SHOWN[shown][1];
                views[0] = seen(data, FORMATS[format][0], 1, first, many, 0);
                views[1] = seen(data, FORMATS[format][1], 1, first, many, 0);
                views[2] = seen(pairs, 0, 1, first / 2, many / 2, 0);
                views[3] = seen(bytes, 39, 11, first ? 8 : 0, many - 4, 1);
                views[4] = seen(data, FORMATS[format][2], 1, first, many, 0);
                CTX(SLOTS_CALL, CONTEXT2_PS_SET_SHADER_RESOURCES)(context, 0, 5, views);
            } else {
                CTX(SLOTS_CALL, CONTEXT2_PS_SET_SHADER_RESOURCES)(context, 0, 5, none);
            }
            put_value("format", format);
            done();
            for (at = 0; at < MANY(PIXELS); at++) {
                const void *code = build(PIXELS[at], &size);
                TARGET *to = &into[INTO[at]];
                use(shader(code, size));
                CTX(TARGETS_CALL, CONTEXT2_OM_SET_RENDER_TARGETS)(context, 1, &to->view, to->deep_view);
                clear(to, 9, 9, 9, 9);
                whole(0.5f, -0.31f, -0.17f, 1.29f, 1.43f, 0, 0);
                show(PIXELS[at], to, 1);
            }
        }
    }
    ExitProcess(42);
}
