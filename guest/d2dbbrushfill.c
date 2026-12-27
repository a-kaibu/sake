/*
 * Direct2D のビットマップのブラシで塗った画素の縦断シナリオ。
 *
 * 24 x 16 画素の描画先へ塗り、EndDraw の後の画素を書く (前の行と同じ行は =)。引き方、範囲の外の塗り方、ブラシと描画先の変換、
 * ビットマップの大きさと形式、長方形の端と図形ごとに描く。
 */
#include "d2dpaint.h"

static void *bitmap_brush(void *bitmap, DWORD across, DWORD down, DWORD mode, const float *brush_properties) {
    DWORD modes[3];
    void *made = NULL;
    modes[0] = across;
    modes[1] = down;
    modes[2] = mode;
    SLOT(CALL4, target, TARGET_CREATE_BITMAP_BRUSH)(target, (DWORD)bitmap, (DWORD)modes, (DWORD)brush_properties, (DWORD)&made);
    return made;
}

static void painted(const char *name, void *brush, float left, float top, float right, float bottom) {
    start();
    rectangle(target, left, top, right, bottom, brush);
    show(name, end(target));
}

static void draw(const char *name, void *brush) {
    painted(name, brush, 1.0f, 1.0f, 23.0f, 15.0f);
    release(brush);
}

void entry(void) {
    /* 濃さ、変換の 6 個の数。 */
    static const float brushes[][7] = {
        {1.0f, 1.0f, 0.0f, 0.0f, 1.0f, 0.0f, 0.0f},   {1.0f, 3.0f, 0.0f, 0.0f, 2.5f, 1.3f, 0.7f},  {1.0f, 2.7f, 0.0f, 0.0f, 3.1f, 5.45f, 3.2f},
        {1.0f, 0.0f, 2.0f, -3.0f, 0.0f, 14.0f, 2.0f}, {1.0f, 2.5f, 0.75f, 0.0f, 2.0f, 2.0f, 1.0f}, {1.0f, 2.4f, 1.8f, -1.8f, 2.4f, 8.0f, -2.0f},
        {1.0f, -2.0f, 0.0f, 0.0f, -3.0f, 12.0f, 9.0f}, {0.5f, 3.0f, 0.0f, 0.0f, 3.0f, 2.5f, 1.5f},
    };
    static const DWORD extends[][2] = {{0, 0}, {1, 1}, {2, 2}, {1, 2}};
    static const float targets[][6] = {{2.0f, 0.0f, 0.0f, 1.0f, -6.0f, 0.0f}, {0.0f, 1.0f, -1.0f, 0.0f, 20.0f, -4.0f}, {1.0f, 0.25f, 0.0f, 1.0f, 0.5f, -2.0f}};
    static DWORD wide[15];
    void *square, *odd, *ignored, *fine, *mask, *brush;
    DWORD i, k, mode;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    paint_start("d2dbbrushfill");
    for (i = 0; i < 15; i++) {
        wide[i] = picture[(i * 7) % 16];
    }
    square = bitmap_from(4, 4, picture, BGRA, PREMULTIPLIED, 96.0f);
    odd = bitmap_from(5, 3, wide, BGRA, PREMULTIPLIED, 96.0f);
    ignored = bitmap_from(4, 4, picture, BGRA, 3, 96.0f);
    fine = bitmap_from(4, 4, picture, BGRA, PREMULTIPLIED, 144.0f);
    mask = bitmap_from(4, 4, picture, 65, PREMULTIPLIED, 96.0f);
    brush = NULL;
    SLOT(CALL4, target, TARGET_CREATE_BITMAP_BRUSH)(target, (DWORD)square, 0, 0, (DWORD)&brush);
    draw("bbrush.default", brush);
    for (mode = 0; mode < 2; mode++) {
        for (i = 0; i < sizeof brushes / sizeof brushes[0]; i++) {
            draw("bbrush.square", bitmap_brush(square, 1, 2, mode, brushes[i]));
            draw("bbrush.odd", bitmap_brush(odd, 2, 1, mode, brushes[i]));
        }
        for (k = 0; k < 4; k++) {
            draw("bbrush.extend", bitmap_brush(square, extends[k][0], extends[k][1], mode, brushes[2]));
        }
        draw("bbrush.ignored", bitmap_brush(ignored, 1, 1, mode, brushes[1]));
        draw("bbrush.fine", bitmap_brush(fine, 1, 1, mode, brushes[1]));
        for (i = 0; i < 3; i++) {
            /* 傾ける描画先の変換と傾けるブラシの組は、画素の境の上の引き方が分かっていないので描かない。 */
            for (k = 0; k < (i == 2 ? 1u : 2u); k++) {
                brush = bitmap_brush(square, 1, 1, mode, brushes[k == 0 ? 1 : 4]);
                start();
                SLOT(CALL1, target, TARGET_SET_TRANSFORM)(target, (DWORD)targets[i]);
                rectangle(target, 3.0f, 2.0f, 21.0f, 14.0f, brush);
                transform(target, 1.0f, 0.0f, 0.0f, 1.0f, 0.0f, 0.0f);
                show("bbrush.target", end(target));
                release(brush);
            }
        }
        brush = bitmap_brush(square, 1, 1, mode, brushes[1]);
        for (k = 0; k < 2; k++) {
            static const float ellipse[4] = {12.0f, 8.0f, 9.0f, 6.5f};
            smoothing(k);
            painted("bbrush.edge", brush, 1.3f, 1.6f, 22.4f, 14.7f);
            start();
            SLOT(CALL2, target, TARGET_FILL_ELLIPSE)(target, (DWORD)ellipse, (DWORD)brush);
            show("bbrush.ellipse", end(target));
        }
        smoothing(PER_PRIMITIVE);
        release(brush);
    }
    brush = bitmap_brush(mask, 0, 0, NEAREST, NULL);
    painted("bbrush.mask", brush, 1.0f, 1.0f, 23.0f, 15.0f);
    release(brush);
    release(mask);
    release(fine);
    release(ignored);
    release(odd);
    release(square);
    release(target);
    target_end("d2dbbrushfill");
    ExitProcess(42);
}
