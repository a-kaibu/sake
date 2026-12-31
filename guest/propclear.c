#include "out.h"
#include "win.h"
/*
 * PropVariantClear の型ごとの後始末 (体験版 35b2 の FMOD は、消した PROPVARIANT をもう一度消す): 空・数・文字列・塊・NULL。
 * 番地の値は書かない。x64 (guest/x64propclear.c) は値の欄が 8 バイト二つで全体が 24 バイト。
 */

IMPORT DWORD WINAPI PropVariantClear(void *value);
IMPORT void *WINAPI CoTaskMemAlloc(DWORD bytes);

#ifdef _WIN64
#define WORDS 6
#define HIGH 4
#else
#define WORDS 4
#define HIGH 3
#endif

static DWORD block[8];

/* 型 type・予約の語・値の二語を置いて消し、後の全ての語を書く。 */
static void clear(const char *name, DWORD type, DWORD low, DWORD high) {
    DWORD answer, error, i;
    block[0] = type | 0xAAAA0000u;
    block[1] = 0xBBBBBBBBu;
    for (i = 2; i < 8; i++) {
        block[i] = 0xDDDDDDDDu;
    }
    for (i = 2; i < WORDS; i++) {
        block[i] = 0;
    }
    block[2] = low;
    block[HIGH] = high;
    SetLastError(1234u);
    answer = PropVariantClear(block);
    error = GetLastError();
    put(name);
    put(" answer=");
    put_hex(answer);
    put(" error=");
    put_hex(error);
    for (i = 0; i < WORDS + 1; i++) {
        put(i == 0 ? " words=" : ".");
        put_hex(block[i] == low && low > 0x10000u ? 0x11111111u : block[i]);
    }
    put("\r\n");
}

static DWORD text(DWORD bytes) {
    unsigned char *made = CoTaskMemAlloc(bytes);
    DWORD i;
    for (i = 0; i < bytes; i++) {
        made[i] = 0;
    }
    return (DWORD)(SIZE_T)made;
}

void entry(void) {
    DWORD answer;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("propclear: start\r\n");
    clear("empty", 0, 0, 0);
    clear("empty.garbage", 0, 5, 6);
    clear("null", 1, 5, 6);
    clear("i2", 2, 5, 6);
    clear("i4", 3, 5, 6);
    clear("r8", 5, 5, 6);
    clear("date", 7, 5, 6);
    clear("error", 10, 5, 6);
    clear("bool", 11, 5, 6);
    clear("ui4", 19, 5, 6);
    clear("i8", 20, 5, 6);
    clear("ui8", 21, 5, 6);
    clear("filetime", 64, 5, 6);
    clear("lpwstr", 31, text(8), 6);
    clear("lpwstr.null", 31, 0, 6);
    clear("lpstr", 30, text(8), 6);
    clear("lpstr.null", 30, 0, 6);
    clear("clsid", 72, text(16), 6);
    clear("clsid.null", 72, 0, 6);
    clear("blob", 65, 8, text(8));
    clear("blob.null", 65, 0, 0);
    SetLastError(1234u);
    answer = PropVariantClear(NULL);
    line("nowhere", answer);
    line("  error", GetLastError());
    put("propclear: end\r\n");
    ExitProcess(42);
}
