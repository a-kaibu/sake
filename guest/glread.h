/* glGet の四つの型で一つの名前を読み、書かれた語を全て書き出す。 */
#ifndef SAKE_GUEST_GLREAD_H
#define SAKE_GUEST_GLREAD_H

#include "out.h"
#include "glcalls.h"

#define BLANK 0x5A5A5A5Au
/* 最も多い値は行列の 16。17 番目は、それより多く書かれたことを見つける。 */
#define ROOM 17

int _fltused = 1;

typedef struct {
    int integers[ROOM];
    float singles[ROOM];
    double doubles[ROOM];
    BYTE booleans[ROOM + 3];
} Answer;

static DWORD word(const void *at, DWORD index) {
    return ((const volatile DWORD *)at)[index];
}

static void blank(Answer *answer) {
    volatile DWORD *words = (volatile DWORD *)answer;
    DWORD i;
    for (i = 0; i < sizeof *answer / 4; i++) {
        words[i] = BLANK;
    }
}

static void read(DWORD name, Answer *answer) {
    blank(answer);
    glGetIntegerv(name, answer->integers);
    glGetFloatv(name, answer->singles);
    glGetDoublev(name, answer->doubles);
    glGetBooleanv(name, answer->booleans);
}

static DWORD count(const Answer *answer) {
    DWORD n = ROOM;
    while (n > 0 && word(answer->integers, n - 1) == BLANK) {
        n--;
    }
    return n;
}

static inline BOOL same(const Answer *a, const Answer *b) {
    DWORD i;
    for (i = 0; i < sizeof *a / 4; i++) {
        if (word(a, i) != word(b, i)) {
            return FALSE;
        }
    }
    return TRUE;
}

static void show(const char *kind, DWORD name, const Answer *answer) {
    DWORD n = count(answer);
    DWORD i;
    put(kind);
    put(".");
    put_hex(name);
    put(" i");
    for (i = 0; i < n; i++) {
        put(" ");
        put_hex(word(answer->integers, i));
    }
    put(" f");
    for (i = 0; i < n; i++) {
        put(" ");
        put_hex(word(answer->singles, i));
    }
    /* 倍精度が、単精度を広げた値でないときだけ書く。 */
    for (i = 0; i < n; i++) {
        double wide = answer->singles[i];
        if (word(&wide, 0) != word(answer->doubles, 2 * i) || word(&wide, 1) != word(answer->doubles, 2 * i + 1)) {
            put(" d");
            put_hex(i);
            put(" ");
            put_hex(word(answer->doubles, 2 * i + 1));
            put(" ");
            put_hex(word(answer->doubles, 2 * i));
        }
    }
    put(" b");
    for (i = 0; i < n; i++) {
        put(" ");
        put_hex(answer->booleans[i]);
    }
    put("\r\n");
}

#endif
