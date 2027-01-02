/*
 * 線と点の向き (ステンシルの表と裏)、捨てる向き・塗り方との関係、画素の位置の値。装置は「Microsoft Basic Render Driver」。
 */
#include "d3d11paint.h"

void entry(void) {
    /* 塗り方、捨てる向き、反時計回りを表にするか。 */
    static const DWORD RASTERS[][3] = {{3, 1, 0}, {3, 2, 0}, {3, 3, 0}, {2, 1, 0}, {3, 1, 1}};
    /* 頂点ごとの x, y (画素の単位), z, w。 */
    static const float AT[6][4] = {{1.5f, 1.5f, 0.125f, 1}, {14.5f, 4.5f, 0.875f, 4}, {14.5f, 8.5f, 0.25f, 1}, {1.5f, 6.5f, 0.75f, 2}, {3.25f, 11.75f, 0.5f, 3}, {9.5f, 14.5f, 0.25f, 5}};
    static const DWORD TOPOLOGIES[] = {2, 1};
    TARGET into, places;
    DWORD raster, topology, at, side;
    void *pixels[2];
    static DWORD depth_desc[2][13];
    void *stencil[2];
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    open_paint();
    pixels[0] = shader(PS_PASS, sizeof PS_PASS);
    pixels[1] = shader(PS_PLACE, sizeof PS_PLACE);
    into = target(16, 16, BYTES);
    places = target(16, 16, FLOATS);
    /* 深さは試さず、表か裏の片方のステンシルの試しだけが常に通る。 */
    for (side = 0; side < 2; side++) {
        DWORD *desc = depth_desc[side];
        desc[3] = 1;
        desc[4] = 0xFFFF;
        desc[5] = 1;
        desc[6] = 1;
        desc[7] = 1;
        desc[8] = side == 0 ? 8 : 1;
        desc[9] = 1;
        desc[10] = 1;
        desc[11] = 1;
        desc[12] = side == 0 ? 1 : 8;
        stencil[side] = state(DEVICE3_CREATE_DEPTH_STENCIL_STATE, desc);
    }
    CTX(TARGETS_CALL, CONTEXT2_OM_SET_RENDER_TARGETS)(context, 1, &into.view, into.deep_view);
    use(pixels[0]);
    for (at = 0; at < 6; at++) {
        const float *v = AT[at];
        corner(at, (v[0] / 8.0f - 1.0f) * v[3], (1.0f - v[1] / 8.0f) * v[3], v[2] * v[3], v[3], at % 3 == 0, at % 3 == 1, at % 3 == 2, 1);
    }
    for (raster = 0; raster < MANY(RASTERS); raster++) {
        DWORD desc[10] = {RASTERS[raster][0], RASTERS[raster][1], RASTERS[raster][2], 0, 0, 0, 1, 0, 0, 0};
        CTX(ONE_CALL, CONTEXT2_RS_SET_STATE)(context, state(DEVICE3_CREATE_RASTERIZER_STATE, desc));
        put_value("raster", raster);
        done();
        for (side = 0; side < 2; side++) {
            CTX(DEPTH_CALL, CONTEXT2_OM_SET_DEPTH_STENCIL_STATE)(context, stencil[side], 0);
            for (topology = 0; topology < MANY(TOPOLOGIES); topology++) {
                clear(&into, 0, 0, 0, 0);
                CTX(NUMBER_CALL, CONTEXT2_IA_SET_PRIMITIVE_TOPOLOGY)(context, TOPOLOGIES[topology]);
                draw(6);
                show("shape", &into, 1);
            }
        }
    }
    CTX(DEPTH_CALL, CONTEXT2_OM_SET_DEPTH_STENCIL_STATE)(context, NULL, 0);
    CTX(TARGETS_CALL, CONTEXT2_OM_SET_RENDER_TARGETS)(context, 1, &places.view, places.deep_view);
    use(pixels[1]);
    for (topology = 0; topology < MANY(TOPOLOGIES); topology++) {
        clear(&places, 0, 0, 0, 0);
        CTX(NUMBER_CALL, CONTEXT2_IA_SET_PRIMITIVE_TOPOLOGY)(context, TOPOLOGIES[topology]);
        draw(6);
        show("place", &places, 1);
    }
    ExitProcess(42);
}
