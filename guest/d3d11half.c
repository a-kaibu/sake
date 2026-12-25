/*
 * Direct3D 11 の、半精度の描く先と 16 ビットの深さと、多重標本の印のあるラスタライザーの答え (体験版 35b2 の Unity が初めに描く形)。
 *
 * - 半精度の四つの要素への丸め方と、あふれ・小さい値・無限・NaN。
 * - 16 ビットの深さへの丸め方と、丸めた値どうしの比べ方。
 * - 標本が一つの描く先では、多重標本の印と -0.0 の傾きの偏りで画素が変わらないか。
 *
 * シェーダーは guest/d3d11draw_shaders.h。描いた先を staging へ写し、語かその畳んだ値 (FNV-1a) を書く。
 */
#include "d3d11paint.h"

static float word(DWORD bits) {
    union {
        DWORD bits;
        float value;
    } made = {bits};
    return made.value;
}

/* 1 画素だけの範囲に描く。 */
static void spot(DWORD x, DWORD y) {
    float view[6] = {(float)x, (float)y, 1, 1, 0, 1};
    CTX(RECTS_CALL, CONTEXT2_RS_SET_VIEWPORTS)(context, 1, view);
}

/* 半精度の描く先への丸め方。 */
static void halves(void) {
    static const DWORD EDGES[] = {
        0x00000000, 0x80000000, 0x3F800000, 0xBF800000, 0x7F800000, 0xFF800000, 0x7FC00000, 0xFFC00000, /* 0・1・無限・NaN */
        0x477FE000, 0x477FEFFF, 0x477FF000, 0x477FFFFF, 0x47800000, 0xC7800000, 0x7F7FFFFF, 0xFF7FFFFF, /* 65504 の先 */
        0x38800000, 0x387FFFFF, 0x387FC000, 0x387FE000, 0x33800000, 0x33000000, 0x33000001, 0x32FFFFFF, /* 正規の下と、一番小さい値 */
        0x33C00000, 0x34200000, 0xB3800000, 0xB3000001, 0x00800000, 0x007FFFFF, 0x80000001, 0x2F800000,
        0x3F801000, 0x3F801001, 0x3F800FFF, 0x3F803000, 0x3F802FFF, 0x3F803001, 0xBF801000, 0xBF803000, /* 半分とその隣 */
        0x3FFFF000, 0x3FFFEFFF, 0x3FFFFFFF, 0x3F7FF000, 0x3F7FFFFF, 0x3DCCCCCD, 0x3EAAAAAB, 0x40490FDB,
        0x7F800001, 0x7FFFFFFF, 0xFFA00000, 0xFF800001, /* 仮数の違う NaN */
    };
    TARGET into = target_over(16, 12, FOUR_HALVES, DEEP_SHORT);
    DWORD i;
    void *plain = shader(PS_PASS, sizeof PS_PASS);
    use(plain);
    clear(&into, 0.25f, -2.0f, 1.0f / 3.0f, 100000.0f);
    show("half.clear", &into, 0);
    for (i = 0; i < MANY(EDGES) / 4; i++) {
        const DWORD *four = &EDGES[4 * i];
        spot(i % 16, i / 16);
        whole(0.5f, word(four[0]), word(four[1]), word(four[0]), word(four[1]), word(four[2]), word(four[3]));
    }
    for (i = 16; i < 16 * 12; i++) {
        /* 半精度の端の近くの指数と、任意の仮数。 */
        DWORD bits[4], part;
        for (part = 0; part < 4; part++) {
            bits[part] = (next() & 1) << 31 | (102 + next() % 42) << 23 | (next() & 0x7FFFFF);
        }
        spot(i % 16, i / 16);
        whole(0.5f, word(bits[0]), word(bits[1]), word(bits[0]), word(bits[1]), word(bits[2]), word(bits[3]));
    }
    show("half", &into, 1);
    drop(&into);
    release(plain);
}

