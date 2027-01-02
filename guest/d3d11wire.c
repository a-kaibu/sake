/*
 * 三角形の辺だけを描く塗り方 (D3D11_FILL_WIREFRAME)。装置は「Microsoft Basic Render Driver」。
 */
#include "d3d11paint.h"

void entry(void) {
    /* 頂点の位置 (画素の単位で x, y) の三つ組。 */
    static const float SHAPES[][6] = {
        {1.5f, 1.5f, 14.5f, 2.5f, 4.5f, 12.5f},
        {1.0f, 1.0f, 15.0f, 1.0f, 1.0f, 15.0f},
        {2.3f, 3.7f, 13.9f, 6.1f, 7.2f, 14.8f},
        {-6.0f, 4.0f, 20.0f, 7.5f, 8.0f, 24.0f},
        {3.0f, 8.0f, 12.0f, 8.0f, 9.0f, 8.0f},
        {8.25f, 2.0f, 8.75f, 2.0f, 8.5f, 13.0f},
    };
    /* 塗り方、裏の捨て方。 */
    static const DWORD STATES[][2] = {{2, 1}, {2, 2}, {2, 3}};
    TARGET into;
    DWORD shape, mode, corner_;
    void *pixel;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    open_paint();
    pixel = shader(PS_PASS, sizeof PS_PASS);
    into = target(16, 16, BYTES);
    use(pixel);
    for (mode = 0; mode < MANY(STATES); mode++) {
        DWORD desc[10] = {STATES[mode][0], STATES[mode][1], 0, 0, 0, 0, 1, 0, 0, 0};
        void *rasterizer = state(DEVICE3_CREATE_RASTERIZER_STATE, desc);
        CTX(ONE_CALL, CONTEXT2_RS_SET_STATE)(context, rasterizer);
        put_value("mode", mode);
        done();
        for (shape = 0; shape < MANY(SHAPES); shape++) {
            clear(&into, 0, 0, 0, 0);
            for (corner_ = 0; corner_ < 3; corner_++) {
                float x = SHAPES[shape][corner_ * 2], y = SHAPES[shape][corner_ * 2 + 1];
                corner(corner_, x / 8.0f - 1.0f, 1.0f - y / 8.0f, 0.5f, 1, corner_ == 0 ? 1.0f : 0.0f, corner_ == 1 ? 1.0f : 0.0f, corner_ == 2 ? 1.0f : 0.0f, 1);
            }
            draw(3);
            show("shape", &into, 1);
        }
    }
    ExitProcess(42);
}
