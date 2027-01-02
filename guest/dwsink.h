/* IDWriteFontFace::GetGlyphRunOutline の受け手 (ID2D1SimplifiedGeometrySink) が受けた呼び出しを書くゲストの共通の部品。 */
#ifndef SAKE_GUEST_DWSINK_H
#define SAKE_GUEST_DWSINK_H

#include "dwfonts.h"

typedef struct {
    DWORD x;
    DWORD y;
} Point;
static DWORD calls;
/*
 * 真の間は、輪郭を頼んだ後の最後のエラーが 0 か据えた値のままなら `?` と書く。どちらになるかは、書体の貯えの係 (FontCache) がその字の
 * データを持つかで変わる (docs/measured/dwrite.md)。
 */
static BOOL outline_error_varies;
static inline void add_outline_error(void) {
    DWORD error = GetLastError();
    if (outline_error_varies && (error == 0 || error == MARK)) {
        add(" error=?");
    } else {
        add_field(" error=", error);
    }
}

static void add_points(const Point *points, DWORD count) {
    DWORD i;
    for (i = 0; i < count; i++) {
        add(" ");
        add_hex(points[i].x, 8);
        add(",");
        add_hex(points[i].y, 8);
        if (at > sizeof row - 64) {
            flush();
        }
    }
}
static HRESULT WINAPI sink_query(void *self, const GUID *iid, void **got) {
    (void)self;
    add("  QueryInterface ");
    add_hex(iid->a, 8);
    flush();
    *got = NULL;
    return (HRESULT)0x80004002u;
}
static DWORD WINAPI sink_add_ref(void *self) {
    (void)self;
    add("  AddRef");
    flush();
    return 2;
}
static DWORD WINAPI sink_release(void *self) {
    (void)self;
    add("  Release");
    flush();
    return 1;
}
static void WINAPI sink_fill(void *self, DWORD mode) {
    (void)self;
    calls++;
    add_field("  SetFillMode ", mode);
    add_outline_error();
    flush();
}
static void WINAPI sink_flags(void *self, DWORD flags) {
    (void)self;
    calls++;
    add_field("  SetSegmentFlags ", flags);
    flush();
}
static void WINAPI sink_begin(void *self, DWORD x, DWORD y, DWORD begin) {
    Point point;
    (void)self;
    calls++;
    point.x = x;
    point.y = y;
    add_field("  BeginFigure ", begin);
    add_points(&point, 1);
    flush();
}
static void WINAPI sink_lines(void *self, const Point *points, DWORD count) {
    (void)self;
    calls++;
    add_field("  AddLines ", count);
    add_points(points, count);
    flush();
}
static void WINAPI sink_beziers(void *self, const Point *points, DWORD count) {
    (void)self;
    calls++;
    add_field("  AddBeziers ", count);
    add_points(points, 3 * count);
    flush();
}
static void WINAPI sink_end(void *self, DWORD end) {
    (void)self;
    calls++;
    add_field("  EndFigure ", end);
    flush();
}
static HRESULT WINAPI sink_close(void *self) {
    (void)self;
    calls++;
    add("  Close");
    flush();
    return 0;
}
static const void *const METHODS[] = {(const void *)sink_query, (const void *)sink_add_ref, (const void *)sink_release, (const void *)sink_fill, (const void *)sink_flags, (const void *)sink_begin, (const void *)sink_lines, (const void *)sink_beziers, (const void *)sink_end, (const void *)sink_close};
static const void *const *sink = METHODS;

/* 何も書かない受け手。 */
static void WINAPI quiet_one(void *self, DWORD value) {
    (void)self;
    (void)value;
}
static void WINAPI quiet_begin(void *self, Point start, DWORD begin) {
    (void)self;
    (void)start;
    (void)begin;
}
static void WINAPI quiet_points(void *self, const Point *points, DWORD count) {
    (void)self;
    (void)points;
    (void)count;
}
static const void *const QUIET_METHODS[] = {NULL, NULL, NULL, (const void *)quiet_one, (const void *)quiet_one, (const void *)quiet_begin, (const void *)quiet_points, (const void *)quiet_points, (const void *)quiet_one, NULL};
static const void *const *quiet = QUIET_METHODS;


#endif
