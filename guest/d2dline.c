/*
 * Direct2D の DrawLine と、FillRoundedRectangle・DrawRoundedRectangle の画素の縦断シナリオ。
 *
 * 太さ・滑らかさ・変換・線の書式と、潰れた線、半径が辺の半分を超える・負・0 の角の丸い長方形を 24 x 16 画素のウィンドウの描画先へ描く。
 */
#include "d2dstroke.h"

typedef void(__stdcall *LINEFN)(void *self, DWORD x0, DWORD y0, DWORD x1, DWORD y1, void *brush, DWORD width, void *style);

static const float tilt[6] = {0.8660254f, 0.5f, -0.5f, 0.8660254f, 6.0f, -3.0f};

static void segment(const float *ends, void *brush, float width, void *style) {
    SLOT(LINEFN, target, TARGET_DRAW_LINE)(target, bits(ends[0]), bits(ends[1]), bits(ends[2]), bits(ends[3]), brush, bits(width), style);
}

static void lines(void *half, void *opaque, void *style) {
    static const float ends[][4] = {
        {3.0f, 4.0f, 19.0f, 4.0f}, {3.0f, 4.5f, 19.0f, 4.5f}, {5.0f, 2.0f, 5.0f, 13.0f}, {5.5f, 13.0f, 5.5f, 2.0f},
        {3.0f, 3.0f, 20.0f, 12.0f}, {20.5f, 2.25f, 4.0f, 13.75f}, {9.0f, 7.0f, 9.0f, 7.0f},
    };
    static const float widths[] = {1.0f, 2.5f, 0.4f, 0.0f, -2.0f};
    DWORD i, mode;
    for (mode = 0; mode < 2; mode++) {
        smoothing(mode);
        for (i = 0; i < sizeof ends / sizeof ends[0]; i++) {
            start();
            segment(ends[i], opaque, 1.0f, NULL);
            show("line.place", end(target));
            start();
            segment(ends[i], half, 3.0f, style);
            show("line.style", end(target));
        }
        for (i = 0; i < sizeof widths / sizeof widths[0]; i++) {
            start();
            segment(ends[4], half, widths[i], NULL);
            show("line.width", end(target));
        }
        start();
        matrix_set(tilt);
        segment(ends[0], half, 2.0f, NULL);
        identity();
        show("line.transform", end(target));
    }
    smoothing(PER_PRIMITIVE);
}

static void rounds(void *half, void *opaque, void *style) {
    static const float places[][6] = {
        {3.0f, 2.0f, 20.0f, 13.0f, 4.0f, 3.0f},   {3.5f, 2.5f, 19.5f, 12.5f, 30.0f, 2.0f}, {20.0f, 13.0f, 3.0f, 2.0f, 4.0f, 4.0f},
        {3.0f, 2.0f, 20.0f, 13.0f, -5.0f, -3.0f}, {3.0f, 2.0f, 20.0f, 13.0f, 0.0f, 4.0f},  {9.0f, 2.0f, 9.0f, 13.0f, 3.0f, 3.0f},
    };
    DWORD i, mode;
    for (mode = 0; mode < 2; mode++) {
        smoothing(mode);
        for (i = 0; i < sizeof places / sizeof places[0]; i++) {
            start();
            SLOT(CALL2, target, TARGET_FILL_ROUNDED_RECTANGLE)(target, (DWORD)places[i], (DWORD)half);
            show("round.fill", end(target));
            start();
            SLOT(CALL4, target, TARGET_DRAW_ROUNDED_RECTANGLE)(target, (DWORD)places[i], (DWORD)opaque, bits(1.0f), 0);
            show("round.draw", end(target));
        }
        start();
        matrix_set(tilt);
        SLOT(CALL4, target, TARGET_DRAW_ROUNDED_RECTANGLE)(target, (DWORD)places[0], (DWORD)half, bits(3.0f), (DWORD)style);
        identity();
        show("round.style", end(target));
    }
    smoothing(PER_PRIMITIVE);
}

void entry(void) {
    void *half, *opaque, *style;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    paint_start("d2dline");
    half = solid(target, 1.0f, 0.5f, 0.25f, 0.5f);
    opaque = solid(target, 0.1f, 0.9f, 0.3f, 1.0f);
    style = style_from(2, 1, 0, 2, 4.0f, 0, 0.0f, NULL, 0);
    lines(half, opaque, style);
    rounds(half, opaque, style);
    release(style);
    release(half);
    release(opaque);
    release(target);
    target_end("d2dline");
    ExitProcess(42);
}
