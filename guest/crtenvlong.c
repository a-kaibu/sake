/*
 * msvcrt.dll の _putenv・_wputenv・_putenv_s の長さの上限。値の後ろを伸ばして、答えと errno と最後のエラーと、後で getenv に
 * 見えるかを書く。大きい値は命令の数が多いので、crtenv.c と分ける。
 */
#include "row.h"
#include "crt.h"
#include "crtcase.h"

#define UNIT char
#define ROOM 8
#include "safecall.h"

typedef unsigned short WCHAR;
IMPORT int _putenv(const char *text);
IMPORT int _putenv_s(const char *name, const char *value);
IMPORT int _wputenv(const WCHAR *text);

#define LONGEST 40000
static char big[LONGEST];
static WCHAR big_wide[LONGEST];

/* 長さの上限。「SAKEL=」の後ろを伸ばす。 */
static void longs(void) {
    /* 値の長さが 32766 (入る) と 32767 (入らない)。 */
    static const DWORD LENGTHS[] = {32772, 32773};
    DWORD at, i;
    for (at = 0; at < sizeof LENGTHS / sizeof LENGTHS[0]; at++) {
        DWORD length = LENGTHS[at];
        for (i = 0; i < length; i++) {
            big[i] = i < 6 ? "SAKEL="[i] : 'a';
            big_wide[i] = (WCHAR)big[i];
        }
        big[length] = 0;
        big_wide[length] = 0;
        begin();
        add_text("long.");
        add_number(length);
        add('=');
        add_number((DWORD)_putenv(big));
        add_marks();
        add(' ');
        add_number(getenv("SAKEL") == NULL ? 0 : 1);
        _putenv("SAKEL=");
        begin();
        add(' ');
        add_number((DWORD)_wputenv(big_wide));
        add_marks();
        _putenv("SAKEL=");
        begin();
        add(' ');
        add_number((DWORD)_putenv_s("SAKEL", big + 6));
        add_marks();
        _putenv("SAKEL=");
        finish();
    }
}

void entry(void) {
    void *watch;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("crtenvlong: start\r\n");
    watch = AddVectoredExceptionHandler(1, noticed);
    longs();
    RemoveVectoredExceptionHandler(watch);
    put("crtenvlong: end\r\n");
    ExitProcess(42);
}
