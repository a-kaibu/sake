/*
 * 端数のある表示範囲 (D3D11_VIEWPORT) で描いた画素と、その値。装置は「Microsoft Basic Render Driver」。
 */
#include "d3d11paint.h"

static const float VIEWS[][6] = {
    {0.5f, 0, 8, 8, 0, 1},
    {0.25f, 0.25f, 6, 6, 0, 1},
    {1.7f, 2.3f, 4.4f, 3.6f, 0, 1},
    {-1.5f, -2.25f, 12, 11.5f, 0, 1},
    {0, 0, 7.5f, 7.5f, 0, 1},
    {0.49999f, 0.5f, 5.00001f, 5, 0, 1},
    {0.501953125f, 0.498046875f, 5, 5, 0, 1},
    {2, 2, 3.999f, 4.001f, 0, 1},
    {0.003f, 0.004f, 8, 8, 0, 1},
    {3.2f, 3.2f, 0.4f, 0.4f, 0, 1},
    {1.25f, 1.75f, 5.5f, 5.25f, 0.25f, 0.75f},
    {0.3f, 0.7f, 7.3f, 6.9f, 0, 1},
    /* 256 分の 1 へ丸める向き: 128.74 と 128.26。 */
    {0.5029f, 0.501f, 5, 5, 0, 1},
    /* 幅が負にならない端の組。右と下の端は 2.9999 と 5。 */
    {0.0f, 0.75f, 2.9999f, 4.25f, 0, 1},
};

/* 番号の範囲で、四角と、表示範囲をはみ出す三角形と、斜めの三角形を描く。 */
static void paint(TARGET *into, DWORD view, DWORD shape) {
    clear(into, 9, 9, 9, 9);
    CTX(RECTS_CALL, CONTEXT2_RS_SET_VIEWPORTS)(context, 1, VIEWS[view]);
    if (shape == 0) {
        whole(0.5f, 0, 0, 1, 1, 0, 0);
    } else if (shape == 1) {
        corner(0, -3, 3, 0.5f, 1, 0, 0, 0, 0);
        corner(1, 5, 3, 0.5f, 1, 4, 0, 0, 0);
        corner(2, -3, -5, 0.5f, 1, 0, 4, 0, 0);
        draw(3);
    } else {
        corner(0, -1, 1, 0.25f, 1, 0, 0, 0, 0);
        corner(1, 1, 0.3f, 0.5f, 1, 1, 0, 0, 0);
        corner(2, -0.4f, -1, 0.75f, 1, 0, 1, 0, 0);
        draw(3);
    }
}

void entry(void) {
    TARGET into;
    void *pass_uv, *pass_place;
    DWORD view, shape;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    open_paint();
    into = target(8, 8, FLOATS);
    pass_uv = shader(PS_PASS, sizeof PS_PASS);
    pass_place = shader(PS_PLACE, sizeof PS_PLACE);
    for (view = 0; view < MANY(VIEWS); view++) {
        put_value("view", view);
        done();
        for (shape = 0; shape < 3; shape++) {
            use(pass_uv);
            paint(&into, view, shape);
            show("uv", &into, 1);
            use(pass_place);
            paint(&into, view, shape);
            show("place", &into, 1);
        }
    }
    ExitProcess(42);
}
