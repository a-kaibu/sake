/*
 * ID2D1Geometry::FillContainsPoint。辺の近くの点、許容値、行列、塗り方、開いた図と塗らない図の答え。
 */
#include "d2dtarget.h"

static const DWORD offsets_x[15] = {0x41100000u, 0x411B3333u, 0x411BD70Au, 0x411C28F6u, 0x411E6666u, 0x411FD70Au, 0x411FFBE7u, 0x41200000u, 0x41200419u, 0x412028F6u, 0x4121999Au, 0x4123D70Au, 0x412428F6u, 0x4124CCCDu, 0x41300000u};
static const DWORD tolerances[5] = {0x3E800000u, 0x3A83126Fu, 0x00000000u, 0x3F800000u, 0x40800000u};
static const DWORD rect_one[4] = {0x40000000u, 0x40000000u, 0x41200000u, 0x41000000u};
static const DWORD ellipse_one[4] = {0x40A00000u, 0x40A00000u, 0x40A00000u, 0x40400000u};
static const DWORD grow[6] = {0x40800000u, 0x00000000u, 0x00000000u, 0x40800000u, 0x00000000u, 0x00000000u};
static const DWORD turned[6] = {0x3F5DB3D7u, 0x3F000000u, 0xBF000000u, 0x3F5DB3D7u, 0x00000000u, 0x00000000u};
static const DWORD triangle[6] = {0x40000000u, 0x40000000u, 0x41600000u, 0x40000000u, 0x40000000u, 0x41600000u};
static const DWORD square_one[4] = {0x00000000u, 0x00000000u, 0x41200000u, 0x41200000u};
static const DWORD square_two[4] = {0x40800000u, 0x40800000u, 0x41600000u, 0x41600000u};
static const DWORD probes[32] = {0x3F800000u, 0x3F800000u, 0x40400000u, 0x40400000u, 0x40A00000u, 0x40A00000u, 0x40E00000u, 0x40E00000u, 0x41400000u, 0x41400000u, 0x41000000u, 0x40200000u, 0x40000000u, 0x40000000u, 0x41200000u, 0x41200000u, 0x40800000u, 0x40800000u, 0x00000000u, 0x00000000u, 0x41500000u, 0x40A00000u, 0x40A00000u, 0x41500000u, 0x41000000u, 0x41000000u, 0x40FCCCCDu, 0x41033333u, 0x41033333u, 0x41033333u, 0x4101999Au, 0x4101999Au};
static const DWORD diagonal[16] = {0x41000000u, 0x41000000u, 0x40FCCCCDu, 0x40FCCCCDu, 0x410028F6u, 0x410028F6u, 0x4101999Au, 0x4101999Au, 0x41026666u, 0x41026666u, 0x41033333u, 0x41033333u, 0x4104CCCDu, 0x4104CCCDu, 0x41080000u, 0x41080000u};
static const DWORD corners[18] = {0x41200000u, 0x41000000u, 0x4121999Au, 0x4101999Au, 0x41226666u, 0x41026666u, 0x41233333u, 0x41033333u, 0x4124CCCDu, 0x4104CCCDu, 0x41233333u, 0x41000000u, 0x41200000u, 0x41033333u, 0x3FECCCCDu, 0x3FECCCCDu, 0x3FE66666u, 0x3FE66666u};
static const DWORD arc_points[24] = {0x4121999Au, 0x40A00000u, 0x4123D70Au, 0x40A00000u, 0x412428F6u, 0x40A00000u, 0x4124CCCDu, 0x40A00000u, 0x411E6666u, 0x40A00000u, 0x40A00000u, 0x41033333u, 0x40A00000u, 0x4104CCCDu, 0x410A6666u, 0x40E66666u, 0x410C0000u, 0x40E8A3D7u, 0x41066666u, 0x40E00000u, 0x410E6666u, 0x40ECCCCDu, 0x41180000u, 0x40FCCCCDu};
static const DWORD round_points[28] = {0x3F800000u, 0x3F800000u, 0x40400000u, 0x40400000u, 0x40A00000u, 0x40A00000u, 0x40E00000u, 0x40E00000u, 0x41400000u, 0x41400000u, 0x00000000u, 0x00000000u, 0x41500000u, 0x40A00000u, 0x40A00000u, 0x41500000u, 0x40A00000u, 0x41100000u, 0x41300000u, 0x40A00000u, 0x41180000u, 0x40A00000u, 0x40A00000u, 0x40F00000u, 0x4129999Au, 0x40A00000u, 0x41000000u, 0x40333333u};

/* 点の並びの答えを、点ごとに一文字で書く。1 は中、0 は外、E は失敗。 */
static void asked(const char *name, void *shape, const DWORD *points, DWORD count, const DWORD *matrix, DWORD tolerance) {
    DWORD i, inside, hr;
    put(name);
    put(" ");
    put_hex(tolerance);
    put(" ");
    for (i = 0; i < count; i++) {
        inside = 7u;
        hr = SLOT(CALL5, shape, GEOMETRY_FILL_CONTAINS_POINT)(shape, points[2 * i], points[2 * i + 1], (DWORD)matrix, tolerance, (DWORD)&inside);
        put(hr != 0 ? "E" : inside == 1 ? "1" : inside == 0 ? "0" : "?");
    }
    put("\r\n");
}

