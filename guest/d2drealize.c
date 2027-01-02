/*
 * 図形の下ごしらえ (ID2D1GeometryRealization)。作れる引数、参照、描いた画素と、同じ図形を塗る・なぞるときとの違い。
 */
#include "d2ddevice.h"

#define WIDE 16u
#define HIGH 12u

#define CONTEXT1_CREATE_FILLED 92
#define CONTEXT1_CREATE_STROKED 93
#define CONTEXT1_DRAW_REALIZATION 94

static const DWORD iid_resource[4] = {0x2CD90691u, 0x11DC12E2u, 0x1100ED9Fu, 0xF955A043u};
static const DWORD iid_realization[4] = {0xA16907D7u, 0x4801BC02u, 0xF78CE899u, 0x74F785F4u};
static const DWORD iid_unknown_here[4] = {0, 0, 0x000000C0u, 0x46000000u};

static void *context, *texture, *screen, *brush;

/* 描いた面の画素を読む。 */
static void read_back(DWORD *pixels) {
    void *read = texture_new(WIDE, HIGH, BGRA, 3, 0, 0x20000);
    DWORD mapped[3], x, y;
    SLOT(CALL2, immediate, D3D_COPY_RESOURCE)(immediate, (DWORD)read, (DWORD)texture);
    SLOT(CALL5, immediate, D3D_MAP)(immediate, (DWORD)read, 0, 1, 0, (DWORD)mapped);
    for (y = 0; y < HIGH; y++) {
        const DWORD *row = (const DWORD *)(mapped[0] + y * mapped[1]);
        for (x = 0; x < WIDE; x++) {
            pixels[y * WIDE + x] = row[x];
        }
    }
    SLOT(CALL2, immediate, D3D_UNMAP)(immediate, (DWORD)read, 0);
    SLOT(CALL0, read, D3D9_RELEASE)(read);
}

static void start(const DWORD *transform, DWORD antialias) {
    static const DWORD back[4] = {ZERO, ZERO, ZERO, ONE};
    static const DWORD identity[6] = {ONE, 0, 0, ONE, 0, 0};
    begin(context);
    SLOT(CALL1, context, TARGET_SET_TRANSFORM)(context, (DWORD)(transform ? transform : identity));
    SLOT(CALL1, context, TARGET_SET_ANTIALIAS_MODE)(context, antialias);
    SLOT(CALL1, context, TARGET_CLEAR)(context, (DWORD)back);
}

/* 下ごしらえの描いた画素を書く。同じ図形を直接描いた画素 `direct` と違う数も書く。 */
static void compared(const char *name, void *realization, const DWORD *direct, const DWORD *transform, DWORD antialias) {
    DWORD got[WIDE * HIGH], i, y, differ = 0;
    const DWORD *above = NULL;
    start(transform, antialias);
    SLOT(CALL2, context, CONTEXT1_DRAW_REALIZATION)(context, (DWORD)realization, (DWORD)brush);
    line(name, end(context));
    read_back(got);
    for (i = 0; i < WIDE * HIGH; i++) {
        differ += got[i] != direct[i];
    }
    line("  differ", differ);
    for (y = 0; y < HIGH; y++) {
        const DWORD *row = got + y * WIDE;
        DWORD x, same = above != NULL;
        for (x = 0; same && x < WIDE; x++) {
            same = row[x] == above[x];
        }
        if (same) {
            put(" =\r\n");
        } else {
            words("", row, WIDE);
        }
        above = row;
    }
}

static void *made_filled(const char *name, void *shape, DWORD tolerance) {
    void *made = UNTOUCHED;
    DWORD hr = SLOT(CALL3, context, CONTEXT1_CREATE_FILLED)(context, (DWORD)shape, tolerance, (DWORD)&made);
    made_line(name, hr, &made);
    return hr == 0 ? made : NULL;
}

static void *made_stroked(const char *name, void *shape, DWORD tolerance, DWORD width, void *style) {
    void *made = UNTOUCHED;
    DWORD hr = SLOT(CALL5, context, CONTEXT1_CREATE_STROKED)(context, (DWORD)shape, tolerance, width, (DWORD)style, (DWORD)&made);
    made_line(name, hr, &made);
    return hr == 0 ? made : NULL;
}

static void dropped(const char *name, void *made) {
    if (made) {
        release_line(name, made);
    }
}

