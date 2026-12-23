/*
 * Direct3D 8 のマウスの印を据え損ねるシナリオ (d3d8)。絵が無い・指す所が絵の外・大きさか形式の合わない SetCursorProperties の答えと、
 * その後の ShowCursor が前の印を見せるかを書く。
 */
#include "d3d8cursor.h"

/* 失敗した SetCursorProperties の後に、前の印が残るか。 */
static void failures(void) {
    static const DWORD sizes[][2] = {{32, 32}, {24, 32}, {32, 24}, {1, 1}, {2, 64}, {128, 128}, {256, 256}, {512, 512}, {1024, 32}};
    static const DWORD spots[][2] = {{32, 0}, {0, 32}, {31, 31}, {0xFFFFFFFFu, 0}, {0, 0xFFFFFFFFu}};
    static const DWORD formats[] = {21, 22, 25, 26, 23, 20};
    void *good = image(32, 32, 0xFF400000u);
    DWORD i;
    /* 装置の生成や前の窓が残した印に依存せず、失敗の直前の印を決める。 */
    SetCursor(first);
    line("fail.null", call3(DEVICE8_SET_CURSOR_PROPERTIES, 0, 0, 0));
    now("fail.null.none", call1(DEVICE8_SHOW_CURSOR, 1));
    line("fail.good", call3(DEVICE8_SET_CURSOR_PROPERTIES, 0, 0, (DWORD)good));
    now("fail.good", call1(DEVICE8_SHOW_CURSOR, 1));
    line("fail.null", call3(DEVICE8_SET_CURSOR_PROPERTIES, 0, 0, 0));
    now("fail.null", call1(DEVICE8_SHOW_CURSOR, 1));
    SetCursor(first);
    for (i = 0; i < COUNT(spots); i++) {
        d3d_words("spot.good", call3(DEVICE8_SET_CURSOR_PROPERTIES, 0, 0, (DWORD)good), &i, 1);
        line("spot", call3(DEVICE8_SET_CURSOR_PROPERTIES, spots[i][0], spots[i][1], (DWORD)good));
        now("spot.show", call1(DEVICE8_SHOW_CURSOR, 1));
        now("spot.show.again", call1(DEVICE8_SHOW_CURSOR, 1));
        SetCursor(first);
    }
    for (i = 0; i < COUNT(sizes); i++) {
        void *made = image(sizes[i][0], sizes[i][1], 0xFF400000u);
        d3d_words("size.good", call3(DEVICE8_SET_CURSOR_PROPERTIES, 0, 0, (DWORD)good), sizes[i], 2);
        line("size", call3(DEVICE8_SET_CURSOR_PROPERTIES, 0, 0, (DWORD)made));
        now("size.show", call1(DEVICE8_SHOW_CURSOR, 1));
        now("size.show.again", call1(DEVICE8_SHOW_CURSOR, 1));
        SetCursor(first);
        d3d_release("size.release", made);
    }
    for (i = 0; i < COUNT(formats); i++) {
        void *made = NULL;
        DWORD hr = SLOT(CALL4, dev, DEVICE8_CREATE_IMAGE_SURFACE)(dev, 32, 32, formats[i], (DWORD)&made);
        d3d_words("form", hr, &formats[i], 1);
        if (made == NULL) {
            continue;
        }
        call3(DEVICE8_SET_CURSOR_PROPERTIES, 0, 0, (DWORD)good);
        line("form.set", call3(DEVICE8_SET_CURSOR_PROPERTIES, 0, 0, (DWORD)made));
        now("form.show", call1(DEVICE8_SHOW_CURSOR, 1));
        now("form.show.again", call1(DEVICE8_SHOW_CURSOR, 1));
        SetCursor(first);
        d3d_release("form.release", made);
    }
    d3d_release("fail.release", good);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    open_window("d3d8curfail");
    failures();
    put("d3d8curfail: end\r\n");
    ExitProcess(42);
}