static void edge(const char *name, void *shape) {
    DWORD points[2 * 15], i, t;
    for (i = 0; i < 15; i++) {
        points[2 * i] = offsets_x[i];
        points[2 * i + 1] = 0x40A00000u;
    }
    for (t = 0; t < 5; t++) {
        asked(name, shape, points, 15, NULL, tolerances[t]);
    }
}

static void *shape_of(DWORD slot, const DWORD *place) {
    void *made = NULL;
    SLOT(CALL2, factory, slot)(factory, (DWORD)place, (DWORD)&made);
    return made;
}

static void *path_of(DWORD mode, DWORD begin, DWORD end, const DWORD *points, DWORD count, const DWORD *second) {
    void *path = NULL, *sink = NULL;
    const DWORD *figure = points;
    DWORD i;
    SLOT(CALL1, factory, FACTORY_CREATE_PATH_GEOMETRY)(factory, (DWORD)&path);
    SLOT(CALL1, path, PATH_OPEN)(path, (DWORD)&sink);
    SLOT(CALL1, sink, SINK_SET_FILL_MODE)(sink, mode);
    while (figure) {
        SLOT(CALL3, sink, SINK_BEGIN_FIGURE)(sink, figure[0], figure[1], begin);
        for (i = 1; i < count; i++) {
            SLOT(CALL2, sink, SINK_ADD_LINE)(sink, figure[2 * i], figure[2 * i + 1]);
        }
        SLOT(CALL1, sink, SINK_END_FIGURE)(sink, end);
        figure = figure == points ? second : NULL;
    }
    SLOT(CALL0, sink, SINK_CLOSE)(sink);
    SLOT(CALL0, sink, D3D9_RELEASE)(sink);
    return path;
}

static void squares(DWORD *into, const DWORD *rect) {
    into[0] = rect[0];
    into[1] = rect[1];
    into[2] = rect[2];
    into[3] = rect[1];
    into[4] = rect[2];
    into[5] = rect[3];
    into[6] = rect[0];
    into[7] = rect[3];
}

void entry(void) {
    DWORD first[8], second[8], mode;
    void *rect, *ellipse, *shape, *members[2];
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d2dcontains: start\r\n");
    line("factory", D2D1CreateFactory(0, d2d_faces[1].iid, NULL, &factory));
    rect = shape_of(FACTORY_CREATE_RECTANGLE_GEOMETRY, rect_one);
    ellipse = shape_of(FACTORY_CREATE_ELLIPSE_GEOMETRY, ellipse_one);
    edge("rect", rect);
    asked("rect.corners", rect, corners, 9, NULL, tolerances[0]);
    asked("rect.corners", rect, corners, 9, NULL, tolerances[1]);
    asked("rect.grown", rect, probes, 16, grow, tolerances[0]);
    asked("rect.turned", rect, probes, 16, turned, tolerances[0]);
    asked("ellipse", ellipse, round_points, 14, NULL, tolerances[0]);
    asked("ellipse.near", ellipse, arc_points, 12, NULL, tolerances[1]);
    shape = path_of(0, 0, 1, triangle, 3, NULL);
    asked("triangle", shape, probes, 16, NULL, tolerances[0]);
    asked("triangle.diagonal", shape, diagonal, 8, NULL, tolerances[0]);
    asked("triangle.diagonal", shape, diagonal, 8, NULL, tolerances[1]);
    SLOT(CALL0, shape, GEOMETRY_RELEASE)(shape);
    shape = path_of(0, 0, 0, triangle, 3, NULL);
    asked("triangle.open", shape, probes, 16, NULL, tolerances[0]);
    SLOT(CALL0, shape, GEOMETRY_RELEASE)(shape);
    shape = path_of(0, 1, 1, triangle, 3, NULL);
    asked("triangle.hollow", shape, probes, 16, NULL, tolerances[0]);
    SLOT(CALL0, shape, GEOMETRY_RELEASE)(shape);
    squares(first, square_one);
    squares(second, square_two);
    for (mode = 0; mode < 2; mode++) {
        shape = path_of(mode, 0, 1, first, 4, second);
        asked("squares", shape, probes, 16, NULL, tolerances[0]);
        SLOT(CALL0, shape, GEOMETRY_RELEASE)(shape);
    }
    members[0] = rect;
    members[1] = ellipse;
    for (mode = 0; mode < 2; mode++) {
        shape = NULL;
        SLOT(CALL4, factory, FACTORY_CREATE_GEOMETRY_GROUP)(factory, mode, (DWORD)members, 2, (DWORD)&shape);
        asked("group", shape, probes, 16, NULL, tolerances[0]);
        SLOT(CALL0, shape, GEOMETRY_RELEASE)(shape);
    }
    shape = NULL;
    SLOT(CALL3, factory, FACTORY_CREATE_TRANSFORMED_GEOMETRY)(factory, (DWORD)rect, (DWORD)grow, (DWORD)&shape);
    asked("transformed", shape, probes, 16, NULL, tolerances[0]);
    SLOT(CALL0, shape, GEOMETRY_RELEASE)(shape);
    shape = NULL;
    SLOT(CALL1, factory, FACTORY_CREATE_PATH_GEOMETRY)(factory, (DWORD)&shape);
    asked("unopened", shape, probes, 4, NULL, tolerances[0]);
    SLOT(CALL0, shape, GEOMETRY_RELEASE)(shape);
    SLOT(CALL0, ellipse, GEOMETRY_RELEASE)(ellipse);
    SLOT(CALL0, rect, GEOMETRY_RELEASE)(rect);
    target_end("d2dcontains");
    ExitProcess(42);
}
