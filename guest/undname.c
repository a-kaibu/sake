/* imagehlp の UnDecorateSymbolName・W: 修飾名と旗の組、小さい入れ物、拒む引数。 実機の記録は guest/undname.golden。 */
#include "out.h"
#include "undnames.h"

IMPORT DWORD WINAPI UnDecorateSymbolName(const char *name, char *to, DWORD room, DWORD flags);
IMPORT DWORD WINAPI UnDecorateSymbolNameW(const unsigned short *name, unsigned short *to, DWORD room, DWORD flags);

#define ROOM 700

static char answer[ROOM];
static char text[ROOM * 6];
static DWORD used;

static void add(const char *more) {
    while (*more != 0) {
        text[used++] = *more++;
    }
}

static void number(DWORD value) {
    char digits[12];
    int at = 11;
    digits[at] = 0;
    do {
        digits[--at] = (char)('0' + value % 10);
        value /= 10;
    } while (value);
    add(digits + at);
}

static void flush(void) {
    add("\r\n");
    text[used] = 0;
    put(text);
    used = 0;
}

/* 1 回呼んで、答えの数、最後の誤り、書かれた字を書く。 */
static void narrow(const char *name, char *to, DWORD room, DWORD flags) {
    for (int i = 0; i < ROOM; i++) {
        answer[i] = 0;
    }
    SetLastError(0x5a5a5a5a);
    DWORD written = UnDecorateSymbolName(name, to, room, flags);
    DWORD error = GetLastError();
    number(written);
    add(" ");
    number(error);
    add(" [");
    add(answer);
    add("]");
}

static void wide(const char *name, DWORD room, DWORD flags) {
    static unsigned short from[ROOM], to[ROOM];
    DWORD count = 0;
    for (; name[count] != 0; count++) {
        from[count] = (unsigned char)name[count];
    }
    from[count] = 0;
    for (int i = 0; i < ROOM; i++) {
        to[i] = 0;
    }
    SetLastError(0x5a5a5a5a);
    DWORD written = UnDecorateSymbolNameW(from, to, room, flags);
    DWORD error = GetLastError();
    for (int i = 0; i < ROOM; i++) {
        answer[i] = (char)to[i];
    }
    add("W ");
    number(written);
    add(" ");
    number(error);
    add(" [");
    add(answer);
    add("]");
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    static const DWORD flags[] = {0x1u, 0x2u, 0x4u, 0x10u, 0x20u, 0x40u, 0x60u, 0x80u, 0x100u, 0x200u, 0x800u, 0x1000u, 0x2000u, 0x2800u};
    DWORD total = sizeof(names) / sizeof(names[0]);
    for (DWORD i = 0; i < total; i++) {
        number(i);
        add(" ");
        narrow(names[i], answer, ROOM, 0);
        flush();
        for (DWORD f = 0; f < 3; f++) {
            DWORD pick = flags[(i * 3 + f) % 14];
            number(pick);
            add(" ");
            narrow(names[i], answer, ROOM, pick);
            flush();
        }
    }
    static const DWORD rooms[] = {0, 1, 2, 3, 8, 18, 19, 20};
    for (DWORD r = 0; r < 8; r++) {
        number(rooms[r]);
        add(" ");
        narrow("?f@@YAXXZ", answer, rooms[r], 0);
        add(" ");
        wide("?f@@YAXXZ", rooms[r], 0);
        flush();
    }
    narrow(NULL, answer, ROOM, 0);
    flush();
    narrow("?f@@YAXXZ", NULL, ROOM, 0);
    flush();
    narrow("", answer, ROOM, 0);
    flush();
    for (DWORD i = 0; i < 20; i++) {
        wide(names[i], ROOM, 0);
        flush();
    }
    ExitProcess(0);
}
