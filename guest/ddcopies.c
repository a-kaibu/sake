/*
 * DuplicateSurface の作る面と、元の面の画素を分け合うこと。
 *
 * Windows では、写しか元の面を Lock した後の描画と、写しを使った後の解放がプロセスを終わらせることがある (アクセス違反)。
 * どの場合も、終わらない使い方だけを書く。
 */
#include "ddpix.h"

static const struct form RGB32 = IS_RGB32;
static DWORD fx[25];

/* 場所 `caps` の面と写しを作り、`what` の使い方をして、元の面の画素を書く。面は解放しない。 */
static void copied(DWORD caps, DWORD what) {
    void *source = made(&RGB32, caps, 8, 8);
    void *copy = NULL;
    HANDLE dc = NULL;
    DWORD i;
    store(open_pixels(source), 4, 0x11223344u);
    close_pixels(source);
    word("caps", caps);
    word("what", what);
    word("hr", (DWORD)((CALL3)SLOT(dd[0], 7))(dd[0], source, &copy));
    clear(0x7c);
    word("desc", (DWORD)((CALL2)SLOT(copy, 22))(copy, desc));
    word("flags", desc[1]);
    word("caps", desc[26]);
    word("pitch", desc[4]);
    for (i = 0; i < 25; i++) {
        fx[i] = 0;
    }
    fx[0] = 100;
    fx[20] = 0x55667788u;
    if (what == 1) {
        word("fill", (DWORD)((BLT)SLOT(copy, 5))(copy, NULL, NULL, NULL, 0x400, fx));
    } else if (what == 2) {
        word("from", (DWORD)((BLT)SLOT(source, 5))(source, NULL, copy, NULL, 0, NULL));
    } else if (what == 3) {
        word("dc", (DWORD)((CALL2)SLOT(copy, 17))(copy, &dc));
        word("release", (DWORD)((CALL2)SLOT(copy, 26))(copy, dc));
    }
    word("lock", (DWORD)try_open(source));
    word("pixel", load((BYTE *)got[9], 4));
    word("unlock", close_pixels(source));
    put("\r\n");
}

void entry(void) {
    DWORD what;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("ddcopies: start\r\n");
    open_all(EX);
    for (what = 0; what < 4; what++) {
        copied(PLAIN | SYSTEM, what);
        copied(PLAIN | VIDEO, what);
    }
    put("ddcopies: exit\r\n");
    ExitProcess(42);
}
