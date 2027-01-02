/*
 * ID2D1Geometry::GetBounds。図形の種類と行列ごとの答え。
 */
#include "d2dtarget.h"

static const DWORD identity[6] = {0x3F800000u, 0x00000000u, 0x00000000u, 0x3F800000u, 0x00000000u, 0x00000000u};
static const DWORD moved[6] = {0x3F800000u, 0x00000000u, 0x00000000u, 0x3F800000u, 0x41280000u, 0xC0500000u};
static const DWORD scaled[6] = {0x40200000u, 0x00000000u, 0x00000000u, 0xBFC00000u, 0x3F800000u, 0x40000000u};
static const DWORD turned[6] = {0x3F5DB3D7u, 0x3F000000u, 0xBF000000u, 0x3F5DB3D7u, 0x40800000u, 0x40A00000u};
static const DWORD quarter[6] = {0x00000000u, 0x3F800000u, 0xBF800000u, 0x00000000u, 0x00000000u, 0x00000000u};
static const DWORD skewed[6] = {0x3F800000u, 0x3E800000u, 0x3F400000u, 0x3F800000u, 0x00000000u, 0x00000000u};
static const DWORD flat[6] = {0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x40E00000u, 0x41000000u};
static const DWORD broken[6] = {0x7FC00000u, 0x00000000u, 0x00000000u, 0x3F800000u, 0x00000000u, 0x00000000u};
static const DWORD huge[6] = {0x7149F2CAu, 0x00000000u, 0x00000000u, 0x7149F2CAu, 0x00000000u, 0x00000000u};
static const DWORD rect_plain[4] = {0x3F800000u, 0x40000000u, 0x41300000u, 0x40E00000u};
static const DWORD rect_reversed[4] = {0x41300000u, 0x40E00000u, 0x3F800000u, 0x40000000u};
static const DWORD rect_empty[4] = {0x40400000u, 0x40400000u, 0x40400000u, 0x40400000u};
static const DWORD rect_fraction[4] = {0x3DCCCCCDu, 0x3E4CCCCDu, 0x4124CCCDu, 0x40F66666u};
static const DWORD rounded_one[6] = {0x3F800000u, 0x40000000u, 0x41A80000u, 0x41400000u, 0x40400000u, 0x40000000u};
static const DWORD ellipse_one[4] = {0x41200000u, 0x41A00000u, 0x40E00000u, 0x40400000u};
static const DWORD ellipse_two[4] = {0x3F000000u, 0x3E800000u, 0x40533333u, 0x40533333u};
static const DWORD start[2] = {0x40000000u, 0x40400000u};
static const DWORD curve[6] = {0x40C00000u, 0xBF800000u, 0x41400000u, 0x40000000u, 0x41500000u, 0x41100000u};
static const DWORD wild[6] = {0x41F00000u, 0xC1200000u, 0xC1A00000u, 0x41C80000u, 0x40A00000u, 0x40C00000u};
static const DWORD bow[4] = {0x41000000u, 0x41400000u, 0x40000000u, 0x41600000u};
static const DWORD corner[2] = {0x41100000u, 0x3F800000u};
static const DWORD arc_one[5] = {0x41400000u, 0x41000000u, 0x40A00000u, 0x40400000u, 0x41F00000u};
static const DWORD far[2] = {0x42200000u, 0x3F800000u};

static const struct {
    const char *name;
    const DWORD *matrix;
} placements[] = {
    {"none", NULL},
    {"identity", identity},
    {"moved", moved},
    {"scaled", scaled},
    {"turned", turned},
    {"quarter", quarter},
    {"skewed", skewed},
    {"flat", flat},
    {"broken", broken},
    {"huge", huge},
};

static void bounds(const char *name, void *shape, DWORD count) {
    DWORD i, got[4];
    put(name);
    put("\r\n");
    for (i = 0; i < count; i++) {
        fill(got, 4);
        put(" ");
        put(placements[i].name);
        put(" ");
        put_hex(SLOT(CALL2, shape, GEOMETRY_GET_BOUNDS)(shape, (DWORD)placements[i].matrix, (DWORD)got));
        words("", got, 4);
    }
}

static void *shape_of(DWORD slot, const DWORD *place) {
    void *made = NULL;
    SLOT(CALL2, factory, slot)(factory, (DWORD)place, (DWORD)&made);
    return made;
}

static void shapes(const char *name, void *shape) {
    bounds(name, shape, sizeof placements / sizeof placements[0]);
    SLOT(CALL0, shape, GEOMETRY_RELEASE)(shape);
}

