/*
 * Direct2D の描く先の無い文脈 (ID2D1DeviceContext) の縦断シナリオ。作るときの値の答え、照会、参照の数、初めの状態、描いたときの答えを書く。
 */
#include "d2ddevice.h"

/* 描く先の無い文脈の状態と、描いたときの答え。 */
static void contexts(void *device) {
    static const DWORD black[4] = {ZERO, ZERO, ZERO, ONE};
    DWORD i, words_out[6];
    void *context, *brush = UNTOUCHED;
    for (i = 0; i < 4; i++) {
        context = context_new(device, i);
        if (context != NULL) {
            release_line("context.release", context);
        }
    }
    context = context_new(device, 0);
    line("context.refs", references(context));
    line("context.device.refs", references(device));
    line("context.factory.refs", references(factory));
    all_faces("context", context);
    part("context.factory", context, TARGET_GET_FACTORY, factory);
    part("context.device", context, CONTEXT_GET_DEVICE, device);
    context_state("context.state", context);
    made_line("brush", SLOT(CALL3, context, TARGET_CREATE_SOLID_COLOR_BRUSH)(context, (DWORD)black, 0, (DWORD)&brush), &brush);
    line("brushed.context.refs", references(context));
    line("brushed.device.refs", references(device));
    begin(context);
    line("empty", end(context));
    begin(context);
    SLOT(CALL1, context, TARGET_CLEAR)(context, (DWORD)black);
    line("clear", end(context));
    begin(context);
    SLOT(CALL1, context, TARGET_CLEAR)(context, (DWORD)black);
    fill(words_out, 6);
    line("clear.flush", SLOT(CALL2, context, TARGET_FLUSH)(context, (DWORD)&words_out[0], (DWORD)&words_out[2]));
    words("clear.flush.tags", words_out, 5);
    line("clear.end", end(context));
    line("unbegun", end(context));
    for (i = 0; i < 6; i++) {
        SLOT(CALL1, context, CONTEXT_SET_PRIMITIVE_BLEND)(context, i);
        line("blend", SLOT(CALL0, context, CONTEXT_GET_PRIMITIVE_BLEND)(context));
        begin(context);
        line("blend.end", end(context));
    }
    SLOT(CALL1, context, CONTEXT_SET_PRIMITIVE_BLEND)(context, 0);
    for (i = 0; i < 3; i++) {
        SLOT(CALL1, context, CONTEXT_SET_UNIT_MODE)(context, i);
        line("unit", SLOT(CALL0, context, CONTEXT_GET_UNIT_MODE)(context));
        begin(context);
        line("unit.end", end(context));
    }
    SLOT(CALL1, context, CONTEXT_SET_UNIT_MODE)(context, 0);
    SLOT(CALL2, context, TARGET_SET_DPI)(context, DOTS144, DOTS120);
    context_state("context.dots", context);
    release_line("brush.release", brush);
    release_line("context.release", context);
}

void entry(void) {
    void *device;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    measure_start("d2dcontext");
    device = device_new();
    contexts(device);
    release_line("device.release", device);
    measure_end("d2dcontext");
    ExitProcess(42);
}
