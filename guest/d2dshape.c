/*
 * Direct2D の楕円と、傾いた変換の長方形・ビットマップを塗った画素の縦断シナリオ。
 *
 * 24 x 16 画素のウィンドウの描画先へ、滑らかさ・変換・ブラシごとに描き、EndDraw の後のウィンドウの画素を書く。
 */
#include "d2dshape.h"

static const float turns[][6] = {
    {0.8660254f, 0.5f, -0.5f, 0.8660254f, 7.0f, -1.0f},  {0.70710677f, -0.70710677f, 0.70710677f, 0.70710677f, 1.0f, 9.0f},
    {1.0f, 0.0f, 0.6f, 1.0f, 0.3f, 0.2f},                {1.0f, 0.35f, 0.0f, 1.0f, 2.2f, -1.4f},
    {-0.4f, 1.1f, 1.3f, 0.2f, 6.5f, 0.75f},              {1.0f, 0.001f, 0.0f, 1.0f, 1.5f, 1.5f},
    {1.0f, 0.5f, 2.0f, 1.0f, 0.0f, 0.0f},                {0.0f, 1.3f, 1.1f, 0.0f, 0.4f, 0.7f},
};

static void ellipses(void) {
    static const float places[][4] = {
        {12.0f, 8.0f, 9.0f, 6.0f},   {12.5f, 8.5f, 5.0f, 5.0f},  {6.3f, 5.7f, 4.2f, 3.9f},   {12.0f, 8.0f, 0.5f, 7.0f},  {12.0f, 8.0f, 0.2f, 0.2f}, {12.0f, 8.0f, 0.0f, 5.0f},
        {12.0f, 8.0f, 5.0f, 0.0f},   {12.0f, 8.0f, -5.0f, 4.0f}, {0.0f, 0.0f, 10.0f, 7.0f},  {24.0f, 16.0f, 7.3f, 9.1f}, {12.0f, 8.0f, 40.0f, 9.0f}, {-60.0f, 8.0f, 70.0f, 70.0f},
        {12.0f, 600.0f, 600.0f, 595.0f}, {40.0f, 40.0f, 5.0f, 5.0f},
    };
    DWORD i, mode;
    for (mode = 0; mode < 2; mode++) {
        smoothing(mode);
        for (i = 0; i < sizeof places / sizeof places[0]; i++) {
            start();
            ellipse(target, places[i][0], places[i][1], places[i][2], places[i][3], opaque);
            ellipse(target, places[i][0] + 3.0f, places[i][1] + 1.0f, places[i][2], places[i][3], half);
            show(mode == 0 ? "ellipse.smooth" : "ellipse.aliased", end(target));
        }
    }
    smoothing(PER_PRIMITIVE);
}

static void turned(void) {
    DWORD i, mode;
    for (mode = 0; mode < 2; mode++) {
        smoothing(mode);
        for (i = 0; i < sizeof turns / sizeof turns[0]; i++) {
            start();
            SLOT(CALL1, target, TARGET_SET_TRANSFORM)(target, (DWORD)turns[i]);
            rectangle(target, 1.0f, 2.0f, 9.0f, 7.5f, opaque);
            rectangle(target, 6.0f, 1.0f, 13.0f, 6.0f, half);
            identity();
            show(mode == 0 ? "turn.rectangle.smooth" : "turn.rectangle.aliased", end(target));
            start();
            SLOT(CALL1, target, TARGET_SET_TRANSFORM)(target, (DWORD)turns[i]);
            ellipse(target, 8.0f, 6.0f, 6.0f, 3.5f, half);
            identity();
            show(mode == 0 ? "turn.ellipse.smooth" : "turn.ellipse.aliased", end(target));
        }
    }
    smoothing(PER_PRIMITIVE);
}