/* 手順の文字で図を描いた経路。b 塗る図を始める、h 塗らない図を始める、l 線、c 三次、w 曲がりの大きい三次、q 二次、a 弧、e 開いて終える、z 閉じて終える。 */
static void *path_of(const char *steps, DWORD *closed) {
    void *path = NULL, *sink = NULL;
    DWORD arc[7];
    SLOT(CALL1, factory, FACTORY_CREATE_PATH_GEOMETRY)(factory, (DWORD)&path);
    SLOT(CALL1, path, PATH_OPEN)(path, (DWORD)&sink);
    for (; *steps; steps++) {
        switch (*steps) {
        case 'b': SLOT(CALL3, sink, SINK_BEGIN_FIGURE)(sink, start[0], start[1], 0); break;
        case 'h': SLOT(CALL3, sink, SINK_BEGIN_FIGURE)(sink, far[0], far[1], 1); break;
        case 'l': SLOT(CALL2, sink, SINK_ADD_LINE)(sink, corner[0], corner[1]); break;
        case 'c': SLOT(CALL1, sink, SINK_ADD_BEZIER)(sink, (DWORD)curve); break;
        case 'w': SLOT(CALL1, sink, SINK_ADD_BEZIER)(sink, (DWORD)wild); break;
        case 'q': SLOT(CALL1, sink, SINK_ADD_QUADRATIC_BEZIER)(sink, (DWORD)bow); break;
        case 'a':
            arc[0] = arc_one[0];
            arc[1] = arc_one[1];
            arc[2] = arc_one[2];
            arc[3] = arc_one[3];
            arc[4] = arc_one[4];
            arc[5] = 1;
            arc[6] = 0;
            SLOT(CALL1, sink, SINK_ADD_ARC)(sink, (DWORD)arc);
            break;
        case 'e': SLOT(CALL1, sink, SINK_END_FIGURE)(sink, 0); break;
        case 'z': SLOT(CALL1, sink, SINK_END_FIGURE)(sink, 1); break;
        }
    }
    *closed = SLOT(CALL0, sink, SINK_CLOSE)(sink);
    SLOT(CALL0, sink, D3D9_RELEASE)(sink);
    return path;
}

static void paths(void) {
    static const char *const drawn[] = {"", "be", "blz", "ble", "bcz", "bwz", "bqz", "baz", "he", "hle", "blzhle", "bwehcz"};
    DWORD i, closed;
    for (i = 0; i < sizeof drawn / sizeof drawn[0]; i++) {
        void *path = path_of(drawn[i], &closed);
        put("path ");
        put(drawn[i]);
        line(" close", closed);
        shapes("path", path);
    }
    {
        void *unopened = NULL;
        SLOT(CALL1, factory, FACTORY_CREATE_PATH_GEOMETRY)(factory, (DWORD)&unopened);
        shapes("unopened", unopened);
    }
}

static void composed(void) {
    void *members[2], *made = NULL;
    members[0] = shape_of(FACTORY_CREATE_RECTANGLE_GEOMETRY, rect_plain);
    members[1] = shape_of(FACTORY_CREATE_ELLIPSE_GEOMETRY, ellipse_one);
    SLOT(CALL4, factory, FACTORY_CREATE_GEOMETRY_GROUP)(factory, 0, (DWORD)members, 2, (DWORD)&made);
    shapes("group", made);
    SLOT(CALL3, factory, FACTORY_CREATE_TRANSFORMED_GEOMETRY)(factory, (DWORD)members[1], (DWORD)turned, (DWORD)&made);
    shapes("transformed", made);
    SLOT(CALL0, members[1], GEOMETRY_RELEASE)(members[1]);
    SLOT(CALL0, members[0], GEOMETRY_RELEASE)(members[0]);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d2dgeombox: start\r\n");
    line("factory", D2D1CreateFactory(0, d2d_faces[1].iid, NULL, &factory));
    shapes("rect.plain", shape_of(FACTORY_CREATE_RECTANGLE_GEOMETRY, rect_plain));
    shapes("rect.reversed", shape_of(FACTORY_CREATE_RECTANGLE_GEOMETRY, rect_reversed));
    shapes("rect.empty", shape_of(FACTORY_CREATE_RECTANGLE_GEOMETRY, rect_empty));
    shapes("rect.fraction", shape_of(FACTORY_CREATE_RECTANGLE_GEOMETRY, rect_fraction));
    shapes("rounded", shape_of(FACTORY_CREATE_ROUNDED_RECTANGLE_GEOMETRY, rounded_one));
    shapes("ellipse.one", shape_of(FACTORY_CREATE_ELLIPSE_GEOMETRY, ellipse_one));
    shapes("ellipse.two", shape_of(FACTORY_CREATE_ELLIPSE_GEOMETRY, ellipse_two));
    paths();
    composed();
    target_end("d2dgeombox");
    ExitProcess(42);
}
