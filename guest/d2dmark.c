/*
 * Direct2D の線の旗の、組み合わせの画素の縦断シナリオ。
 *
 * 引かない線との境の端の形、閉じた図形の始めの点の前後だけを引く線、旗のある弧、変換した図形と図形の集まりの旗、線の終わりが始めの点に
 * 戻る図形を、実線と点線で描く。
 */
#include "d2dstroke.h"

#define UNSTROKED 1u
#define ROUND_JOIN 2u

static const float corner[] = {4.0f, 12.0f, 9.0f, 3.0f, 14.0f, 12.0f, 20.0f, 4.0f};
static const float tilt[6] = {0.8660254f, 0.3f, -0.4f, 0.9f, 5.0f, -1.0f};
static void *styles[4];

static void mark(void *sink, DWORD flags) {
    SLOT(CALL1, sink, SINK_SET_SEGMENT_FLAGS)(sink, flags);
}

static void drawn(const char *name, void *shape, float width) {
    DWORD i;
    for (i = 0; i < 4; i++) {
        start();
        trace(shape, half, width, styles[i]);
        show(name, end(target));
    }
}

/* 四つの線の旗 `marks` の図形。`back` なら、最後に始めの点へ戻る線を足す。 */
static void *marked(const DWORD *marks, DWORD closed, DWORD back) {
    void *sink = NULL, *path = path_new(&sink);
    DWORD k;
    figure(sink, corner[0], corner[1], FILLED);
    for (k = 0; k < 3; k++) {
        mark(sink, marks[k]);
        line_to(sink, corner[k * 2 + 2], corner[k * 2 + 3]);
    }
    mark(sink, marks[3]);
    if (back) {
        line_to(sink, corner[0], corner[1]);
        mark(sink, marks[4]);
    }
    finish(sink, closed);
    path_close(sink);
    return path;
}

static void splits(void) {
    static const DWORD marks[][5] = {
        {0, UNSTROKED, 0, 0, 0}, {0, 0, 0, UNSTROKED, UNSTROKED}, {UNSTROKED, 0, 0, 0, 0}, {0, 0, UNSTROKED, UNSTROKED, 0},
        {ROUND_JOIN, UNSTROKED, 0, 0, 0}, {ROUND_JOIN, 0, 0, 0, 0}, {0, 0, 0, ROUND_JOIN, 0}, {0, UNSTROKED, 0, UNSTROKED, 0}, {0, 0, 0, 0, UNSTROKED},
    };
    DWORD i, closed;
    for (i = 0; i < sizeof marks / sizeof marks[0]; i++) {
        for (closed = 0; closed < 2; closed++) {
            void *path = marked(marks[i], closed, 0);
            drawn(closed ? "split.closed" : "split.open", path, 3.0f);
            release(path);
        }
        void *path = marked(marks[i], CLOSED, 1);
        drawn("split.back", path, 3.0f);
        release(path);
    }
}

/* 弧と、旗を曲線の途中で変えた図形。 */
static void bends(void) {
    static const DWORD marks[][3] = {{UNSTROKED, 0, 0}, {0, UNSTROKED, 0}, {ROUND_JOIN, 0, ROUND_JOIN}, {0, ROUND_JOIN, UNSTROKED}};
    static const float curve[] = {12.0f, 16.0f, 16.0f, 2.0f, 20.0f, 10.0f};
    DWORD i;
    for (i = 0; i < 4; i++) {
        void *sink = NULL, *path = path_new(&sink);
        figure(sink, 3.0f, 10.0f, FILLED);
        mark(sink, marks[i][0]);
        arc(sink, 11.0f, 9.0f, 4.0f, 6.0f, 20.0f, 1, 0);
        mark(sink, marks[i][1]);
        bezier(sink, curve);
        mark(sink, marks[i][2]);
        finish(sink, CLOSED);
        path_close(sink);
        drawn("bend", path, 2.0f);
        release(path);
    }
}

/* 旗のある図形を、変換と集まりと描画先の行列の中に置く。 */
static void nested(void) {
    static const DWORD marks[5] = {ROUND_JOIN, UNSTROKED, 0, ROUND_JOIN, 0};
    void *path = marked(marks, CLOSED, 0), *moved = transformed_from(path, tilt), *members[2], *group = NULL;
    members[0] = path;
    members[1] = moved;
    SLOT(CALL4, factory, FACTORY_CREATE_GEOMETRY_GROUP)(factory, 0, (DWORD)members, 2, (DWORD)&group);
    drawn("nest.moved", moved, 2.0f);
    drawn("nest.group", group, 1.5f);
    matrix_set(tilt);
    drawn("nest.placed", path, 2.0f);
    identity();
    release(group);
    release(moved);
    release(path);
}

/* 短くて飛ばす線と、長さの無い線の旗。 */
static void stills(void) {
    static const DWORD marks[][3] = {{UNSTROKED, 0, 0}, {0, UNSTROKED, 0}, {0, 0, UNSTROKED}, {UNSTROKED, 0, UNSTROKED}, {ROUND_JOIN, ROUND_JOIN, 0}};
    DWORD i, closed;
    for (i = 0; i < 5; i++) {
        for (closed = 0; closed < 2; closed++) {
            void *sink = NULL, *path = path_new(&sink);
            figure(sink, 5.0f, 11.0f, FILLED);
            mark(sink, marks[i][0]);
            line_to(sink, 12.0f, 4.0f);
            mark(sink, marks[i][1]);
            line_to(sink, 12.0f, 4.0f);
            mark(sink, marks[i][2]);
            line_to(sink, 18.0f, 12.0f);
            finish(sink, closed);
            path_close(sink);
            drawn("still", path, 4.0f);
            release(path);
        }
    }
}

void entry(void) {
    static const float lengths[2] = {1.5f, 1.0f};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    shape_start("d2dmark");
    styles[0] = NULL;
    styles[1] = style_from(1, 3, 2, 1, 10.0f, 0, 0.0f, NULL, 0);
    styles[2] = style_from(1, 3, 2, 0, 10.0f, 5, 0.0f, lengths, 2);
    styles[3] = style_from(2, 1, 3, 3, 2.0f, 5, 1.7f, lengths, 2);
    splits();
    bends();
    nested();
    stills();
    release(styles[1]);
    release(styles[2]);
    release(styles[3]);
    shape_end("d2dmark");
    ExitProcess(42);
}
