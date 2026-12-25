#include "out.h"

/* FORMAT_MESSAGE_IGNORE_INSERTS の無い FormatMessageA・W の、差し込みの無い文への答え。 */

typedef unsigned short WCHAR;

IMPORT DWORD WINAPI FormatMessageA(DWORD flags, const void *source, DWORD id, DWORD language, void *buffer, DWORD size, void *arguments);
IMPORT DWORD WINAPI FormatMessageW(DWORD flags, const void *source, DWORD id, DWORD language, void *buffer, DWORD size, void *arguments);
IMPORT HANDLE WINAPI LocalFree(HANDLE block);

typedef DWORD(WINAPI *FORMAT)(DWORD, const void *, DWORD, DWORD, void *, DWORD, void *);

static unsigned char ignored[1024], inserted[1024], *made;

static void both(const char *name, FORMAT format, DWORD width, DWORD id, DWORD language) {
    DWORD plain, got, error, same = 1, i;
    for (i = 0; i < 1024; i++) {
        ignored[i] = 0xCC;
        inserted[i] = 0xCC;
    }
    plain = format(0x1200u | width, NULL, id, language, ignored, 500, NULL);
    SetLastError(1234u);
    got = format(0x1000u | width, NULL, id, language, inserted, 500, NULL);
    error = GetLastError();
    for (i = 0; i < 1024; i++) {
        same &= ignored[i] == inserted[i];
    }
    put(name);
    put(" id=");
    put_hex(id);
    put(" any=");
    put_hex(got != 0);
    put(" length=");
    put_hex(got == plain);
    put(" same=");
    put_hex(same);
    put(" error=");
    put_hex(error);
    made = NULL;
    SetLastError(1234u);
    got = format(0x1100u | width, NULL, id, language, &made, 1024, NULL);
    error = GetLastError();
    same = made != NULL;
    for (i = 0; made != NULL && i < plain; i++) {
        same &= ignored[i] == made[i];
    }
    put(" made=");
    put_hex(got == plain);
    put(" same=");
    put_hex(same);
    put(" error=");
    put_hex(error);
    put(" free=");
    put_hex((DWORD)LocalFree(made));
    put("\r\n");
}

static void small(const char *name, FORMAT format, DWORD size) {
    DWORD got, last = 0, i;
    for (i = 0; i < 1024; i++) {
        inserted[i] = 0xCC;
    }
    SetLastError(1234u);
    got = format(0x1000u, NULL, 5, 0x409, inserted, size, NULL);
    for (i = 0; i < 1024; i++) {
        if (inserted[i] != 0xCC) {
            last = i + 1;
        }
    }
    put(name);
    put(" size=");
    put_hex(size);
    put(" got=");
    put_hex(got);
    put(" error=");
    put_hex(GetLastError());
    put(" last=");
    put_hex(last);
    put("\r\n");
}

void entry(void) {
    static const DWORD ids[] = {0, 2, 3, 4, 5, 6, 8, 32, 80, 87, 112, 122, 126, 127, 183, 998, 1400, 0xFFFF};
    static const DWORD sizes[] = {0, 1, 10, 19, 20, 100};
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("fmtnoins: start\r\n");
    for (i = 0; i < sizeof ids / sizeof ids[0]; i++) {
        both("w", FormatMessageW, 0, ids[i], 0);
        both("a", FormatMessageA, 0, ids[i], 0);
        both("w.neutral", FormatMessageW, 0, ids[i], 0x400);
        both("w.english", FormatMessageW, 0, ids[i], 0x409);
        both("w.line", FormatMessageW, 0xFF, ids[i], 0);
        both("a.line", FormatMessageA, 0xFF, ids[i], 0);
    }
    for (i = 0; i < sizeof sizes / sizeof sizes[0]; i++) {
        small("w.small", FormatMessageW, sizes[i]);
        small("a.small", FormatMessageA, sizes[i]);
    }
    put("fmtnoins: end\r\n");
    ExitProcess(42);
}
