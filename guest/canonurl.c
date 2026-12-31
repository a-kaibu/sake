/* InternetCanonicalizeUrlA/W の書き換え、拒む引数、小さい入れ物。 実機の記録は guest/canonurl.golden。 */
#include "out.h"
#include "canonurls.h"

IMPORT BOOL WINAPI InternetCanonicalizeUrlA(const char *url, char *to, DWORD *length, DWORD flags);
IMPORT BOOL WINAPI InternetCanonicalizeUrlW(const unsigned short *url, unsigned short *to, DWORD *length, DWORD flags);

#define ROOM 600

static char answer[ROOM];
static char line_text[ROOM * 6];
static DWORD used;

static void add(const char *text) {
    while (*text != 0) {
        line_text[used++] = *text++;
    }
}

static void number(DWORD v) {
    char t[12];
    int n = 11;
    t[n] = 0;
    do {
        t[--n] = (char)('0' + v % 10);
        v /= 10;
    } while (v);
    add(t + n);
}

/* 表示できない字は <番号> にする。 */
static void shown(const char *text, DWORD count) {
    char one[2] = {0, 0};
    for (DWORD i = 0; i < count; i++) {
        unsigned char ch = (unsigned char)text[i];
        if (ch < 32 || ch > 126) {
            add("<");
            number(ch);
            add(">");
        } else {
            one[0] = (char)ch;
            add(one);
        }
    }
}

static void flush(void) {
    add("\r\n");
    line_text[used] = 0;
    put(line_text);
    used = 0;
}

/* 1 回呼んで、戻り値、最後の誤り、長さ、入れ物 (成功のときだけ中身) を書く。 */
static void narrow(const char *url, DWORD flags, DWORD room, char *to, int sized) {
    for (int i = 0; i < ROOM; i++) {
        answer[i] = 0;
    }
    DWORD count = room;
    SetLastError(0x5a5a5a5a);
    BOOL ok = InternetCanonicalizeUrlA(url, to, sized ? &count : NULL, flags);
    DWORD error = GetLastError();
    number((DWORD)ok);
    add(" ");
    number(error);
    add(" ");
    number(count);
    add(" [");
    shown(answer, length(answer));
    add("]");
}

static void wide(const char *url, DWORD flags, DWORD room) {
    static unsigned short from[ROOM], to[ROOM];
    DWORD n = 0;
    for (; url[n] != 0; n++) {
        from[n] = (unsigned char)url[n];
    }
    from[n] = 0;
    for (int i = 0; i < ROOM; i++) {
        to[i] = 0;
    }
    DWORD count = room;
    SetLastError(0x5a5a5a5a);
    BOOL ok = InternetCanonicalizeUrlW(from, to, &count, flags);
    DWORD error = GetLastError();
    for (int i = 0; i < ROOM; i++) {
        answer[i] = (char)to[i];
    }
    add("W ");
    number((DWORD)ok);
    add(" ");
    number(error);
    add(" ");
    number(count);
    add(" [");
    shown(answer, length(answer));
    add("]");
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    static const DWORD flags[] = {0x20000000u, 0x04000000u, 0x08000000u, 0x02000000u, 0x80000000u, 0x1000u};
    DWORD total = sizeof(urls) / sizeof(urls[0]);
    for (DWORD i = 0; i < total; i++) {
        number(i);
        add(" ");
        narrow(urls[i], 0, ROOM, answer, 1);
        add(" ");
        narrow(urls[i], flags[i % 6], ROOM, answer, 1);
        flush();
    }
    static const char *const short_urls[] = {"http://h/a b", "file:///C:/x", "a/../b", ""};
    static const DWORD rooms[] = {0, 1, 5, 12, 13, 14, 15};
    for (DWORD i = 0; i < 4; i++) {
        for (DWORD r = 0; r < 7; r++) {
            number(rooms[r]);
            add(" ");
            narrow(short_urls[i], 0, rooms[r], answer, 1);
            add(" ");
            wide(short_urls[i], 0, rooms[r]);
            flush();
        }
    }
    narrow(NULL, 0, ROOM, answer, 1);
    flush();
    narrow("http://h/", 0, ROOM, NULL, 1);
    flush();
    narrow("http://h/", 0, 0, NULL, 1);
    flush();
    narrow("http://h/", 0, ROOM, answer, 0);
    flush();
    for (DWORD i = 0; i < 40; i++) {
        int ascii = 1;
        for (const char *p = urls[i]; *p != 0; p++) {
            ascii &= (unsigned char)*p < 128;
        }
        if (ascii) {
            wide(urls[i], 0, ROOM);
            flush();
        }
    }
    ExitProcess(0);
}
