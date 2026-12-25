/* ゲストの作った源の上の大きさの変換の測定の共通の手順。wicguestscale.c と wicguestscalemodes.c が使う。 */
#pragma once
#include "wicsource.h"

static inline void title(DWORD format, DWORD mode, UINT w, UINT h) {
    put(formats[format].name);
    put(" mode");
    number(mode);
    put(" ");
    number(w);
    put("x");
    number(h);
}

static inline void *made_of(DWORD format, DWORD mode, UINT w, UINT h) {
    void *made = NULL;
    HRESULT hr;
    refs = 1;
    format_at = format;
    title(format, mode, w, h);
    CALL1(wic, NEW_SCALER, &made);
    SetLastError(MARK);
    hr = CALL4(made, INITIALIZE, &source, w, h, mode);
    told("made", hr);
    if (GetLastError() != MARK) {
        put(" error=");
        put_hex(GetLastError());
    }
    SetLastError(MARK);
    put(" refs=");
    number(refs);
    ended();
    return made;
}

static inline void gone(void *made) {
    RELEASE(made);
    put("  freed refs=");
    number(refs);
    ended();
}

static inline void part(void *made, int x, int y, int w, int h, UINT stride) {
    WICRECT rect = {x, y, w, h};
    put("  rect ");
    number((DWORD)x);
    put(",");
    number((DWORD)y);
    put(",");
    number((DWORD)w);
    put(",");
    number((DWORD)h);
    copied(made, &rect, stride, sizeof pixels);
}

static inline void facts(void *made) {
    UINT w = 0, h = 0;
    GUID format;
    DWORD x[2] = {0, 0}, y[2] = {0, 0};
    void *palette = NULL;
    put("  size:");
    told("size", CALL2(made, GET_SIZE, &w, &h));
    put(" ");
    number(w);
    put("x");
    number(h);
    ended();
    fill(&format, 0, sizeof format);
    put("  format:");
    told("format", CALL1(made, GET_FORMAT, &format));
    put(" ");
    put_hex(format.data1);
    put(":");
    number(format.data4[7]);
    ended();
    put("  resolution:");
    told("resolution", CALL2(made, GET_RESOLUTION, x, y));
    put(" ");
    put_hex(x[1]);
    put(" ");
    put_hex(y[1]);
    ended();
    CALL1(wic, NEW_PALETTE, &palette);
    put("  palette:");
    told("palette", CALL1(made, COPY_PALETTE, palette));
    ended();
    RELEASE(palette);
}

static inline void nulls(void *made) {
    UINT w;
    DWORD x[2];
    WICRECT rect = {0, 0, 2, 2}, outside = {6, 0, 2, 2}, negative = {-1, 0, 2, 2}, empty = {0, 0, 0, 0};
    put("  null size:");
    told("size", CALL2(made, GET_SIZE, &w, NULL));
    ended();
    put("  null format:");
    told("format", CALL1(made, GET_FORMAT, NULL));
    ended();
    put("  null resolution:");
    told("resolution", CALL2(made, GET_RESOLUTION, x, NULL));
    ended();
    put("  null palette:");
    told("palette", CALL1(made, COPY_PALETTE, NULL));
    ended();
    put("  null out:");
    told("copy", CALL4(made, COPY_PIXELS, &rect, 100, 1024, NULL));
    ended();
    put("  outside:");
    copied(made, &outside, 100, 1024);
    put("  negative:");
    copied(made, &negative, 100, 1024);
    put("  empty:");
    copied(made, &empty, 100, 1024);
    put("  narrow:");
    copied(made, &rect, 1, 1024);
    put("  short:");
    copied(made, &rect, 100, 101);
    put("  whole:");
    copied(made, NULL, 100, 4096);
}
