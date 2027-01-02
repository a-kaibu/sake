/*
 * 番号のバッファから描く帯と、帯の切れ目の番号 (全てのビットが 1)。装置は「Microsoft Basic Render Driver」。
 */
#include "d3d11paint.h"

#define CUT 0xFFFFFFFFu

typedef struct {
    DWORD topology, many, base;
    DWORD at[12];
} STRIP;

void entry(void) {
    static const STRIP CASES[] = {
        {5, 4, 0, {0, 1, 2, 3}},
        {5, 9, 0, {0, 1, 2, 3, CUT, 4, 5, 6, 7}},
        {5, 8, 0, {0, 1, 2, CUT, 4, 5, 6, 7}},
        {5, 12, 0, {CUT, 0, 1, CUT, CUT, 4, 5, 6, CUT, 2, 3, CUT}},
        {5, 7, 2, {0, 1, 2, CUT, 3, 4, 5}},
        {4, 8, 0, {0, 1, CUT, 4, 5, 6, 2, 3}},
        {3, 7, 0, {0, 1, 3, CUT, 4, 5, 7}},
        {2, 6, 0, {0, CUT, 4, 5, 2, 3}},
        {1, 4, 0, {0, CUT, 4, 7}},
        {5, 5, 0, {0, 1, 0xFFFF, 2, 3}},
    };
    static const float PLACES[8][2] = {{1, 1}, {7, 1}, {1, 7}, {7, 7}, {9, 9}, {15, 9}, {9, 15}, {15, 15}};
    TARGET into;
    DWORD which, at, wide;
    void *pixel, *halves, *longs;
    static unsigned short narrow[12];
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    open_paint();
    pixel = shader(PS_PASS, sizeof PS_PASS);
    use(pixel);
    into = target(16, 16, BYTES);
    for (at = 0; at < 8; at++) {
        corner(at, PLACES[at][0] / 8.0f - 1.0f, 1.0f - PLACES[at][1] / 8.0f, 0.5f, 1, at % 3 == 0, at % 3 == 1, at % 3 == 2, 1);
    }
    update(vertices, corners);
    halves = buffer(sizeof narrow, 2);
    longs = buffer(sizeof CASES[0].at, 2);
    for (wide = 0; wide < 2; wide++) {
        put_value("wide", wide);
        done();
        for (which = 0; which < MANY(CASES); which++) {
            const STRIP *strip = &CASES[which];
            for (at = 0; at < 12; at++) {
                narrow[at] = (unsigned short)strip->at[at];
            }
            update(halves, narrow);
            update(longs, strip->at);
            CTX(INDICES_CALL, CONTEXT2_IA_SET_INDEX_BUFFER)(context, wide ? longs : halves, wide ? 0x2A : 0x39, 0);
            CTX(NUMBER_CALL, CONTEXT2_IA_SET_PRIMITIVE_TOPOLOGY)(context, strip->topology);
            clear(&into, 0, 0, 0, 0);
            CTX(INDEXED_CALL, CONTEXT2_DRAW_INDEXED)(context, strip->many, 0, (LONG)strip->base);
            show("shape", &into, 1);
        }
    }
    ExitProcess(42);
}
