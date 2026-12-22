/* Direct2D の図形を作って描くゲストの共通の部分。 */
#ifndef SAKE_GUEST_D2DSHAPE_H
#define SAKE_GUEST_D2DSHAPE_H

#include "d2dpaint.h"

#define ALTERNATE 0u
#define WINDING 1u
#define FILLED 0u
#define HOLLOW 1u
#define OPEN 0u
#define CLOSED 1u

static void *opaque;
static void *half;

static inline void identity(void) {
    transform(target, 1.0f, 0.0f, 0.0f, 1.0f, 0.0f, 0.0f);
}

static inline void ellipse(void *to, float x, float y, float across, float down, void *brush) {
    float place[4];
    place[0] = x;
    place[1] = y;
    place[2] = across;
    place[3] = down;
    SLOT(CALL2, to, TARGET_FILL_ELLIPSE)(to, (DWORD)place, (DWORD)brush);
}

static inline void geometry(void *shape, void *brush) {
    SLOT(CALL3, target, TARGET_FILL_GEOMETRY)(target, (DWORD)shape, (DWORD)brush, 0);
}

static inline void *path_new(void **sink) {
    void *made = NULL;
    SLOT(CALL1, factory, FACTORY_CREATE_PATH_GEOMETRY)(factory, (DWORD)&made);
    SLOT(CALL1, made, PATH_OPEN)(made, (DWORD)sink);
    return made;
}

static inline void path_close(void *sink) {
    DWORD hr = SLOT(CALL0, sink, SINK_CLOSE)(sink);
    if (hr != 0) {
        line("path.close", hr);
    }
    release(sink);
}

static inline void figure(void *sink, float x, float y, DWORD begin_mode) {
    SLOT(CALL3, sink, SINK_BEGIN_FIGURE)(sink, bits(x), bits(y), begin_mode);
}

static inline void line_to(void *sink, float x, float y) {
    SLOT(CALL2, sink, SINK_ADD_LINE)(sink, bits(x), bits(y));
}

static inline void finish(void *sink, DWORD end_mode) {
    SLOT(CALL1, sink, SINK_END_FIGURE)(sink, end_mode);
}

/* 点の並びの一つの図形。初めの点から線でつなぐ。 */
static inline void polygon(void *sink, const float *points, DWORD count, DWORD begin_mode, DWORD end_mode) {
    figure(sink, points[0], points[1], begin_mode);
    SLOT(CALL2, sink, SINK_ADD_LINES)(sink, (DWORD)(points + 2), count - 1);
    finish(sink, end_mode);
}

static inline void bezier(void *sink, const float *points) {
    SLOT(CALL1, sink, SINK_ADD_BEZIER)(sink, (DWORD)points);
}

static inline void arc(void *sink, float x, float y, float across, float down, float angle, DWORD sweep, DWORD size) {
    DWORD value[7];
    value[0] = bits(x);
    value[1] = bits(y);
    value[2] = bits(across);
    value[3] = bits(down);
    value[4] = bits(angle);
    value[5] = sweep;
    value[6] = size;
    SLOT(CALL1, sink, SINK_ADD_ARC)(sink, (DWORD)value);
}

static inline void *shape_from(DWORD slot, const float *values) {
    void *made = NULL;
    SLOT(CALL2, factory, slot)(factory, (DWORD)values, (DWORD)&made);
    return made;
}

static inline void *transformed_from(void *source, const float *matrix) {
    void *made = NULL;
    SLOT(CALL3, factory, FACTORY_CREATE_TRANSFORMED_GEOMETRY)(factory, (DWORD)source, (DWORD)matrix, (DWORD)&made);
    return made;
}

static inline void shape_start(const char *name) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    paint_start(name);
    opaque = solid(target, 1.0f, 0.25f, 0.0f, 1.0f);
    half = solid(target, 0.9f, 0.3f, 0.1f, 0.4f);
}

static inline void shape_end(const char *name) {
    release(opaque);
    release(half);
    release(target);
    target_end(name);
}

#endif