/* 16 ビットの深さの丸め方と、丸めた後の比べ方。 */
static void shallows(void) {
    static const DWORD LESS[13] = {1, 1, 2, 0, 0xFFFF, 1, 1, 1, 8, 1, 1, 1, 8};
    static const DWORD EQUAL[13] = {1, 1, 3, 0, 0xFFFF, 1, 1, 1, 8, 1, 1, 1, 8};
    TARGET into = target_over(16, 12, BYTES, DEEP_SHORT);
    TEXTURE2 deep = {16, 12, 1, 1, DEEP_SHORT, 1, 0, USAGE_DEFAULT, BIND_DSV, 0, 0};
    void *plain = shader(PS_PASS, sizeof PS_PASS), *less = state(DEVICE3_CREATE_DEPTH_STENCIL_STATE, LESS), *equal = state(DEVICE3_CREATE_DEPTH_STENCIL_STATE, EQUAL);
    DWORD i;
    use(plain);
    clear(&into, 0, 0, 0, 0);
    CTX(CLEAR_DEPTH, CONTEXT2_CLEAR_DEPTH_STENCIL_VIEW)(context, into.deep_view, 1, 0.7f, 0);
    show_memory("deep.clear", into.deep, &deep, 0);
    CTX(CLEAR_DEPTH, CONTEXT2_CLEAR_DEPTH_STENCIL_VIEW)(context, into.deep_view, 1, 1.0f, 0);
    CTX(DEPTH_CALL, CONTEXT2_OM_SET_DEPTH_STENCIL_STATE)(context, less, 0);
    for (i = 0; i < 16 * 12; i++) {
        /* 65535 分の整数の、半分とその隣。 */
        DWORD step = i < 8 ? i : next() % 65535;
        float edge = ((float)step + 0.5f) / 65535.0f;
        union {
            float value;
            DWORD bits;
        } near = {edge};
        near.bits += i % 3 - 1;
        spot(i % 16, i / 16);
        whole(near.value, 0.25f, 0.5f, 0.25f, 0.5f, 0.75f, 1);
    }
    show_memory("deep", into.deep, &deep, 1);
    CTX(DEPTH_CALL, CONTEXT2_OM_SET_DEPTH_STENCIL_STATE)(context, equal, 0);
    seed = 1;
    clear(&into, 0, 0, 0, 0);
    CTX(CLEAR_DEPTH, CONTEXT2_CLEAR_DEPTH_STENCIL_VIEW)(context, into.deep_view, 1, 0.5f, 0);
    for (i = 0; i < 16 * 12; i++) {
        /* 0.5 は 32768 (32767.5 の半分は上)。その前後の、丸めれば同じ値と違う値。 */
        float value = (32766.0f + (float)i / 64.0f) / 65535.0f;
        spot(i % 16, i / 16);
        whole(value, 0.25f, 0.5f, 0.25f, 0.5f, 0.75f, 1);
    }
    show("deep.equal", &into, 1);
    CTX(DEPTH_CALL, CONTEXT2_OM_SET_DEPTH_STENCIL_STATE)(context, less, 0);
    clear(&into, 0, 0, 0, 0);
    CTX(CLEAR_DEPTH, CONTEXT2_CLEAR_DEPTH_STENCIL_VIEW)(context, into.deep_view, 1, 0.5f, 0);
    for (i = 0; i < 16 * 12; i++) {
        spot(i % 16, i / 16);
        whole((32766.0f + (float)i / 64.0f) / 65535.0f, 0.25f, 0.5f, 0.25f, 0.5f, 0.75f, 1);
    }
    show("deep.less", &into, 1);
    CTX(DEPTH_CALL, CONTEXT2_OM_SET_DEPTH_STENCIL_STATE)(context, NULL, 0);
    drop(&into);
    release(plain);
    release(less);
    release(equal);
}

/* 多重標本の印と -0.0 の傾きの偏りの組ごとの、同じ三角形。 */
static void marks(void) {
    TARGET into = target(32, 32, BYTES);
    void *plain = shader(PS_PASS, sizeof PS_PASS);
    DWORD i, turn;
    use(plain);
    for (i = 0; i < 4; i++) {
        /* 塗り・裏も描く・反時計回り・偏り・偏りの限り・傾きの偏り・奥の切り取り・矩形・多重標本・線の滑らかさ。 */
        DWORD desc[10] = {3, 1, 0, 0, 0, i & 1 ? 0x80000000u : 0, 1, 0, i >> 1, 0};
        void *made = state(DEVICE3_CREATE_RASTERIZER_STATE, desc);
        CTX(ONE_CALL, CONTEXT2_RS_SET_STATE)(context, made);
        seed = 7;
        clear(&into, 0, 0, 0, 0);
        for (turn = 0; turn < 12; turn++) {
            DWORD at;
            for (at = 0; at < 3; at++) {
                float x = ((float)(LONG)(next() % 512) - 256.0f) / 256.0f, y = ((float)(LONG)(next() % 512) - 256.0f) / 256.0f;
                corner(at, x, y, (float)(next() % 256) / 256.0f, 1, (float)(next() % 256) / 256.0f, (float)(next() % 256) / 256.0f, (float)(next() % 256) / 256.0f, 1);
            }
            draw(3);
        }
        put_value("marks", i);
        show("", &into, 0);
        show_memory("marks.depth", into.deep, &(TEXTURE2){32, 32, 1, 1, DEEP, 1, 0, USAGE_DEFAULT, BIND_DSV, 0, 0}, 0);
        CTX(ONE_CALL, CONTEXT2_RS_SET_STATE)(context, NULL);
        release(made);
    }
    drop(&into);
    release(plain);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d11half: start\r\n");
    open_paint();
    halves();
    shallows();
    marks();
    put("d3d11half: end\r\n");
    ExitProcess(42);
}
