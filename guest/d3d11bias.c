/*
 * 深さの偏り (DepthBias・DepthBiasClamp・SlopeScaledDepthBias) を掛けて書いた深さ。装置は「Microsoft Basic Render Driver」。
 */
#include "d3d11paint.h"

typedef struct { LONG depth; float clamp, slope; } BIAS;

static const BIAS BIASES[] = {
    {0, 0, 0}, {1, 0, 0}, {-1, 0, 0}, {1000, 0, 0}, {-100000, 0, 0}, {16777216, 0, 0}, {0x7fffffff, 0, 0},
    {0, 0, 1}, {0, 0, -2.5f}, {0, 0, 0.3f}, {7, 0, 1},
    {100000, 0.001f, 0}, {100000, -0.001f, 0}, {-100000, -0.001f, 0}, {-100000, 0.001f, 0}, {0, 0.01f, 3},
};

/* 覆う面の三つの角の深さ: 緩い傾き、急な傾き、0 の近く、1 の近く、平ら。 */
static const float PLANES[][3] = {{0.3f, 0.9f, 0.5f}, {0.1f, 1.0f, 0.95f}, {0.0f, 0.002f, 0.001f}, {0.998f, 1.0f, 0.999f}, {0.6f, 0.6f, 0.6f}};

static const DWORD DEPTHS[] = {0x28, 0x2D, 0x37};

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
                DWORD desc[10] = {3, 1, 0, 0, 0, 0, 1, 0, 0, 0};
                void *raster;
                desc[3] = (DWORD)BIASES[at].depth;
                desc[4] = *(const DWORD *)&BIASES[at].clamp;
                desc[5] = *(const DWORD *)&BIASES[at].slope;
                raster = state(DEVICE3_CREATE_RASTERIZER_STATE, desc);
                CTX(ONE_CALL, CONTEXT2_RS_SET_STATE)(context, raster);
                clear(&into, 0, 0, 0, 0);
                corner(0, -1, 1, PLANES[plane][0], 1, 0, 0, 0, 0);
                corner(1, 3, 1, PLANES[plane][1], 1, 0, 0, 0, 0);
                corner(2, -1, -3, PLANES[plane][2], 1, 0, 0, 0, 0);
                draw(3);
                put_value("plane", plane);
                put_value("bias", at);
                show_memory("deep", into.deep, &deep, 1);
                release(raster);
            }
        }
        drop(&into);
    }
    ExitProcess(42);
}