/* 線形グラデーションとビットマップを、傾けた形に塗る。 */
static void painted(void) {
    static const float stops[][5] = {{0.0f, 1.0f, 0.0f, 0.0f, 1.0f}, {0.4f, 0.0f, 1.0f, 0.0f, 0.5f}, {1.0f, 0.0f, 0.0f, 1.0f, 1.0f}};
    static const float ends[4] = {3.0f, 2.0f, 12.0f, 10.0f};
    static const float place[4] = {1.0f, 2.0f, 11.0f, 9.0f};
    static const float part[4] = {0.5f, 0.25f, 3.25f, 2.75f};
    void *collection = NULL, *brush = NULL;
    void *bitmap = bitmap_from(4, 4, picture, BGRA, PREMULTIPLIED, 96.0f);
    DWORD i, mode;
    SLOT(CALL5, target, TARGET_CREATE_GRADIENT_STOP_COLLECTION)(target, (DWORD)stops, 3, 0, 0, (DWORD)&collection);
    SLOT(CALL4, target, TARGET_CREATE_LINEAR_GRADIENT_BRUSH)(target, (DWORD)ends, 0, (DWORD)collection, (DWORD)&brush);
    for (mode = 0; mode < 2; mode++) {
        smoothing(mode);
        start();
        ellipse(target, 12.0f, 8.0f, 10.3f, 6.6f, brush);
        show("paint.ellipse", end(target));
        for (i = 0; i < 5; i++) {
            start();
            SLOT(CALL1, target, TARGET_SET_TRANSFORM)(target, (DWORD)turns[i]);
            rectangle(target, 1.0f, 2.0f, 12.0f, 9.0f, brush);
            identity();
            show("paint.gradient", end(target));
            start();
            SLOT(CALL1, target, TARGET_SET_TRANSFORM)(target, (DWORD)turns[i]);
            draw_bitmap(target, bitmap, place, 1.0f, NEAREST, NULL);
            identity();
            show("paint.nearest", end(target));
            start();
            SLOT(CALL1, target, TARGET_SET_TRANSFORM)(target, (DWORD)turns[i]);
            draw_bitmap(target, bitmap, place, 0.75f, LINEAR, NULL);
            identity();
            show("paint.linear", end(target));
            start();
            SLOT(CALL1, target, TARGET_SET_TRANSFORM)(target, (DWORD)turns[i]);
            draw_bitmap(target, bitmap, place, 1.0f, i % 2, part);
            identity();
            show("paint.part", end(target));
        }
    }
    smoothing(PER_PRIMITIVE);
    release(brush);
    release(collection);
    release(bitmap);
}

/* 一インチの点の数、切り抜き、有限でない数と大きい数。 */
static void edges(void) {
    static const DWORD odd[][4] = {
        {NAN, ONE, TEN, TEN}, {TEN, TEN, ENDLESS, FOUR}, {TEN, TEN, NAN, FOUR}, {TEN, TEN, HUGE, HUGE}, {HUGE, TEN, HUGE, FOUR}, {TEN, TEN, 0x4B800000u, 0x4B800000u}, {TEN, TEN, 0x49800000u, FOUR},
    };
    DWORD i, mode;
    for (mode = 0; mode < 2; mode++) {
        smoothing(mode);
        start();
        SLOT(CALL2, target, TARGET_SET_DPI)(target, bits(144.0f), bits(72.0f));
        SLOT(CALL1, target, TARGET_SET_TRANSFORM)(target, (DWORD)turns[0]);
        rectangle(target, 1.0f, 2.0f, 9.0f, 7.5f, opaque);
        ellipse(target, 6.0f, 12.0f, 4.0f, 6.5f, half);
        identity();
        SLOT(CALL2, target, TARGET_SET_DPI)(target, 0, 0);
        show("edge.dots", end(target));
        start();
        clip(4.4f, 2.7f, 17.6f, 12.2f, mode);
        ellipse(target, 11.0f, 8.0f, 9.0f, 6.0f, opaque);
        SLOT(CALL1, target, TARGET_SET_TRANSFORM)(target, (DWORD)turns[0]);
        rectangle(target, 1.0f, 2.0f, 9.0f, 7.5f, half);
        identity();
        unclip();
        show("edge.clip", end(target));
        for (i = 0; i < sizeof odd / sizeof odd[0]; i++) {
            start();
            SLOT(CALL2, target, TARGET_FILL_ELLIPSE)(target, (DWORD)odd[i], (DWORD)opaque);
            show("edge.odd", end(target));
        }
        /* 遠くまで伸びる、傾いた長方形。 */
        for (i = 0; i < 4; i++) {
            static const float far[] = {1000.0f, 100000.0f, 1000000.0f, 100000000.0f};
            start();
            SLOT(CALL1, target, TARGET_SET_TRANSFORM)(target, (DWORD)turns[0]);
            rectangle(target, 2.0f, 2.0f, far[i], 7.0f, opaque);
            rectangle(target, -far[i], -far[i], 3.0f, 3.0f, half);
            identity();
            show("edge.far", end(target));
        }
    }
    smoothing(PER_PRIMITIVE);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    shape_start("d2dshape");
    ellipses();
    turned();
    painted();
    edges();
    shape_end("d2dshape");
    ExitProcess(42);
}
