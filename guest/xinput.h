/*
 * XInput のゲストが共に使う型と書き方 (guest/xinput.c・guest/xinputoff.c)。
 *
 * result は、返った値、最後のエラー、出力の入れ物のどこまで書いたかを書く。
 */
#include "out.h"

typedef unsigned char BYTE;
typedef DWORD(WINAPI *CALL1)(DWORD);
typedef DWORD(WINAPI *CALL2)(DWORD, void *);
typedef DWORD(WINAPI *CALL3)(DWORD, DWORD, void *);
typedef DWORD(WINAPI *CALL5)(DWORD, void *, void *, void *, void *);
typedef void(WINAPI *ENABLE)(BOOL);
typedef DWORD(WINAPI *CALL_SOUND)(DWORD, void *, void *);
IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);

#define MARK 1234u

static BYTE room[64];

static void fill(void) {
    int i;
    for (i = 0; i < (int)sizeof room; i++) {
        room[i] = 0xEE;
    }
    SetLastError(MARK);
}

static void result(const char *name, DWORD user, DWORD got) {
    DWORD error = GetLastError();
    int i;
    int written = 0;
    DWORD sum = 0;
    for (i = 0; i < (int)sizeof room; i++) {
        if (room[i] != 0xEE) {
            written = i + 1;
        }
        sum = sum * 31 + room[i];
    }
    put("  ");
    put(name);
    put(" user=");
    put_hex(user);
    put(" got=");
    put_hex(got);
    put(" error=");
    put_hex(error);
    put(" written=");
    put_hex((DWORD)written);
    if (written > 0 && written <= 8) {
        put(" bytes=");
        put_hex((DWORD)room[0] | (DWORD)room[1] << 8 | (DWORD)room[2] << 16 | (DWORD)room[3] << 24);
        put(" ");
        put_hex((DWORD)room[4] | (DWORD)room[5] << 8 | (DWORD)room[6] << 16 | (DWORD)room[7] << 24);
    }
    put(" sum=");
    put_hex(sum);
    put("\r\n");
}
