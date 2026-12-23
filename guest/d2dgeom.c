/*
 * Direct2D の FillGeometry が塗った画素の縦断シナリオ。
 *
 * 線・曲線・弧の道、塗り方、塗らない図形、開いた図形、楕円・角の丸い長方形・変換した図形・図形の集まりを、滑らかさと変換ごとに描く。
 */
#include "d2dshape.h"

static const float triangle[] = {2.3f, 1.2f, 21.7f, 6.4f, 7.1f, 14.8f};
static const float star[] = {12.0f, 0.5f, 17.0f, 15.0f, 3.5f, 5.5f, 20.5f, 5.5f, 7.0f, 15.0f};
static const float outside[] = {2.0f, 2.0f, 22.0f, 2.0f, 22.0f, 14.0f, 2.0f, 14.0f};
static const float inside[] = {6.0f, 5.0f, 18.0f, 5.0f, 18.0f, 11.0f, 6.0f, 11.0f};
static const float reversed[] = {6.0f, 5.0f, 6.0f, 11.0f, 18.0f, 11.0f, 18.0f, 5.0f};
static const float slivers[] = {1.0f, 1.0f, 23.0f, 1.4f, 1.0f, 1.8f, 23.0f, 9.0f, 1.3f, 9.2f, 22.0f, 15.9f, 21.0f, 15.9f};
static const float loop[] = {30.0f, 18.0f, -12.0f, 20.0f, 20.0f, 1.0f};
static const float wave[] = {8.0f, -6.0f, 14.0f, 22.0f, 22.0f, 8.0f};
static const float back[] = {15.0f, 12.0f, 9.0f, 18.0f, 2.0f, 8.0f};
static const float tilt[6] = {0.8660254f, 0.5f, -0.5f, 0.8660254f, 6.0f, -3.0f};
static const float lean[6] = {1.0f, 0.0f, 0.6f, 1.1f, -3.7f, 0.3f};

static void both(const char *name, void *shape) {
    DWORD mode;
    for (mode = 0; mode < 2; mode++) {
        smoothing(mode);
        start();
        geometry(shape, opaque);
        show(name, end(target));
        start();
        SLOT(CALL1, target, TARGET_SET_TRANSFORM)(target, (DWORD)tilt);
        geometry(shape, half);
        identity();
        show(name, end(target));
    }
    smoothing(PER_PRIMITIVE);
}

/* 点の並びの二つまでの図形の道。 */
static void polygons(const char *name, const float *first, DWORD count, const float *second, DWORD others, DWORD fill_mode, DWORD begin_mode, DWORD end_mode) {
    void *sink = NULL;
    void *path = path_new(&sink);
    SLOT(CALL1, sink, SINK_SET_FILL_MODE)(sink, fill_mode);
    polygon(sink, first, count, begin_mode, end_mode);
    if (second != NULL) {
        polygon(sink, second, others, FILLED, end_mode);
    }
    path_close(sink);
    both(name, path);
    release(path);
}

static void straight(void) {
    polygons("line.triangle", triangle, 3, NULL, 0, ALTERNATE, FILLED, CLOSED);
    polygons("line.open", triangle, 3, NULL, 0, ALTERNATE, FILLED, OPEN);
    polygons("line.hollow", triangle, 3, inside, 4, ALTERNATE, HOLLOW, CLOSED);
    polygons("line.star.alternate", star, 5, NULL, 0, ALTERNATE, FILLED, CLOSED);
    polygons("line.star.winding", star, 5, NULL, 0, WINDING, FILLED, CLOSED);
    polygons("line.hole.alternate", outside, 4, inside, 4, ALTERNATE, FILLED, CLOSED);
    polygons("line.hole.winding", outside, 4, inside, 4, WINDING, FILLED, CLOSED);
    polygons("line.hole.reversed", outside, 4, reversed, 4, WINDING, FILLED, CLOSED);
    polygons("line.slivers", slivers, 7, NULL, 0, ALTERNATE, FILLED, CLOSED);
}

static void curved(void) {
    DWORD i;
    void *sink = NULL, *path = path_new(&sink);
    figure(sink, 20.0f, 1.0f, FILLED);
    bezier(sink, loop);
    finish(sink, CLOSED);
    path_close(sink);
    both("curve.loop", path);
    release(path);
    path = path_new(&sink);
    figure(sink, 2.0f, 8.0f, FILLED);
    bezier(sink, wave);
    line_to(sink, 20.0f, 13.0f);
    bezier(sink, back);
    finish(sink, CLOSED);
    path_close(sink);
    both("curve.wave", path);
    release(path);
    path = path_new(&sink);
    {
        static const float quadratic[] = {12.0f, -9.0f, 22.0f, 13.0f};
        static const float more[] = {16.0f, 10.0f, 12.0f, 14.0f, 6.0f, 18.0f, 3.0f, 12.0f};
        figure(sink, 2.0f, 12.0f, FILLED);
        SLOT(CALL1, sink, SINK_ADD_QUADRATIC_BEZIER)(sink, (DWORD)quadratic);
        SLOT(CALL2, sink, SINK_ADD_QUADRATIC_BEZIERS)(sink, (DWORD)more, 2);
        finish(sink, CLOSED);
    }
    path_close(sink);
    both("curve.quadratic", path);
    release(path);
    /* 向きと大きさの四通り、傾き、届かない半径、0 と負の半径の弧。 */
    for (i = 0; i < 10; i++) {
        static const float radii[][3] = {{8.0f, 5.0f, 0.0f}, {8.0f, 5.0f, 30.0f}, {2.0f, 1.0f, 0.0f}, {0.0f, 5.0f, 0.0f}, {-8.0f, 6.0f, -75.0f}, {9.0f, 9.0f, 400.0f}};
        const float *radius = radii[i < 4 ? 0 : i - 4];
        path = path_new(&sink);
        figure(sink, 6.0f, 6.0f, FILLED);
        arc(sink, 17.0f, 10.0f, radius[0], radius[1], radius[2], i & 1, (i >> 1) & 1);
        finish(sink, CLOSED);
        path_close(sink);
        both("curve.arc", path);
        release(path);
    }
}

