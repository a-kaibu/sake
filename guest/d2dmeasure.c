/*
 * ID2D1Geometry::ComputeArea と ComputeLength。図形と行列ごとの値。
 */
#include "d2dtarget.h"

static const DWORD moved[6] = {0x3F800000u, 0x00000000u, 0x00000000u, 0x3F800000u, 0x41280000u, 0xC0500000u};
static const DWORD scaled[6] = {0x40200000u, 0x00000000u, 0x00000000u, 0xBFC00000u, 0x3F800000u, 0x40000000u};
static const DWORD turned[6] = {0x3F5DB3D7u, 0x3F000000u, 0xBF000000u, 0x3F5DB3D7u, 0x40800000u, 0x40A00000u};
static const DWORD skewed[6] = {0x3F800000u, 0x3E800000u, 0x3F400000u, 0x3F800000u, 0x00000000u, 0x00000000u};
static const DWORD wide[6] = {0x447A1333u, 0x00000000u, 0x00000000u, 0x3BE56042u, 0x4640E666u, 0xC0F66666u};
static const DWORD flat[6] = {0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x40E00000u, 0x41000000u};
static const DWORD rect_plain[4] = {0x3F800000u, 0x40000000u, 0x41300000u, 0x40E00000u};
static const DWORD rect_fraction[4] = {0x3DCCCCCDu, 0x3E4CCCCDu, 0x4124CCCDu, 0x40F66666u};
static const DWORD rect_reversed[4] = {0x41300000u, 0x40E00000u, 0x3F800000u, 0x40000000u};
static const DWORD rect_far[4] = {0x461C4066u, 0x469C409Au, 0x461C6ACDu, 0x469C4FCDu};
static const DWORD triangle[6] = {0x3DCCCCCDu, 0x3E4CCCCDu, 0x4124CCCDu, 0x3F333333u, 0x40533333u, 0x40F66666u};
static const DWORD pentagon[10] = {0x3F8CCCCDu, 0x3E4CCCCDu, 0x411B3333u, 0x3FA66666u, 0x413E6666u, 0x410CCCCDu, 0x40B00000u, 0x4141999Au, 0x3E99999Au, 0x40D33333u};
static const DWORD concave[10] = {0x00000000u, 0x00000000u, 0x41280000u, 0x3F000000u, 0x41280000u, 0x41280000u, 0x40A66666u, 0x40533333u, 0x3F000000u, 0x41280000u};
static const DWORD bowtie[8] = {0x00000000u, 0x00000000u, 0x41200000u, 0x41200000u, 0x41200000u, 0x00000000u, 0x00000000u, 0x41200000u};
static const DWORD crowd[18] = {0x41F2F5C3u, 0x4131C28Fu, 0x41E03F7Du, 0x4179BE77u, 0x41B0DF3Bu, 0x41900625u, 0x4175F7CFu, 0x4189645Au, 0x412F999Au, 0x415820C5u, 0x412F8937u, 0x410B851Fu, 0x4175CED9u, 0x40A1A1CBu, 0x41B0C6A8u, 0x4086E148u, 0x41E03127u, 0x40D35C29u};
static const DWORD ellipse_one[4] = {0x41200000u, 0x41A00000u, 0x40E00000u, 0x40400000u};
static const DWORD rounded_one[6] = {0x3F800000u, 0x40000000u, 0x41A80000u, 0x41400000u, 0x40400000u, 0x40000000u};
static const DWORD tolerances[3] = {0x3E800000u, 0x3A83126Fu, 0x40800000u};

static const struct {
    const char *name;
    const DWORD *matrix;
} placements[] = {
    {"none", NULL},
    {"moved", moved},
    {"scaled", scaled},
    {"turned", turned},
    {"skewed", skewed},
    {"wide", wide},
    {"flat", flat},
};

#define EVERY (sizeof placements / sizeof placements[0])

static void measured(const char *name, void *shape) {
    DWORD i, area, length, area_hr, length_hr;
    put(name);
    put("\r\n");
    for (i = 0; i < EVERY; i++) {
        area = 0xCCCCCCCCu;
        length = 0xCCCCCCCCu;
        area_hr = SLOT(CALL3, shape, GEOMETRY_COMPUTE_AREA)(shape, (DWORD)placements[i].matrix, tolerances[0], (DWORD)&area);
        length_hr = SLOT(CALL3, shape, GEOMETRY_COMPUTE_LENGTH)(shape, (DWORD)placements[i].matrix, tolerances[0], (DWORD)&length);
        put(" ");
        put(placements[i].name);
        put(" ");
        put_hex(area_hr);
        put(" ");
        put_hex(area);
        put(" ");
        put_hex(length_hr);
        put(" ");
        put_hex(length);
        put("\r\n");
    }
    SLOT(CALL0, shape, GEOMETRY_RELEASE)(shape);
}

