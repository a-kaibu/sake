/*
 * Direct3D 11 の浮動小数の描く先への混ぜ方の答え: 形ごとの、係数と演算と、範囲の外と無限大と非数の扱い。装置は「Microsoft Basic Render Driver」。
 */
#include "d3d11paint.h"

IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);

typedef DWORD(WINAPI *COMPILE)(const void *source, DWORD size, const char *name, const void *defines, void *include, const char *entry, const char *target, DWORD flags, DWORD more, void **code, void **errors);
typedef void *(WINAPI *BLOB_DATA)(void *blob);
typedef DWORD(WINAPI *BLOB_SIZE)(void *blob);

/* 画素ごとの値は、置く値も混ぜる値もこの表から取る。 */
static const char SOURCE[] =
    "static const uint4 UNDER[16] = {\n"
    " uint4(0x3f000000, 0x40000000, 0xbfc00000, 0x3e800000), uint4(0x3f800000, 0x3f800000, 0x3f800000, 0x3f800000),\n"
    " uint4(0x00000000, 0x80000000, 0x3f800000, 0x00000000), uint4(0x7f800000, 0xff800000, 0x3f800000, 0x3f000000),\n"
    " uint4(0x7fc00000, 0x3f800000, 0x7fc00000, 0x7fc00000), uint4(0x00000001, 0x80000001, 0x00800000, 0x3f800000),\n"
    " uint4(0x477fe000, 0x47800000, 0x7f7fffff, 0x3f800000), uint4(0x3eaaaaab, 0x3dcccccd, 0x42c80001, 0x3f2aaaab),\n"
    " uint4(0x41200000, 0xc1200000, 0x3a83126f, 0x40000000), uint4(0x3f800001, 0x3f7fffff, 0x3f000001, 0xbf000000),\n"
    " uint4(0x33800000, 0x38800000, 0x387fc000, 0x3f800000), uint4(0x4b000001, 0x3f800000, 0x3e99999a, 0x3f333333),\n"
    " uint4(0x3fc00000, 0x40200000, 0x40600000, 0x3fc00000), uint4(0xc0000000, 0xc0400000, 0xc0800000, 0xbf800000),\n"
    " uint4(0x3f35c28f, 0x3f23d70a, 0x3f11eb85, 0x3f0ccccd), uint4(0x42fe0000, 0x437f0000, 0x3bcccccd, 0x3f7d70a4)};\n"
    "static const uint4 OVER[16] = {\n"
    " uint4(0x3fc00000, 0x3f000000, 0x40000000, 0x3f000000), uint4(0x40000000, 0xbf800000, 0x3f000000, 0x40000000),\n"
    " uint4(0x3f800000, 0x3f800000, 0x80000000, 0x00000000), uint4(0x3f800000, 0x3f800000, 0x7f800000, 0x00000000),\n"
    " uint4(0x3f800000, 0x7fc00000, 0x3f800000, 0x3f800000), uint4(0x00000001, 0x00800000, 0x80000001, 0x3f000000),\n"
    " uint4(0x477fe000, 0x3f800000, 0x7f7fffff, 0x40000000), uint4(0x3f2aaaab, 0x42c80001, 0x3dcccccd, 0x3eaaaaab),\n"
    " uint4(0x3a83126f, 0x41200000, 0xc1200000, 0xbfc00000), uint4(0x3f7fffff, 0x3f800001, 0x3f000001, 0x3f000001),\n"
    " uint4(0x387fc000, 0x33800000, 0x38800000, 0x33800000), uint4(0x3f800000, 0x4b000001, 0x3f333333, 0x3e99999a),\n"
    " uint4(0x3e4ccccd, 0x3ecccccd, 0x3f19999a, 0x3f4ccccd), uint4(0x3f000000, 0x3f000000, 0x3f000000, 0x7fc00000),\n"
    " uint4(0x3dfbe76d, 0x3f9d70a4, 0x3e3851ec, 0x3f547ae1), uint4(0x3f800000, 0x3f000000, 0x437f0000, 0x3b808081)};\n"
    "float4 under_(float4 p : SV_Position) : SV_Target { return asfloat(UNDER[uint(p.x) + 4 * uint(p.y)]); }\n"
    "float4 over_(float4 p : SV_Position) : SV_Target { return asfloat(OVER[uint(p.x) + 4 * uint(p.y)]); }\n";