static void shapes(void) {
    static const float rect[4] = {3.3f, 2.6f, 20.2f, 12.4f};
    static const float turned_over[4] = {20.2f, 12.4f, 3.3f, 2.6f};
    static const float round_corner[][6] = {{3.0f, 2.0f, 21.0f, 14.0f, 4.0f, 3.0f}, {3.4f, 2.2f, 20.3f, 13.1f, 40.0f, 2.5f}, {21.0f, 14.0f, 3.0f, 2.0f, -4.0f, 5.0f}, {3.0f, 2.0f, 21.0f, 14.0f, 0.0f, 3.0f}};
    static const float round_shape[4] = {12.0f, 8.0f, 8.5f, 5.25f};
    void *members[3], *made, *again;
    DWORD i;
    members[0] = shape_from(FACTORY_CREATE_RECTANGLE_GEOMETRY, rect);
    both("shape.rectangle", members[0]);
    members[1] = shape_from(FACTORY_CREATE_RECTANGLE_GEOMETRY, turned_over);
    both("shape.over", members[1]);
    release(members[1]);
    for (i = 0; i < 4; i++) {
        made = shape_from(FACTORY_CREATE_ROUNDED_RECTANGLE_GEOMETRY, round_corner[i]);
        both("shape.rounded", made);
        release(made);
    }
    members[1] = shape_from(FACTORY_CREATE_ELLIPSE_GEOMETRY, round_shape);
    both("shape.ellipse", members[1]);
    made = transformed_from(members[0], lean);
    both("shape.lean", made);
    again = transformed_from(made, tilt);
    both("shape.lean.twice", again);
    release(again);
    release(made);
    members[2] = transformed_from(members[1], tilt);
    both("shape.lean.ellipse", members[2]);
    for (i = 0; i < 2; i++) {
        made = NULL;
        SLOT(CALL4, factory, FACTORY_CREATE_GEOMETRY_GROUP)(factory, i, (DWORD)members, 3, (DWORD)&made);
        both("shape.group", made);
        again = transformed_from(made, lean);
        both("shape.group.lean", again);
        release(again);
        release(made);
    }
    for (i = 0; i < 3; i++) {
        release(members[i]);
    }
}

/* 線形グラデーションで塗る道と、誤りの引数、閉じていない道。 */
static void faults(void) {
    static const float stops[][5] = {{0.0f, 1.0f, 0.0f, 0.0f, 1.0f}, {1.0f, 0.0f, 0.0f, 1.0f, 0.5f}};
    static const float ends[4] = {3.0f, 2.0f, 20.0f, 10.0f};
    void *collection = NULL, *brush = NULL, *sink = NULL, *path, *other = NULL, *foreign = NULL;
    SLOT(CALL5, target, TARGET_CREATE_GRADIENT_STOP_COLLECTION)(target, (DWORD)stops, 2, 0, 0, (DWORD)&collection);
    SLOT(CALL4, target, TARGET_CREATE_LINEAR_GRADIENT_BRUSH)(target, (DWORD)ends, 0, (DWORD)collection, (DWORD)&brush);
    path = path_new(&sink);
    polygon(sink, star, 5, FILLED, CLOSED);
    path_close(sink);
    start();
    geometry(path, brush);
    show("fault.gradient", end(target));
    start();
    geometry(path, opaque);
    release(path);
    show("fault.released", end(target));
    /* 濃さのブラシは、ビットマップのブラシだけを受ける。 */
    path = shape_from(FACTORY_CREATE_ELLIPSE_GEOMETRY, ends);
    start();
    SLOT(CALL3, target, TARGET_FILL_GEOMETRY)(target, (DWORD)path, (DWORD)opaque, (DWORD)half);
    show("fault.opacity", end(target));
    release(path);
    path = path_new(&sink);
    start();
    geometry(path, opaque);
    show("fault.opened", end(target));
    polygon(sink, star, 5, FILLED, CLOSED);
    start();
    geometry(path, opaque);
    show("fault.unclosed", end(target));
    path_close(sink);
    start();
    geometry(path, opaque);
    show("fault.closed", end(target));
    release(path);
    path = NULL;
    SLOT(CALL1, factory, FACTORY_CREATE_PATH_GEOMETRY)(factory, (DWORD)&path);
    start();
    geometry(path, opaque);
    show("fault.new", end(target));
    release(path);
    path = path_new(&sink);
    path_close(sink);
    start();
    geometry(path, opaque);
    show("fault.empty", end(target));
    release(path);
    /* 誤りを覚えたまま閉じた道。 */
    path = path_new(&sink);
    polygon(sink, star, 5, FILLED, CLOSED);
    finish(sink, CLOSED);
    path_close(sink);
    start();
    geometry(path, opaque);
    show("fault.sink", end(target));
    release(path);
    /* 別の工場の図形。 */
    D2D1CreateFactory(0, d2d_faces[1].iid, NULL, &other);
    SLOT(CALL2, other, FACTORY_CREATE_ELLIPSE_GEOMETRY)(other, (DWORD)ends, (DWORD)&foreign);
    start();
    geometry(foreign, opaque);
    show("fault.foreign", end(target));
    release(foreign);
    release(other);
    release(brush);
    release(collection);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    shape_start("d2dgeom");
    straight();
    curved();
    shapes();
    faults();
    shape_end("d2dgeom");
    ExitProcess(42);
}