static void *shape_of(DWORD slot, const DWORD *place) {
    void *made = NULL;
    SLOT(CALL2, factory, slot)(factory, (DWORD)place, (DWORD)&made);
    return made;
}

/* 点の並びの図を `figures` 個持つ道。二つ目の図は (dx, dy) ずらさずに `second` の点。 */
static void *path_of(DWORD mode, DWORD begin, DWORD end, const DWORD *points, DWORD count, const DWORD *second, DWORD second_count) {
    void *path = NULL, *sink = NULL;
    const DWORD *figure = points;
    DWORD i, size = count;
    SLOT(CALL1, factory, FACTORY_CREATE_PATH_GEOMETRY)(factory, (DWORD)&path);
    SLOT(CALL1, path, PATH_OPEN)(path, (DWORD)&sink);
    SLOT(CALL1, sink, SINK_SET_FILL_MODE)(sink, mode);
    while (figure) {
        SLOT(CALL3, sink, SINK_BEGIN_FIGURE)(sink, figure[0], figure[1], begin);
        for (i = 1; i < size; i++) {
            SLOT(CALL2, sink, SINK_ADD_LINE)(sink, figure[2 * i], figure[2 * i + 1]);
        }
        SLOT(CALL1, sink, SINK_END_FIGURE)(sink, end);
        figure = figure == points ? second : NULL;
        size = second_count;
    }
    SLOT(CALL0, sink, SINK_CLOSE)(sink);
    SLOT(CALL0, sink, D3D9_RELEASE)(sink);
    return path;
}

void entry(void) {
    void *members[2], *shape;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d2dmeasure: start\r\n");
    line("factory", D2D1CreateFactory(0, d2d_faces[1].iid, NULL, &factory));
    measured("rect_plain", shape_of(FACTORY_CREATE_RECTANGLE_GEOMETRY, rect_plain));
    measured("rect_fraction", shape_of(FACTORY_CREATE_RECTANGLE_GEOMETRY, rect_fraction));
    measured("rect_reversed", shape_of(FACTORY_CREATE_RECTANGLE_GEOMETRY, rect_reversed));
    measured("rect_far", shape_of(FACTORY_CREATE_RECTANGLE_GEOMETRY, rect_far));
    measured("ellipse", shape_of(FACTORY_CREATE_ELLIPSE_GEOMETRY, ellipse_one));
    measured("rounded", shape_of(FACTORY_CREATE_ROUNDED_RECTANGLE_GEOMETRY, rounded_one));
    measured("triangle", path_of(0, 0, 1, triangle, 3, NULL, 0));
    measured("triangle.open", path_of(0, 0, 0, triangle, 3, NULL, 0));
    measured("triangle.hollow", path_of(0, 1, 1, triangle, 3, NULL, 0));
    measured("pentagon", path_of(0, 0, 1, pentagon, 5, NULL, 0));
    measured("concave", path_of(0, 0, 1, concave, 5, NULL, 0));
    measured("crowd", path_of(0, 0, 1, crowd, 9, NULL, 0));
    measured("bowtie", path_of(0, 0, 1, bowtie, 4, NULL, 0));
    measured("two.apart", path_of(0, 0, 1, triangle, 3, crowd, 9));
    measured("two.over", path_of(0, 0, 1, triangle, 3, pentagon, 5));
    measured("two.over.winding", path_of(1, 0, 1, triangle, 3, pentagon, 5));
    measured("nothing", path_of(0, 0, 1, triangle, 1, NULL, 0));
    members[0] = shape_of(FACTORY_CREATE_RECTANGLE_GEOMETRY, rect_plain);
    members[1] = shape_of(FACTORY_CREATE_RECTANGLE_GEOMETRY, rect_fraction);
    shape = NULL;
    SLOT(CALL4, factory, FACTORY_CREATE_GEOMETRY_GROUP)(factory, 0, (DWORD)members, 2, (DWORD)&shape);
    measured("group.over", shape);
    shape = NULL;
    SLOT(CALL3, factory, FACTORY_CREATE_TRANSFORMED_GEOMETRY)(factory, (DWORD)members[1], (DWORD)turned, (DWORD)&shape);
    measured("transformed", shape);
    shape = NULL;
    SLOT(CALL1, factory, FACTORY_CREATE_PATH_GEOMETRY)(factory, (DWORD)&shape);
    measured("unopened", shape);
    SLOT(CALL0, members[1], GEOMETRY_RELEASE)(members[1]);
    SLOT(CALL0, members[0], GEOMETRY_RELEASE)(members[0]);
    target_end("d2dmeasure");
    ExitProcess(42);
}
