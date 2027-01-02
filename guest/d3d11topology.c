/*
 * 線と点のつなぎ方 (D3D11_PRIMITIVE_TOPOLOGY の POINTLIST・LINELIST・LINESTRIP)。装置は「Microsoft Basic Render Driver」。
 */
#include "d3d11paint.h"

typedef struct {
    DWORD topology, many;
    /* 頂点ごとの x, y (画素の単位), z, w。 */
    float at[6][4];
} LINES;

void entry(void) {
    static const LINES SHAPES[] = {
        {2, 6, {{1.5f, 1.5f, 0.5f, 1}, {14.5f, 1.5f, 0.5f, 1}, {1.0f, 3.0f, 0.5f, 1}, {15.0f, 3.0f, 0.5f, 1}, {2.5f, 5.5f, 0.5f, 1}, {2.5f, 14.5f, 0.5f, 1}}},
        {2, 6, {{14.5f, 1.5f, 0.5f, 1}, {1.5f, 1.5f, 0.5f, 1}, {15.0f, 3.0f, 0.5f, 1}, {1.0f, 3.0f, 0.5f, 1}, {2.5f, 14.5f, 0.5f, 1}, {2.5f, 5.5f, 0.5f, 1}}},
        {2, 6, {{1.0f, 1.0f, 0.5f, 1}, {8.0f, 8.0f, 0.5f, 1}, {15.0f, 2.0f, 0.5f, 1}, {3.0f, 7.0f, 0.5f, 1}, {9.3f, 9.7f, 0.5f, 1}, {11.9f, 15.2f, 0.5f, 1}}},
        {2, 6, {{4.0f, 4.0f, 0.5f, 1}, {4.0f, 4.0f, 0.5f, 1}, {6.2f, 6.4f, 0.5f, 1}, {6.8f, 6.6f, 0.5f, 1}, {-5.0f, 8.25f, 0.5f, 1}, {21.0f, 12.75f, 0.5f, 1}}},
        {2, 4, {{-0.5f, 2.0f, 0.5f, 1}, {8.0f, 19.0f, 0.5f, 1}, {1.5f, 12.5f, 0.5f, 1}, {13.5f, 2.5f, 0.5f, 3}}},
        {2, 4, {{1.5f, 4.5f, -0.5f, 1}, {14.5f, 4.5f, 0.5f, 1}, {1.5f, 9.5f, 0.5f, 1}, {14.5f, 11.5f, 1.5f, 1}}},
        {2, 5, {{1.5f, 2.5f, 0.5f, 1}, {14.5f, 9.5f, 0.5f, 1}, {1.5f, 9.5f, 0.5f, 1}, {14.5f, 2.5f, 0.5f, 1}, {8.0f, 14.0f, 0.5f, 1}}},
        {3, 6, {{2.0f, 2.0f, 0.5f, 1}, {13.0f, 2.0f, 0.5f, 1}, {13.0f, 13.0f, 0.5f, 1}, {2.0f, 13.0f, 0.5f, 1}, {2.0f, 2.0f, 0.5f, 1}, {13.0f, 13.0f, 0.5f, 1}}},
        {3, 4, {{2.5f, 2.5f, 0.5f, 1}, {12.5f, 4.5f, 0.5f, 1}, {4.5f, 6.5f, 0.5f, 1}, {12.5f, 14.5f, -0.5f, 1}}},
        {1, 6, {{1.5f, 1.5f, 0.5f, 1}, {4.0f, 2.0f, 0.5f, 1}, {6.25f, 3.75f, 0.5f, 1}, {8.999f, 4.001f, 0.5f, 1}, {-0.25f, 6.0f, 0.5f, 1}, {15.9f, 15.9f, 0.5f, 1}}},
        {1, 6, {{2.5f, 2.5f, 0.5f, 1}, {2.5f, 2.5f, 0.5f, 1}, {16.0f, 8.0f, 0.5f, 1}, {5.0f, 5.0f, 1.5f, 1}, {7.5f, 9.0f, 0.5f, 1}, {12.0f, 12.5f, 0.5f, 1}}},
    };
    TARGET bytes, sums;
    DWORD shape, which, at;
    void *pixel;
    static DWORD blend_desc[66];
    static DWORD depth_desc[13];
    static const float FACTOR[4] = {0, 0, 0, 0};
    void *blend, *off;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    open_paint();
    pixel = shader(PS_PASS, sizeof PS_PASS);
    use(pixel);
    bytes = target(16, 16, BYTES);
    sums = target(16, 16, FLOATS);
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
    off = state(DEVICE3_CREATE_DEPTH_STENCIL_STATE, depth_desc);
    for (which = 0; which < 2; which++) {
        TARGET *into = which ? &sums : &bytes;
        CTX(DEPTH_CALL, CONTEXT2_OM_SET_DEPTH_STENCIL_STATE)(context, which ? off : NULL, 0);
        CTX(BLEND_CALL, CONTEXT2_OM_SET_BLEND_STATE)(context, which ? blend : NULL, FACTOR, 0xFFFFFFFF);
        CTX(TARGETS_CALL, CONTEXT2_OM_SET_RENDER_TARGETS)(context, 1, &into->view, into->deep_view);
        put_value("sums", which);
        done();
        for (shape = 0; shape < MANY(SHAPES); shape++) {
            const LINES *lines = &SHAPES[shape];
            clear(into, 0, 0, 0, 0);
            CTX(NUMBER_CALL, CONTEXT2_IA_SET_PRIMITIVE_TOPOLOGY)(context, lines->topology);
            for (at = 0; at < lines->many; at++) {
                const float *v = lines->at[at];
                corner(at, (v[0] / 8.0f - 1.0f) * v[3], (1.0f - v[1] / 8.0f) * v[3], v[2] * v[3], v[3], at % 3 == 0, at % 3 == 1, at % 3 == 2, 1);
            }
            draw(lines->many);
            show("shape", into, 1);
        }
    }
    ExitProcess(42);
}
