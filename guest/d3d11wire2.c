/*
 * 辺だけを描く塗り方の、遠近・切り取り・重なり・深さ。装置は「Microsoft Basic Render Driver」。
 */
#include "d3d11paint.h"

void entry(void) {
    /* 同次の座標の三つの頂点 (x, y, z, w)。 */
    static const float SHAPES[][12] = {
        {-0.9f, 0.8f, 0.2f, 1, 1.6f, 1.2f, 1.0f, 2, -1.2f, -3.4f, 3.6f, 4},
        {-0.8f, 0.7f, -0.5f, 1, 0.9f, 0.5f, 0.5f, 1, -0.2f, -0.9f, 0.5f, 1},
        {-0.8f, 0.7f, 0.5f, 1, 0.9f, 0.5f, 1.7f, 1, -0.2f, -0.9f, 0.5f, 1},
        {-0.8f, 0.8f, 0.5f, 1, 0.7f, 0.6f, 0.5f, 1, -0.6f, -0.7f, 0.5f, 1},
        {-0.5f, 0.5f, 0.5f, 1, 0.8f, 0.2f, 0.5f, 1, 0.3f, 0.6f, -0.4f, -0.5f},
        {-3.1f, 0.4f, 0.5f, 1, 2.7f, 1.9f, 0.5f, 1, 0.2f, -4.3f, 0.5f, 1},
        {-0.51f, 0.52f, 0.5f, 1, -0.47f, 0.49f, 0.5f, 1, -0.45f, 0.55f, 0.5f, 1},
        {-1.0f, 1.0f, 0.5f, 1, 1.0f, 1.0f, 0.5f, 1, -1.0f, -1.0f, 0.5f, 1},
    };
    static const float SECOND[12] = {0.7f, 0.6f, 0.5f, 1, 0.8f, -0.8f, 0.5f, 1, -0.6f, -0.7f, 0.5f, 1};
    TARGET into;
    DWORD shape, deep, which, at;
    void *pixels[2];
    DWORD rasterizer_desc[10] = {2, 1, 0, 0, 0, 0, 1, 0, 0, 0};
    static DWORD blend_desc[66];
    static DWORD depth_desc[13];
    void *rasterizer, *blend, *off;
    static const float FACTOR[4] = {0, 0, 0, 0};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    open_paint();
    pixels[0] = shader(PS_PASS, sizeof PS_PASS);
    pixels[1] = shader(PS_PLACE, sizeof PS_PLACE);
    into = target(16, 16, FLOATS);
    rasterizer = state(DEVICE3_CREATE_RASTERIZER_STATE, rasterizer_desc);
    CTX(ONE_CALL, CONTEXT2_RS_SET_STATE)(context, rasterizer);
    /* 足し合わせる混ぜ方 (一つの画素を二度塗ると値が二倍になる)。 */
    blend_desc[2] = 1;
    blend_desc[3] = 2;
    blend_desc[4] = 2;
    blend_desc[5] = 1;
    blend_desc[6] = 2;
    blend_desc[7] = 2;
    blend_desc[8] = 1;
    blend_desc[9] = 15;
    blend = state(DEVICE3_CREATE_BLEND_STATE, blend_desc);
    CTX(BLEND_CALL, CONTEXT2_OM_SET_BLEND_STATE)(context, blend, FACTOR, 0xFFFFFFFF);
    off = state(DEVICE3_CREATE_DEPTH_STENCIL_STATE, depth_desc);
    for (deep = 0; deep < 2; deep++) {
        CTX(DEPTH_CALL, CONTEXT2_OM_SET_DEPTH_STENCIL_STATE)(context, deep ? NULL : off, 0);
        put_value("deep", deep);
        done();
        for (shape = 0; shape < MANY(SHAPES); shape++) {
            for (which = 0; which < 2; which++) {
                DWORD many = 3;
                use(pixels[which]);
                clear(&into, 0, 0, 0, 0);
                for (at = 0; at < 3; at++) {
                    const float *v = SHAPES[shape] + 4 * at;
                    corner(at, v[0], v[1], v[2], v[3], at == 0, at == 1, at == 2, 1);
                }
                if (shape == 3) {
                    for (at = 0; at < 3; at++) {
                        const float *v = SECOND + 4 * at;
                        corner(3 + at, v[0], v[1], v[2], v[3], at == 0, at == 1, at == 2, 1);
                    }
                    many = 6;
                }
                draw(many);
                show("shape", &into, 1);
            }
        }
    }
    ExitProcess(42);
}
