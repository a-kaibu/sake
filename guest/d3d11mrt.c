/*
 * Direct3D 11 の複数の描く先の答え: 画素シェーダーの出力の行き先、混ぜ方の適用、書かない出力、空の口、深さの試し。装置は「Microsoft Basic Render Driver」。
 */
#include "d3d11paint.h"

IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);

typedef DWORD(WINAPI *COMPILE)(const void *source, DWORD size, const char *name, const void *defines, void *include, const char *entry, const char *target, DWORD flags, DWORD more, void **code, void **errors);
typedef void *(WINAPI *BLOB_DATA)(void *blob);
typedef DWORD(WINAPI *BLOB_SIZE)(void *blob);

static const char SOURCE[] =
    "struct Three { float4 a : SV_Target0; float4 b : SV_Target1; float4 c : SV_Target2; };\n"
    "Three all_(float4 p : SV_Position) { Three o; o.a = float4(p.x / 4.0, p.y / 4.0, 0.25, 0.5); o.b = float4(p.y / 8.0, 0.75, p.x / 8.0, 0.25); o.c = float4(0.5, p.x / 4.0, p.y / 4.0, 0.75); return o; }\n"
    "float4 first_(float4 p : SV_Position) : SV_Target { return float4(p.x / 4.0, 0.5, p.y / 4.0, 0.75); }\n"
    "struct Gap { float4 c : SV_Target2; float4 a : SV_Target0; };\n"
    "Gap gap_(float4 p : SV_Position) { Gap o; o.c = float4(0.125, p.x / 4.0, 0.625, 1.0); o.a = float4(p.y / 4.0, 0.375, 0.875, 0.25); return o; }\n"
    "float4 third_(float4 p : SV_Position) : SV_Target2 { return float4(0.25, p.y / 4.0, p.x / 4.0, 0.5); }\n";

static COMPILE compile;
static TARGET sides[4];
/* 2 本目の描く先の面。混ぜ方を全ての描く先で分け合う場面だけは、混ぜられる整数の並びを使う。 */
static DWORD second = 1;

static void *build(const char *entry) {
    void *code = NULL, *errors = NULL, *made = NULL;
    must(entry, compile(SOURCE, sizeof SOURCE - 1, NULL, NULL, NULL, entry, "ps_4_0", 0, 0, &code, &errors));
    must("pixel", DEV(MAKE_SHADER, DEVICE3_CREATE_PIXEL_SHADER)(device, SLOT(BLOB_DATA, code, 3)(code), SLOT(BLOB_SIZE, code, 4)(code), NULL, &made));
    return made;
}

/* 混ぜ方の説明。`rt` の 1 本ごとに、混ぜるか、元の重み、先の重み、演算、不透明の元、先、演算、書く要素。 */
static void *blend_of(DWORD independent, const DWORD rt[3][8]) {
    static DWORD desc[2 + 8 * 8];
    void *made = NULL;
    DWORD at, x;
    desc[1] = independent;
    for (at = 0; at < 8; at++) {
        for (x = 0; x < 8; x++) {
            desc[2 + 8 * at + x] = rt[at < 3 ? at : 2][x];
        }
    }
    must("blend", DEV(MAKE, DEVICE3_CREATE_BLEND_STATE)(device, desc, &made));
    return made;
}

static void draw_three(const char *name, void *pixel, void *blend, DWORD bound) {
    static const float CLEAR[3][4] = {{0.125f, 0.25f, 0.5f, 0.75f}, {0.75f, 0.5f, 0.25f, 0.125f}, {0.5f, 0.125f, 0.75f, 0.25f}};
    static const float FACTOR[4] = {0.5f, 0.25f, 0.125f, 1.0f};
    void *views[3];
    float view[6] = {0, 0, 4, 4, 0, 1};
    DWORD x;
    for (x = 0; x < 3; x++) {
        CTX(CLEAR_COLOR, CONTEXT2_CLEAR_RENDER_TARGET_VIEW)(context, sides[x == 1 ? second : x].view, CLEAR[x]);
        views[x] = (bound >> x) & 1 ? sides[x == 1 ? second : x == 2 ? 2 : 0].view : NULL;
    }
    CTX(CLEAR_DEPTH, CONTEXT2_CLEAR_DEPTH_STENCIL_VIEW)(context, sides[0].deep_view, 3, 0.75f, 0);
    CTX(TARGETS_CALL, CONTEXT2_OM_SET_RENDER_TARGETS)(context, 3, views, sides[0].deep_view);
    CTX(RECTS_CALL, CONTEXT2_RS_SET_VIEWPORTS)(context, 1, view);
    CTX(BLEND_CALL, CONTEXT2_OM_SET_BLEND_STATE)(context, blend, FACTOR, 0xffffffffu);
    use(pixel);
    whole(0.5f, 0, 0, 1, 1, 0, 0);
    put(name);
    done();
    for (x = 0; x < 3; x++) {
        show(x == 0 ? "a" : x == 1 ? "b" : "c", &sides[x == 1 ? second : x], 1);
    }
}

void entry(void) {
    static const DWORD PLAIN[3][8] = {{0, 2, 1, 1, 2, 1, 1, 15}, {0, 2, 1, 1, 2, 1, 1, 15}, {0, 2, 1, 1, 2, 1, 1, 15}};
    static const DWORD OVER[3][8] = {{1, 5, 6, 1, 2, 1, 1, 15}, {0, 2, 1, 1, 2, 1, 1, 15}, {0, 2, 1, 1, 2, 1, 1, 15}};
    static const DWORD MIXED[3][8] = {{1, 5, 6, 1, 2, 1, 1, 15}, {0, 2, 1, 1, 2, 1, 1, 5}, {1, 2, 2, 1, 14, 2, 1, 14}};
    static const char *const SHADERS[] = {"all_", "first_", "gap_", "third_"};
    static const char *const NAMES[] = {"plain", "over_shared", "over_independent", "factor_independent"};
    static const DWORD BOUND[] = {7, 5, 6};
    void *shaders[4], *blends[4];
    HANDLE module;
    DWORD which, blend, x;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d11mrt: start\r\n");
    open_paint();
    module = LoadLibraryA("d3dcompiler_47.dll");
    compile = (COMPILE)GetProcAddress(module, "D3DCompile");
    for (which = 0; which < 4; which++) {
        shaders[which] = build(SHADERS[which]);
    }
    blends[0] = blend_of(0, PLAIN);
    blends[1] = blend_of(0, OVER);
    blends[2] = blend_of(1, MIXED);
    blends[3] = blend_of(1, MIXED);
    for (x = 0; x < 3; x++) {
        sides[x] = target(4, 4, x == 1 ? 2 : 28);
    }
    sides[3] = target(4, 4, 87);
    for (blend = 0; blend < 4; blend++) {
        put(NAMES[blend]);
        done();
        second = blend == 1 ? 3 : 1;
        for (which = 0; which < 4; which++) {
            draw_three(SHADERS[which], shaders[which], blends[blend], 7);
        }
    }
    for (x = 0; x < 3; x++) {
        put("bound");
        done();
        draw_three("all_", shaders[0], blends[0], BOUND[x]);
    }
    put("d3d11mrt: end\r\n");
    ExitProcess(42);
}