/* 塗る下ごしらえを、FillGeometry と並べる。 */
static void filled(const char *name, void *shape, const DWORD *transform, DWORD antialias, DWORD tolerance) {
    DWORD direct[WIDE * HIGH];
    void *realization;
    start(transform, antialias);
    SLOT(CALL3, context, TARGET_FILL_GEOMETRY)(context, (DWORD)shape, (DWORD)brush, 0);
    line("direct", end(context));
    read_back(direct);
    realization = made_filled("filled", shape, tolerance);
    if (realization) {
        compared(name, realization, direct, transform, antialias);
        dropped("filled.release", realization);
    }
}

/* なぞる下ごしらえを、DrawGeometry と並べる。 */
static void stroked(const char *name, void *shape, DWORD width, void *style, const DWORD *transform, DWORD antialias) {
    DWORD direct[WIDE * HIGH];
    void *realization;
    start(transform, antialias);
    SLOT(CALL4, context, TARGET_DRAW_GEOMETRY)(context, (DWORD)shape, (DWORD)brush, width, (DWORD)style);
    line("direct", end(context));
    read_back(direct);
    realization = made_stroked("stroked", shape, 0x3E800000u, width, style);
    if (realization) {
        compared(name, realization, direct, transform, antialias);
        dropped("stroked.release", realization);
    }
}

static void *shape_of(DWORD slot, const DWORD *place) {
    void *made = NULL;
    SLOT(CALL2, factory, slot)(factory, (DWORD)place, (DWORD)&made);
    return made;
}

/* 三次の曲線と線でできた閉じた図。 */
static void *curved(void) {
    static const DWORD curve[6] = {0x40C00000u, 0xBF800000u, 0x41400000u, 0x40000000u, 0x41500000u, 0x41100000u};
    void *path = NULL, *sink = NULL;
    SLOT(CALL1, factory, FACTORY_CREATE_PATH_GEOMETRY)(factory, (DWORD)&path);
    SLOT(CALL1, path, PATH_OPEN)(path, (DWORD)&sink);
    SLOT(CALL3, sink, SINK_BEGIN_FIGURE)(sink, 0x40000000u, 0x40400000u, 0);
    SLOT(CALL1, sink, SINK_ADD_BEZIER)(sink, (DWORD)curve);
    SLOT(CALL2, sink, SINK_ADD_LINE)(sink, 0x40400000u, 0x41200000u);
    SLOT(CALL1, sink, SINK_END_FIGURE)(sink, 1);
    SLOT(CALL0, sink, SINK_CLOSE)(sink);
    SLOT(CALL0, sink, D3D9_RELEASE)(sink);
    return path;
}

/* 作れる引数と、下ごしらえの参照とインターフェイス。 */
static void values(void *shape) {
    static const DWORD tolerances[6] = {0, 0xBF800000u, 0x7FC00000u, 0x7F800000u, 0x3A83126Fu, 0x42C80000u};
    static const DWORD widths[5] = {0, 0xBF800000u, 0x7FC00000u, 0x7F800000u, 0x42C80000u};
    DWORD i;
    void *made, *got = NULL, *owner = NULL;
    line("shape.refs", references(shape));
    line("factory.refs", references(factory));
    line("context.refs", references(context));
    made = made_filled("values", shape, 0x3E800000u);
    if (made) {
        line("  refs", references(made));
        line("  shape refs", references(shape));
        line("  factory refs", references(factory));
        line("  context refs", references(context));
        face("  face", made, "unknown", iid_unknown_here);
        face("  face", made, "resource", iid_resource);
        face("  face", made, "realization", iid_realization);
        face("  face", made, "context1", device_faces[2].iid);
        SLOT(CALL1, made, D3D9_QUERY_INTERFACE + 3)(made, (DWORD)&owner);
        line("  owner is factory", (DWORD)(owner == factory));
        if (owner) {
            SLOT(CALL0, owner, D3D9_RELEASE)(owner);
        }
        dropped("values.release", made);
    }
    for (i = 0; i < 6; i++) {
        put_hex(tolerances[i]);
        dropped("  release", made_filled(" tolerance", shape, tolerances[i]));
        put_hex(tolerances[i]);
        dropped("  release", made_stroked(" stroked.tolerance", shape, tolerances[i], ONE, NULL));
    }
    for (i = 0; i < 5; i++) {
        put_hex(widths[i]);
        dropped("  release", made_stroked(" width", shape, 0x3E800000u, widths[i], NULL));
    }
    (void)got;
}

