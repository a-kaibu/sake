/*
 * Direct2D の線の書式と旗の、端の場合の画素の縦断シナリオ。
 *
 * 点線のずれと長さの端の場合、つぶれた長方形の点線、線の旗 (引かない線と丸い角)、グラデーションで引く線、誤りの引数を、滑らかさごとに描く。
 */
#include "d2dstroke.h"

#define UNSTROKED 1u
#define ROUND_JOIN 2u

static const float tilt[6] = {0.8660254f, 0.5f, -0.5f, 0.8660254f, 6.0f, -3.0f};
static const float corner[] = {3.0f, 13.0f, 9.0f, 3.0f, 12.5f, 12.0f, 21.0f, 9.0f};
static const float wave[] = {8.0f, -12.0f, 14.0f, 28.0f, 21.0f, 8.0f};
static const float place[4] = {4.0f, 3.0f, 19.0f, 12.0f};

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

static void frames(const char *name, const float *box, float width, void *style) {
    DWORD mode;
    for (mode = 0; mode < 2; mode++) {
        smoothing(mode);
        start();
        frame(box, half, width, style);
        show(name, end(target));
    }
    smoothing(PER_PRIMITIVE);
}

static void dashes(void) {
    static const DWORD odd[] = {0x7FC00000u, 0x7F800000u};
    static const float offsets[] = {-1.5f, 100.3f, -1.0e10f, 7.0f};
    static const float lengths[][3] = {{3.0f, 1.0f, 2.0f}, {0.01f, 0.02f, 0.01f}, {0.0f, 0.0f, 0.0f}, {-2.0f, 1.5f, 1.0f}, {0.0f, 1.3f, 0.0f}, {2.0f, 1.0f, 0.0f}};
    static const float boxes[][4] = {{5.0f, 8.0f, 19.0f, 8.0f}, {12.0f, 3.0f, 12.0f, 13.0f}, {12.0f, 8.0f, 12.0f, 8.0f}, {4.5f, 3.5f, 18.0f, 11.0f}};
    void *sink = NULL, *path = path_new(&sink), *curve, *style;
    float special[3];
    DWORD i, k;
    polygon(sink, corner, 4, FILLED, CLOSED);
    path_close(sink);
    curve = path_new(&sink);
    figure(sink, 3.0f, 8.0f, FILLED);
    bezier(sink, wave);
    line_to(sink, 14.0f, 14.0f);
    finish(sink, OPEN);
    path_close(sink);
    for (i = 0; i < 4; i++) {
        style = style_from(1, 3, i, i, 3.0f, 5, offsets[i], lengths[0], 3);
        both("offset.path", path, 1.5f, style);
        both("offset.curve", curve, 1.5f, style);
        release(style);
    }
    for (i = 1; i < 6; i++) {
        style = style_from(2, 0, i % 4, 0, 10.0f, 5, 0.3f, lengths[i], 3);
        both("length.path", path, 2.0f, style);
        both("length.curve", curve, 2.0f, style);
        for (k = 0; k < 4; k++) {
            frames("length.frame", boxes[k], 3.0f, style);
        }
        release(style);
    }
    for (i = 0; i < 2; i++) {
        special[0] = 2.0f;
        special[1] = ((const float *)odd)[i];
        special[2] = 1.0f;
        style = style_from(0, 0, 0, 0, 10.0f, 5, 0.0f, special, 3);
        both("length.odd", path, 2.0f, style);
        release(style);
        style = style_from(0, 0, 0, 0, 10.0f, 1, special[1], NULL, 0);
        both("offset.odd", path, 2.0f, style);
        release(style);
    }
    for (i = 0; i < 4; i++) {
        style = style_from(0, 0, i, i, 10.0f, 0, 0.0f, NULL, 0);
        for (k = 0; k < 4; k++) {
            frames("solid.frame", boxes[k], 3.0f, style);
        }
        release(style);
    }
    release(path);
    release(curve);
}

