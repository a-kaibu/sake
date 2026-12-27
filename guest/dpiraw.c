/*
 * DPI の意識の文脈の関数に、疑似ハンドルでない値を渡した時の答えと、SetThreadDpiAwarenessContext がそれを受けるかを書く。
 */
#include "out.h"
#include "user.h"
#include "dpiimports.h"
#include "dpiprobe.h"

static const DWORD VALUES[] = {
    0x10u,       0x11u,       0x12u,       0x13u,       0x20u,       0x22u,       0x32u,       0x6010u,
    0x6011u,     0x6012u,     0x6022u,     0x9011u,     0x7811u,     0xC011u,     0x6110u,     0x6000u,
    0x40006010u, 0x40006011u, 0x40000012u, 0x40000022u, 0x80006010u, 0x80006011u, 0x80000012u, 0x80000022u,
    0xC0006010u, 0x20006010u, 0x00016010u, 0x1234u,     0x12345678u, 0x80000000u, 0xfffffffau, 0x00006910u,
};

void entry(void) {
    unsigned i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dpiraw: start\r\n");
    for (i = 0; i < sizeof(VALUES) / sizeof(VALUES[0]); i++) {
        DWORD v = VALUES[i];
        put("raw ");
        put_hex(v);
        put("\r\n");
        describe("", (HANDLE)v);
        SetLastError(MARK);
        answer(" equal.self", (DWORD)AreDpiAwarenessContextsEqual((HANDLE)v, (HANDLE)v));
        answer(" equal.unaware", (DWORD)AreDpiAwarenessContextsEqual((HANDLE)v, (HANDLE)-1));
        answer(" equal.system", (DWORD)AreDpiAwarenessContextsEqual((HANDLE)v, (HANDLE)-2));
        answer(" equal.v1", (DWORD)AreDpiAwarenessContextsEqual((HANDLE)v, (HANDLE)-3));
        answer(" equal.v2", (DWORD)AreDpiAwarenessContextsEqual((HANDLE)v, (HANDLE)-4));
        set_thread(v);
    }
    ExitProcess(42);
}