static void pictures(void) {
    static const DWORD whole[4] = {0x40000000u, 0x40000000u, 0x41400000u, 0x41000000u};
    static const DWORD half[4] = {0x40200000u, 0x40200000u, 0x41480000u, 0x41080000u};
    static const DWORD oval[4] = {0x41000000u, 0x40C00000u, 0x40C00000u, 0x40900000u};
    static const DWORD small[4] = {0x40000000u, 0x40000000u, 0x3FC00000u, 0x3FC00000u};
    static const DWORD grown[6] = {0x40800000u, 0, 0, 0x40800000u, 0, 0xC0000000u};
    static const DWORD moved[6] = {ONE, 0, 0, ONE, 0x3F000000u, 0x3E800000u};
    static const DWORD turned[6] = {0x3F5DB3D7u, 0x3F000000u, 0xBF000000u, 0x3F5DB3D7u, 0x40800000u, 0xC0000000u};
    void *square = shape_of(FACTORY_CREATE_RECTANGLE_GEOMETRY, whole);
    void *offset = shape_of(FACTORY_CREATE_RECTANGLE_GEOMETRY, half);
    void *ellipse = shape_of(FACTORY_CREATE_ELLIPSE_GEOMETRY, oval);
    void *dot = shape_of(FACTORY_CREATE_ELLIPSE_GEOMETRY, small);
    void *path = curved();
    values(square);
    filled("rect", square, NULL, 0, 0x3E800000u);
    filled("rect.half", offset, NULL, 0, 0x3E800000u);
    filled("rect.half.aliased", offset, NULL, 1, 0x3E800000u);
    filled("ellipse", ellipse, NULL, 0, 0x3E800000u);
    filled("ellipse.aliased", ellipse, NULL, 1, 0x3E800000u);
    filled("ellipse.moved.aliased", ellipse, moved, 1, 0x3E800000u);
    filled("ellipse.turned.aliased", ellipse, turned, 1, 0x3E800000u);
    filled("ellipse.coarse.aliased", ellipse, NULL, 1, 0x40800000u);
    filled("dot.grown.aliased", dot, grown, 1, 0x3E800000u);
    filled("dot.grown.fine.aliased", dot, grown, 1, 0x3C23D70Au);
    filled("path.aliased", path, NULL, 1, 0x3E800000u);
    filled("path.turned.aliased", path, turned, 1, 0x3E800000u);
    stroked("rect.stroke", square, 0x40000000u, NULL, NULL, 0);
    stroked("rect.stroke.aliased", offset, ONE, NULL, NULL, 1);
    stroked("ellipse.stroke.aliased", ellipse, 0x40000000u, NULL, NULL, 1);
    stroked("path.stroke.aliased", path, ONE, NULL, NULL, 1);
    stroked("dot.stroke.grown.aliased", dot, ONE, NULL, grown, 1);
    dropped("path.release", path);
    dropped("dot.release", dot);
    dropped("ellipse.release", ellipse);
    dropped("offset.release", offset);
    dropped("square.release", square);
}

void entry(void) {
    static const DWORD properties[6] = {BGRA, PREMULTIPLIED, 0, 0, 3, 0};
    static const DWORD white[4] = {ONE, ONE, ONE, ONE};
    void *device, *surface;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    measure_start("d2drealize");
    device = device_new();
    context = context_new(device, 0);
    texture = texture_new(WIDE, HIGH, BGRA, 0, 0x28, 0);
    surface = surface_of(texture);
    screen = shared("screen", context, surface, properties);
    SLOT(CALL1, context, CONTEXT_SET_TARGET)(context, (DWORD)screen);
    SLOT(CALL3, context, TARGET_CREATE_SOLID_COLOR_BRUSH)(context, (DWORD)white, 0, (DWORD)&brush);
    pictures();
    SLOT(CALL1, context, CONTEXT_SET_TARGET)(context, 0);
    dropped("brush.release", brush);
    dropped("screen.release", screen);
    dropped("context.release", context);
    dropped("device.release", device);
    SLOT(CALL0, surface, D3D9_RELEASE)(surface);
    SLOT(CALL0, texture, D3D9_RELEASE)(texture);
    measure_end("d2drealize");
    ExitProcess(42);
}
