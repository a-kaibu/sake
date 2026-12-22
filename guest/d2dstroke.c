/*
 * Direct2D の DrawRectangle・DrawEllipse・DrawGeometry が引いた線の画素の縦断シナリオ。
 *
 * 太さ・滑らかさ・変換・線の書式 (端・角・尖りの限り・点線) ごとに 24 x 16 画素のウィンドウの描画先へ引き、EndDraw の後の画素を書く。
 */
#include "d2dshape.h"

static const float widths[] = {1.0f, 2.0f, 3.3f, 0.4f, 0.0f, -2.0f, 30.0f};
static const float tilt[6] = {0.8660254f, 0.5f, -0.5f, 0.8660254f, 6.0f, -3.0f};
static const float uneven[6] = {1.8f, 0.0f, 0.0f, 0.6f, -4.0f, 3.0f};
static const float corner[] = {3.0f, 13.0f, 9.0f, 3.0f, 12.5f, 12.0f, 21.0f, 9.0f};

static void frame(const float *place, void *brush, float width, void *style) {
    SLOT(CALL4, target, TARGET_DRAW_RECTANGLE)(target, (DWORD)place, (DWORD)brush, bits(width), (DWORD)style);
}

static void ring(const float *place, void *brush, float width, void *style) {
    SLOT(CALL4, target, TARGET_DRAW_ELLIPSE)(target, (DWORD)place, (DWORD)brush, bits(width), (DWORD)style);
}

static void trace(void *shape, void *brush, float width, void *style) {
    SLOT(CALL4, target, TARGET_DRAW_GEOMETRY)(target, (DWORD)shape, (DWORD)brush, bits(width), (DWORD)style);
}

/* 端 (始め・終わり・点線)、角、尖りの限り、点線の種類とずれ。 */
static void *style_from(DWORD start_cap, DWORD end_cap, DWORD dash_cap, DWORD join, float limit, DWORD dash, float offset, const float *dashes, DWORD count) {
    void *made = NULL;
    DWORD value[7], hr;
    value[0] = start_cap;
    value[1] = end_cap;
    value[2] = dash_cap;
    value[3] = join;
    value[4] = bits(limit);
    value[5] = dash;
    value[6] = bits(offset);
    hr = SLOT(CALL4, factory, FACTORY_CREATE_STROKE_STYLE)(factory, (DWORD)value, (DWORD)dashes, count, (DWORD)&made);
    if (hr != 0) {
        line("style", hr);
    }
    return made;
}

static void frames(void) {
    static const float places[][4] = {{4.0f, 3.0f, 19.0f, 12.0f}, {4.5f, 3.5f, 18.5f, 11.5f}, {18.3f, 11.8f, 5.1f, 4.2f}, {8.0f, 3.0f, 8.0f, 12.0f}, {9.0f, 7.0f, 9.0f, 7.0f}};
    DWORD i, mode;
    for (mode = 0; mode < 2; mode++) {
        smoothing(mode);
        for (i = 0; i < sizeof widths / sizeof widths[0]; i++) {
            start();
            frame(places[0], half, widths[i], NULL);
            show("frame.width", end(target));
        }
        for (i = 0; i < sizeof places / sizeof places[0]; i++) {
            start();
            frame(places[i], opaque, 1.0f, NULL);
            frame(places[i], half, 2.5f, NULL);
            show("frame.place", end(target));
        }
        for (i = 0; i < 2; i++) {
            start();
            SLOT(CALL1, target, TARGET_SET_TRANSFORM)(target, (DWORD)(i == 0 ? tilt : uneven));
            frame(places[0], half, 2.0f, NULL);
            identity();
            show("frame.transform", end(target));
        }
    }
    smoothing(PER_PRIMITIVE);
}