static COMPILE compile;

static void *build(const char *entry) {
    void *code = NULL, *errors = NULL, *made = NULL;
    must(entry, compile(SOURCE, sizeof SOURCE - 1, NULL, NULL, NULL, entry, "ps_4_0", 0, 0, &code, &errors));
    must("pixel", DEV(MAKE_SHADER, DEVICE3_CREATE_PIXEL_SHADER)(device, SLOT(BLOB_DATA, code, 3)(code), SLOT(BLOB_SIZE, code, 4)(code), NULL, &made));
    return made;
}

/* 元の重み、先の重み、演算、アルファの元、先、演算、書く要素。 */
static void *blend_of(const DWORD *rt) {
    static DWORD desc[2 + 8 * 8];
    void *made = NULL;
    DWORD at, x;
    for (at = 0; at < 8; at++) {
        desc[2 + 8 * at] = 1;
        for (x = 0; x < 7; x++) {
            desc[3 + 8 * at + x] = rt[x];
        }
    }
    must("blend", DEV(MAKE, DEVICE3_CREATE_BLEND_STATE)(device, desc, &made));
    return made;
}

void entry(void) {
    static const DWORD FORMATS[] = {2, 10, 16, 26, 34, 41, 54};
    static const char *const NAMES[] = {"rgba32f", "rgba16f", "rg32f", "r11g11b10f", "rg16f", "r32f", "r16f"};
    static const DWORD STATES[][7] = {
        {5, 6, 1, 5, 6, 1, 15}, {2, 2, 1, 2, 2, 1, 15}, {9, 1, 1, 7, 1, 1, 15}, {2, 2, 3, 2, 2, 2, 15}, {2, 2, 4, 2, 2, 5, 15},
        {14, 15, 1, 14, 15, 1, 15}, {11, 2, 1, 2, 2, 1, 15}, {8, 7, 1, 8, 7, 1, 15}, {3, 4, 1, 2, 1, 1, 15}, {5, 2, 1, 2, 6, 1, 5}};
    static const char *const STATE_NAMES[] = {"over", "add", "modulate", "subtract", "minmax", "factor", "saturate", "dest_alpha", "source_color", "masked"};
    static const float FACTOR[4] = {2.0f, -1.0f, 0.25f, 3.0f};
    void *under, *over, *states[10];
    HANDLE module;
    DWORD format, state;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d11blendf: start\r\n");
    open_paint();
    module = LoadLibraryA("d3dcompiler_47.dll");
    compile = (COMPILE)GetProcAddress(module, "D3DCompile");
    under = build("under_");
    over = build("over_");
    for (state = 0; state < MANY(states); state++) {
        states[state] = blend_of(STATES[state]);
    }
    for (format = 0; format < MANY(FORMATS); format++) {
        TARGET to = target(4, 4, FORMATS[format]);
        put(NAMES[format]);
        done();
        for (state = 0; state < MANY(states); state++) {
            CTX(BLEND_CALL, CONTEXT2_OM_SET_BLEND_STATE)(context, NULL, FACTOR, 0xffffffffu);
            clear(&to, 0, 0, 0, 0);
            use(under);
            whole(0.5f, 0, 0, 1, 1, 0, 0);
            if (state == 0) {
                show("under", &to, 1);
            }
            CTX(BLEND_CALL, CONTEXT2_OM_SET_BLEND_STATE)(context, states[state], FACTOR, 0xffffffffu);
            use(over);
            CTX(CLEAR_DEPTH, CONTEXT2_CLEAR_DEPTH_STENCIL_VIEW)(context, to.deep_view, 3, 1.0f, 0);
            whole(0.5f, 0, 0, 1, 1, 0, 0);
            show(STATE_NAMES[state], &to, 1);
        }
        drop(&to);
    }
    put("d3d11blendf: end\r\n");
    ExitProcess(42);
}
