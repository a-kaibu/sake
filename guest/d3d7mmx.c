/*
 * MMX Emulation の装置の、能力 (GetCaps)・レンダーステートの既定・混ぜた図形の画素。図形は d3d7slope.c と同じ。
 */
#include "d3d7mix.h"

int _fltused = 0;

typedef HRESULT(WINAPI *READ)(void *self, DWORD state, DWORD *value);

static void about(void) {
    DWORD caps[59];
    DWORD value;
    DWORD i;
    HRESULT hr;
    for (i = 0; i < 59; i++) {
        caps[i] = 0xcdcdcdcdu;
    }
    word("caps", (DWORD)((CALL2)SLOT(soft_device, 3))(soft_device, caps));
    put("\r\n");
    for (i = 0; i < 59; i++) {
        digits(i);
        word("", caps[i]);
        put("\r\n");
    }
    for (i = 0; i < 256; i++) {
        value = 0xcdcdcdcdu;
        hr = ((READ)SLOT(soft_device, 21))(soft_device, i, &value);
        if (hr == 0) {
            put("state ");
            digits(i);
            word("", value);
            put("\r\n");
        }
    }
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d7mmx: start\r\n");
    soft_kind = &SOFT_MMX;
    soft_begin();
    soft_open(SIDE, 0);
    about();
    soft_close();
    mixes();
    soft_end();
    put("d3d7mmx: exit\r\n");
    ExitProcess(42);
}
