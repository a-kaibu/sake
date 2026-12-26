#pragma once
/*
 * ゲームの作った流れ (IStream) の JPEG の絵を、大きさの変換と向きの変換の源にする測定: 流れへの呼び出しの順と大きさ、答え、
 * 流れの参照の数と位置、できた画素の和。読みの失敗と、割合を変えた写しも書く。
 */
#include "wicstjc.h"

static const struct { const char *name; DWORD w, h, mode; } scales[] = {
    {"half", 32, 320, 1}, {"odd", 20, 200, 1}, {"up", 96, 700, 1}, {"upn", 64, 700, 0}, {"mid", 40, 400, 1}, {"midn", 40, 400, 0}, {"wide", 96, 320, 1}, {"midc", 48, 480, 3}};

static inline void *scaled(DWORD n, void **decoder, void **frame) {
    void *made = NULL;
    HRESULT hr;
    head(files[0].name, scales[n].name, 0);
    reset(0);
    *frame = opened(decoder);
    CALL1(wic, NEW_SCALER, &made);
    put("  init:");
    hr = CALL4(made, INITIALIZE, *frame, scales[n].w, scales[n].h, scales[n].mode);
    done("init", hr);
    return made;
}

static inline void scale_case(DWORD n) {
    void *decoder = NULL, *frame = NULL, *made = scaled(n, &decoder, &frame);
    int w = (int)scales[n].w, h = (int)scales[n].h;
    rect(made, "r4", 0, 4, w, 3, 3);
    rect(made, "r7", 0, 7, w, 3, 3);
    rect(made, "low", 0, h / 2, w, 4, 3);
    rect(made, "r2", 0, 2, w, 2, 3);
    rect(made, "all", 0, 0, w, h, 3);
    rect(made, "tail", 1, h - 3, w - 2, 3, 3);
    closed(made, frame, decoder);
}

static inline void scale_fail(DWORD n, DWORD k) {
    void *decoder = NULL, *frame = NULL, *made = scaled(n, &decoder, &frame);
    int w = (int)scales[n].w, h = (int)scales[n].h;
    put("  fail="); num(k); put("\r\n");
    fail_read = k;
    rect(made, "all", 0, 0, w, h, 3);
    fail_read = 0;
    rect(made, "after", 0, 0, w, h, 3);
    closed(made, frame, decoder);
}

static inline void turn_case(DWORD options) {
    void *decoder = NULL, *frame, *made = NULL;
    DWORD w = 0, h = 0;
    HRESULT hr;
    head(files[0].name, "turn", options);
    reset(0);
    frame = opened(&decoder);
    CALL1(wic, NEW_FLIP, &made);
    put("  init:");
    hr = CALL2(made, INITIALIZE, frame, options);
    done("init", hr);
    CALL2(made, GET_SIZE, &w, &h);
    rect(made, "r4", 0, 4, (int)w, 3, 3);
    rect(made, "low", 0, (int)h / 2, (int)w, 4, 3);
    rect(made, "r2", 0, 2, (int)w, 2, 3);
    rect(made, "all", 0, 0, (int)w, (int)h, 3);
    closed(made, frame, decoder);
}


static inline void turn_fail(DWORD options, DWORD k) {
    void *decoder = NULL, *frame, *made = NULL;
    DWORD w = 0, h = 0;
    head(files[0].name, "turnfail", options);
    reset(0);
    frame = opened(&decoder);
    CALL1(wic, NEW_FLIP, &made);
    CALL2(made, INITIALIZE, frame, options);
    CALL2(made, GET_SIZE, &w, &h);
    put("  fail="); num(k); put("\r\n");
    fail_read = k;
    rect(made, "all", 0, 0, (int)w, (int)h, 3);
    fail_read = 0;
    rect(made, "after", 0, 0, (int)w, (int)h, 3);
    closed(made, frame, decoder);
}

static inline void mixed(void) {
    void *decoder = NULL, *frame, *made = NULL, *other = NULL;
    head(files[0].name, "mixed", 0);
    reset(0);
    frame = opened(&decoder);
    CALL1(wic, NEW_SCALER, &made);
    CALL4(made, INITIALIZE, frame, 32, 320, 1);
    CALL1(wic, NEW_SCALER, &other);
    CALL4(other, INITIALIZE, frame, 16, 160, 1);
    rect(made, "half", 0, 4, 32, 3, 3);
    rect(frame, "frame", 0, 100, 64, 3, 3);
    rect(made, "half2", 0, 60, 32, 3, 3);
    rect(other, "quarter", 0, 40, 16, 3, 3);
    rect(made, "half3", 0, 90, 32, 3, 3);
    put("  release ");
    CALL0(other, 2);
    closed(made, frame, decoder);
}