static void rings(void) {
    static const float places[][4] = {{12.0f, 8.0f, 9.0f, 5.0f}, {12.5f, 8.5f, 5.0f, 5.0f}, {12.0f, 8.0f, 6.0f, 0.0f}, {12.0f, 8.0f, 0.0f, 0.0f}, {12.0f, 8.0f, -7.0f, 5.5f}};
    DWORD i, mode;
    for (mode = 0; mode < 2; mode++) {
        smoothing(mode);
        for (i = 0; i < sizeof widths / sizeof widths[0]; i++) {
            start();
            ring(places[0], half, widths[i], NULL);
            show("ring.width", end(target));
        }
        for (i = 0; i < sizeof places / sizeof places[0]; i++) {
            start();
            ring(places[i], opaque, 1.5f, NULL);
            show("ring.place", end(target));
        }
        for (i = 0; i < 2; i++) {
            start();
            SLOT(CALL1, target, TARGET_SET_TRANSFORM)(target, (DWORD)(i == 0 ? tilt : uneven));
            ring(places[0], half, 2.0f, NULL);
            identity();
            show("ring.transform", end(target));
        }
    }
    smoothing(PER_PRIMITIVE);
}

static void both(const char *name, void *shape, float width, void *style) {
    DWORD mode;
    for (mode = 0; mode < 2; mode++) {
        smoothing(mode);
        start();
        trace(shape, half, width, style);
        show(name, end(target));
    }
    smoothing(PER_PRIMITIVE);
}

static void traces(void) {
    static const float wave[] = {8.0f, -12.0f, 14.0f, 28.0f, 21.0f, 8.0f};
    static const float custom[] = {1.5f, 0.5f, 0.0f, 1.0f};
    static const float round_corner[6] = {3.0f, 2.0f, 21.0f, 14.0f, 5.0f, 4.0f};
    static const float place[4] = {4.0f, 3.0f, 19.0f, 12.0f};
    static const float round_shape[4] = {12.0f, 8.0f, 9.0f, 5.0f};
    void *sink = NULL, *opened, *closed, *curve, *point, *rounded, *style;
    DWORD i;
    opened = path_new(&sink);
    polygon(sink, corner, 4, FILLED, OPEN);
    path_close(sink);
    closed = path_new(&sink);
    polygon(sink, corner, 4, HOLLOW, CLOSED);
    path_close(sink);
    curve = path_new(&sink);
    figure(sink, 3.0f, 8.0f, FILLED);
    bezier(sink, wave);
    finish(sink, OPEN);
    path_close(sink);
    point = path_new(&sink);
    figure(sink, 12.0f, 8.0f, FILLED);
    line_to(sink, 12.0f, 8.0f);
    finish(sink, OPEN);
    path_close(sink);
    rounded = shape_from(FACTORY_CREATE_ROUNDED_RECTANGLE_GEOMETRY, round_corner);
    for (i = 0; i < 4; i++) {
        both("trace.open", opened, widths[i], NULL);
        both("trace.closed", closed, widths[i], NULL);
        both("trace.curve", curve, widths[i], NULL);
        both("trace.rounded", rounded, widths[i], NULL);
    }
    both("trace.point", point, 4.0f, NULL);
    /* 端の形の四通りと、角の形の四通り。 */
    for (i = 0; i < 4; i++) {
        style = style_from(i, 3 - i, 0, i, 10.0f, 0, 0.0f, NULL, 0);
        both("style.open", opened, 3.0f, style);
        both("style.closed", closed, 3.0f, style);
        both("style.curve", curve, 3.0f, style);
        both("style.point", point, 4.0f, style);
        release(style);
    }
    for (i = 0; i < 3; i++) {
        static const float limits[] = {1.0f, 1.8f, 0.5f};
        style = style_from(0, 0, 0, 0, limits[i], 0, 0.0f, NULL, 0);
        both("style.limit", opened, 3.0f, style);
        release(style);
    }
    /* 点線の種類ごと。 */
    for (i = 1; i < 6; i++) {
        style = style_from(0, 1, i % 4, 0, 10.0f, i, 0.5f * (float)i, i == 5 ? custom : NULL, i == 5 ? 4 : 0);
        both("dash.open", opened, 2.0f, style);
        both("dash.closed", closed, 1.0f, style);
        both("dash.curve", curve, 2.0f, style);
        start();
        frame(place, opaque, 1.0f, style);
        ring(round_shape, half, 2.0f, style);
        show("dash.shapes", end(target));
        release(style);
    }
    release(opened);
    release(closed);
    release(curve);
    release(point);
    release(rounded);
}

void entry(void) {
    shape_start("d2dstroke");
    frames();
    rings();
    traces();
    shape_end("d2dstroke");
    ExitProcess(42);
}
