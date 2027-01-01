/*
 * 深さの偏り (DepthBias・DepthBiasClamp・SlopeScaledDepthBias) を掛けて書いた深さ。装置は「Microsoft Basic Render Driver」。
 */
#include "d3d11paint.h"

IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);

typedef DWORD(WINAPI *COMPILE)(const void *source, DWORD size, const char *name, const void *defines, void *include, const char *entry, const char *target, DWORD flags, DWORD more, void **code, void **errors);
typedef void *(WINAPI *BLOB_DATA)(void *blob);
typedef DWORD(WINAPI *BLOB_SIZE)(void *blob);

/* 深さを自分で書くシェーダー。 */
static const char SOURCE[] = "float4 deep_(float4 p : SV_Position, out float d : SV_Depth) : SV_Target { d = 0.5; return p; }\n";

typedef struct { LONG depth; float clamp, slope; } BIAS;

static const BIAS BIASES[] = {
    {0, 0, 0}, {1, 0, 0}, {-1, 0, 0}, {1000, 0, 0}, {-100000, 0, 0}, {16777216, 0, 0}, {0x7fffffff, 0, 0},
    {0, 0, 1}, {0, 0, -2.5f}, {0, 0, 0.3f}, {7, 0, 1},
    {100000, 0.001f, 0}, {100000, -0.001f, 0}, {-100000, -0.001f, 0}, {-100000, 0.001f, 0}, {0, 0.01f, 3},
};

/* 覆う面の三つの角の深さ: 緩い傾き、急な傾き、0 の近く、1 の近く、平ら。 */
static const float PLANES[][3] = {{0.3f, 0.9f, 0.5f}, {0.1f, 1.0f, 0.95f}, {0.0f, 0.002f, 0.001f}, {0.998f, 1.0f, 0.999f}, {0.6f, 0.6f, 0.6f}};

static const DWORD DEPTHS[] = {0x28, 0x2D, 0x37};

/* 偏り `at` を掛けた塗り方を結び付けて、三つの角の深さが `z` の覆う面を描く。 */
static void paint(TARGET *into, DWORD at, const float *z) {
    DWORD desc[10] = {3, 1, 0, 0, 0, 0, 1, 0, 0, 0};
    void *raster;
    desc[3] = (DWORD)BIASES[at].depth;
    desc[4] = *(const DWORD *)&BIASES[at].clamp;
    desc[5] = *(const DWORD *)&BIASES[at].slope;
    raster = state(DEVICE3_CREATE_RASTERIZER_STATE, desc);
    CTX(ONE_CALL, CONTEXT2_RS_SET_STATE)(context, raster);
    clear(into, 0, 0, 0, 0);
    corner(0, -1, 1, z[0], 1, 0, 0, 0, 0);
    corner(1, 3, 1, z[1], 1, 0, 0, 0, 0);
    corner(2, -1, -3, z[2], 1, 0, 0, 0, 0);
    draw(3);
    release(raster);
}

/* 描いた色 (PS が読んだ位置) と深さを書く。 */
static void more(DWORD at, const float *z, TARGET *into, TEXTURE2 *deep) {
    paint(into, at, z);
    put_value("bias", at);
    done();
    show("color", into, 1);
    show_memory("deep", into->deep, deep, 1);
}

void entry(void) {
    /* 試さずに書く深さの状態。 */
    static const DWORD ALWAYS[13] = {1, 1, 8, 0, 0xffff, 1, 1, 1, 8, 1, 1, 1, 8};
    DWORD kind, plane, at;
    void *always, *place;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    open_paint();
    place = shader(PS_PLACE, sizeof PS_PLACE);
    always = state(DEVICE3_CREATE_DEPTH_STENCIL_STATE, ALWAYS);
    for (kind = 0; kind < MANY(DEPTHS); kind++) {
        TARGET into = target_over(4, 4, FLOATS, DEPTHS[kind]);
        TEXTURE2 deep = {4, 4, 1, 1, DEPTHS[kind], 1, 0, USAGE_DEFAULT, BIND_DSV, 0, 0};
        use(place);
        CTX(DEPTH_CALL, CONTEXT2_OM_SET_DEPTH_STENCIL_STATE)(context, always, 0);
        put_value("format", DEPTHS[kind]);
        done();
        for (plane = 0; plane < MANY(PLANES); plane++) {
            for (at = 0; at < MANY(BIASES); at++) {
                paint(&into, at, PLANES[plane]);
                put_value("plane", plane);
                put_value("bias", at);
                show_memory("deep", into.deep, &deep, 1);
            }
        }
        drop(&into);
    }
    {
        /* 切った二つの三角形の深さの最大が違う面、深さの範囲が 0.2 から 0.8 の表示範囲、深さを書くシェーダー。 */
        static const float STEPPED[] = {0.05f, 0.55f, 0.55f};
        static const float NARROW[6] = {0, 0, 4, 4, 0.2f, 0.8f};
        static const DWORD PICKED[] = {0, 3, 4, 5, 8, 11};
        TARGET into = target_over(4, 4, FLOATS, 0x28);
        TEXTURE2 deep = {4, 4, 1, 1, 0x28, 1, 0, USAGE_DEFAULT, BIND_DSV, 0, 0};
        HANDLE library = LoadLibraryA("d3dcompiler_47.dll");
        COMPILE compile = (COMPILE)GetProcAddress(library, "D3DCompile");
        void *code = NULL, *errors = NULL, *written;
        use(place);
        CTX(DEPTH_CALL, CONTEXT2_OM_SET_DEPTH_STENCIL_STATE)(context, always, 0);
        put("stepped\r\n");
        for (at = 0; at < MANY(PICKED); at++) {
            more(PICKED[at], STEPPED, &into, &deep);
        }
        CTX(RECTS_CALL, CONTEXT2_RS_SET_VIEWPORTS)(context, 1, NARROW);
        put("narrow\r\n");
        for (at = 0; at < MANY(PICKED); at++) {
            more(PICKED[at], PLANES[0], &into, &deep);
        }
        must("deep_", compile(SOURCE, sizeof SOURCE - 1, NULL, NULL, NULL, "deep_", "ps_5_0", 0, 0, &code, &errors));
        written = shader(SLOT(BLOB_DATA, code, 3)(code), SLOT(BLOB_SIZE, code, 4)(code));
        use(written);
        put("written\r\n");
        for (at = 0; at < MANY(PICKED); at++) {
            more(PICKED[at], PLANES[0], &into, &deep);
        }
        /* 深さを結び付けないで描いたときの、PS が読んだ位置。 */
        use(place);
        CTX(RECTS_CALL, CONTEXT2_RS_SET_VIEWPORTS)(context, 1, (const float[]){0, 0, 4, 4, 0, 1});
        CTX(TARGETS_CALL, CONTEXT2_OM_SET_RENDER_TARGETS)(context, 1, &into.view, NULL);
        put("alone\r\n");
        for (at = 0; at < MANY(PICKED); at++) {
            more(PICKED[at], PLANES[0], &into, &deep);
            more(PICKED[at], STEPPED, &into, &deep);
        }
    }
    ExitProcess(42);
}
