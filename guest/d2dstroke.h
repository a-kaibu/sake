/* Direct2D の線を引くゲストの共通の部分。 */
#ifndef SAKE_GUEST_D2DSTROKE_H
#define SAKE_GUEST_D2DSTROKE_H

#include "d2dshape.h"

static inline void frame(const float *place, void *brush, float width, void *style) {
    SLOT(CALL4, target, TARGET_DRAW_RECTANGLE)(target, (DWORD)place, (DWORD)brush, bits(width), (DWORD)style);
}

static inline void ring(const float *place, void *brush, float width, void *style) {
    SLOT(CALL4, target, TARGET_DRAW_ELLIPSE)(target, (DWORD)place, (DWORD)brush, bits(width), (DWORD)style);
}

static inline void trace(void *shape, void *brush, float width, void *style) {
    SLOT(CALL4, target, TARGET_DRAW_GEOMETRY)(target, (DWORD)shape, (DWORD)brush, bits(width), (DWORD)style);
}

/* 端 (始め・終わり・点線)、角、尖りの限り、点線の種類とずれ。 */
static inline void *style_from(DWORD start_cap, DWORD end_cap, DWORD dash_cap, DWORD join, float limit, DWORD dash, float offset, const float *dashes, DWORD count) {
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

static inline void matrix_set(const float *matrix) {
    SLOT(CALL1, target, TARGET_SET_TRANSFORM)(target, (DWORD)matrix);
}

#endif