/* 線ごとに旗を変えた、閉じた道と開いた道。 */
static void flags(void) {
    static const DWORD marks[][4] = {{0, UNSTROKED, 0, 0}, {UNSTROKED, 0, 0, UNSTROKED}, {0, ROUND_JOIN, 0, 0}, {ROUND_JOIN, 0, ROUND_JOIN, ROUND_JOIN}, {UNSTROKED | ROUND_JOIN, 0, UNSTROKED, 0}, {UNSTROKED, UNSTROKED, UNSTROKED, UNSTROKED}, {4, 0, 0, 0}};
    void *style = style_from(1, 3, 2, 0, 10.0f, 1, 0.5f, NULL, 0);
    DWORD i, k, closed;
    for (closed = 0; closed < 2; closed++) {
        for (i = 0; i < sizeof marks / sizeof marks[0]; i++) {
            void *sink = NULL, *path = path_new(&sink);
            figure(sink, corner[0], corner[1], FILLED);
            for (k = 0; k < 3; k++) {
                SLOT(CALL1, sink, SINK_SET_SEGMENT_FLAGS)(sink, marks[i][k]);
                if (k == 1) {
                    static const float bend[] = {14.0f, 1.0f, 8.0f, 9.0f, 12.5f, 12.0f};
                    bezier(sink, bend);
                } else {
                    line_to(sink, corner[k * 2 + 2], corner[k * 2 + 3]);
                }
            }
            SLOT(CALL1, sink, SINK_SET_SEGMENT_FLAGS)(sink, marks[i][3]);
            finish(sink, closed);
            path_close(sink);
            start();
            geometry(path, opaque);
            show("flag.fill", end(target));
            both("flag.line", path, 3.0f, NULL);
            both("flag.dash", path, 2.0f, style);
            release(path);
        }
    }
    release(style);
}

static void painted(void) {
    static const float stops[][5] = {{0.0f, 1.0f, 0.0f, 0.0f, 1.0f}, {1.0f, 0.0f, 0.0f, 1.0f, 0.5f}};
    static const float ends[4] = {3.0f, 2.0f, 20.0f, 10.0f};
    static const float round_shape[4] = {12.0f, 8.0f, 9.0f, 5.0f};
    void *collection = NULL, *brush = NULL;
    DWORD i, mode;
    SLOT(CALL5, target, TARGET_CREATE_GRADIENT_STOP_COLLECTION)(target, (DWORD)stops, 2, 0, 0, (DWORD)&collection);
    SLOT(CALL4, target, TARGET_CREATE_LINEAR_GRADIENT_BRUSH)(target, (DWORD)ends, 0, (DWORD)collection, (DWORD)&brush);
    for (mode = 0; mode < 2; mode++) {
        smoothing(mode);
        for (i = 0; i < 4; i++) {
            start();
            if (i >= 2) {
                matrix_set(tilt);
            }
            if (i & 1) {
                ring(round_shape, brush, 3.0f, NULL);
            } else {
                frame(place, brush, 3.0f, NULL);
            }
            identity();
            show("paint.line", end(target));
        }
        start();
        frame(place, brush, 30.0f, NULL);
        show("paint.thick", end(target));
    }
    smoothing(PER_PRIMITIVE);
    release(brush);
    release(collection);
}

static void faults(void) {
    static const DWORD odd[] = {0x7FC00000u, 0x7F800000u, 0xFF800000u};
    static const DWORD plain[7] = {0, 0, 0, 0, 0x41200000u, 0, 0};
    float box[4];
    void *other = NULL, *style = NULL, *sink = NULL, *path = path_new(&sink);
    DWORD i, k;
    polygon(sink, corner, 4, FILLED, CLOSED);
    path_close(sink);
    line("other", D2D1CreateFactory(0, d2d_faces[1].iid, NULL, &other));
    line("other.style", SLOT(CALL4, other, FACTORY_CREATE_STROKE_STYLE)(other, (DWORD)plain, 0, 0, (DWORD)&style));
    for (i = 0; i < 3; i++) {
        start();
        if (i == 0) {
            frame(place, half, 2.0f, style);
        } else if (i == 1) {
            ring(place, half, 2.0f, style);
        } else {
            trace(path, half, 2.0f, style);
        }
        show("fault.style", end(target));
    }
    release(style);
    release(other);
    style = style_from(0, 0, 0, 1, 10.0f, 0, 0.0f, NULL, 0);
    for (i = 0; i < 3; i++) {
        float value = ((const float *)odd)[i];
        start();
        frame(place, half, value, NULL);
        frame(place, half, value, style);
        ring(place, half, value, NULL);
        trace(path, half, value, NULL);
        show("fault.width", end(target));
        for (k = 0; k < 4; k++) {
            box[0] = place[0];
            box[1] = place[1];
            box[2] = place[2];
            box[3] = place[3];
            box[k] = value;
            start();
            frame(box, half, 2.0f, NULL);
            frame(box, half, 2.0f, style);
            ring(box, half, 2.0f, NULL);
            show("fault.number", end(target));
        }
    }
    frame(place, half, 2.0f, NULL);
    ring(place, half, 2.0f, NULL);
    trace(path, half, 2.0f, NULL);
    begin(target);
    line("fault.outside", end(target));
    release(style);
    release(path);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    shape_start("d2ddash");
    dashes();
    flags();
    painted();
    faults();
    shape_end("d2ddash");
    ExitProcess(42);
}
