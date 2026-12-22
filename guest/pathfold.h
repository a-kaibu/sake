/* PathCanonicalizeW の答えと結果を一つごとに一行書く、共通の部分 (`guest/pathcanon.c`・`guest/pathcanon5.c`)。 */
#include "out.h"

typedef unsigned short WCH;
IMPORT BOOL WINAPI PathCanonicalizeW(WCH *result, const WCH *path);

#define MARK 1234u
#define SIZE 700u

static char text[65536];
static DWORD used;
static WCH result_text[SIZE];

static void flush(void) {
    DWORD written;
    WriteFile(out, text, used, &written, NULL);
    used = 0;
}

static void ch(char c) {
    if (used == sizeof text) {
        flush();
    }
    text[used++] = c;
}

static void str(const char *s) {
    while (*s != 0) {
        ch(*s++);
    }
}

static void wide(const WCH *s) {
    while (*s != 0) {
        ch(*s == ' ' ? '_' : *s < 0x7F ? (char)*s : '?');
        s++;
    }
}

static void number(DWORD value) {
    int i;
    for (i = 28; i >= 0; i -= 4) {
        DWORD nibble = (value >> i) & 0xF;
        ch((char)(nibble < 10 ? '0' + nibble : 'a' + nibble - 10));
    }
}

static void fold(const WCH *path, DWORD brief) {
    DWORD i, error;
    BOOL ok;
    for (i = 0; i < SIZE; i++) {
        result_text[i] = 'x';
    }
    result_text[SIZE - 1] = 0;
    SetLastError(MARK);
    ok = PathCanonicalizeW(result_text, path);
    error = GetLastError();
    if (!brief) {
        wide(path);
    }
    str(" -> ");
    ch((char)('0' + ok));
    ch(' ');
    if (brief) {
        for (i = 0; result_text[i] != 0; i++) {
        }
        number(i);
    } else {
        for (i = 0; i < 8 && result_text[i] == 'x'; i++) {
        }
        if (i == 8) {
            str("untouched");
        } else {
            wide(result_text);
        }
    }
    if (error != MARK) {
        str(" !");
        number(error);
    }
    str("\r\n");
}

/* 5 つの字を長さ `size` だけ並べた全ての文字列を畳む。 */
static void strings(DWORD size) {
    static const char SYMBOLS[5] = {'a', '\\', '/', ':', '.'};
    WCH path[64];
    DWORD total = 1, n, k;
    for (k = 0; k < size; k++) {
        total *= 5;
    }
    for (n = 0; n < total; n++) {
        DWORD rest = n;
        for (k = 0; k < size; k++) {
            path[k] = (unsigned char)SYMBOLS[rest % 5];
            rest /= 5;
        }
        path[size] = 0;
        fold(path, 0);
    }
}
