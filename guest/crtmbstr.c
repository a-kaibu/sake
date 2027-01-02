#include "out.h"

/* msvcrt の多バイトの文字列 (_mbs*)。コードページ 932 と 1252 で、返す位置・長さ・書いたバイトを出す。 */

typedef unsigned char u8;
typedef SIZE_T N;
IMPORT int __cdecl _setmbcp(int page);
IMPORT int *__cdecl _errno(void);
IMPORT void __cdecl free(void *block);
#define F(type, name, ...) IMPORT type __cdecl name(__VA_ARGS__);
F(N, _mbclen, const u8 *) F(u8 *, _mbsinc, const u8 *) F(u8 *, _mbsdec, const u8 *, const u8 *)
F(unsigned int, _mbsnextc, const u8 *) F(N, _mbslen, const u8 *) F(N, _mbstrlen, const char *)
F(N, _mbsnccnt, const u8 *, N) F(N, _mbsnbcnt, const u8 *, N) F(u8 *, _mbsninc, const u8 *, N)
F(void, _mbccpy, u8 *, const u8 *) F(u8 *, _mbschr, const u8 *, unsigned int) F(u8 *, _mbsrchr, const u8 *, unsigned int)
F(u8 *, _mbsstr, const u8 *, const u8 *) F(N, _mbsspn, const u8 *, const u8 *) F(N, _mbscspn, const u8 *, const u8 *)
F(u8 *, _mbspbrk, const u8 *, const u8 *) F(u8 *, _mbsspnp, const u8 *, const u8 *) F(u8 *, _mbstok, u8 *, const u8 *)
F(int, _mbscmp, const u8 *, const u8 *) F(int, _mbsicmp, const u8 *, const u8 *) F(int, _mbsncmp, const u8 *, const u8 *, N)
F(int, _mbsnicmp, const u8 *, const u8 *, N) F(int, _mbsnbcmp, const u8 *, const u8 *, N)
F(int, _mbsnbicmp, const u8 *, const u8 *, N) F(u8 *, _mbscpy, u8 *, const u8 *) F(u8 *, _mbscat, u8 *, const u8 *)
F(u8 *, _mbsncpy, u8 *, const u8 *, N) F(u8 *, _mbsnbcpy, u8 *, const u8 *, N) F(u8 *, _mbsncat, u8 *, const u8 *, N)
F(u8 *, _mbsnbcat, u8 *, const u8 *, N) F(u8 *, _mbsdup, const u8 *) F(u8 *, _mbsupr, u8 *) F(u8 *, _mbslwr, u8 *)
F(u8 *, _mbsnset, u8 *, unsigned int, N) F(u8 *, _mbsnbset, u8 *, unsigned int, N) F(u8 *, _mbsset, u8 *, unsigned int)
F(u8 *, _mbsrev, u8 *)

#define ROOM 24
#define SHOWN 14

/* 命令の数を抑えるため、行にためてから一度に書く。 */
static char text[256];
static int used;

static void flush(void) {
    if (used != 0) {
        text[used++] = '\r';
        text[used++] = '\n';
        text[used] = 0;
        put(text);
        used = 0;
    }
}

static void add(char c) {
    text[used++] = c;
}

static void word(const char *s) {
    while (*s != 0) {
        add(*s++);
    }
}

static void hex(DWORD value) {
    int shift = 28;
    while (shift > 0 && (value >> shift) == 0) {
        shift -= 4;
    }
    for (; shift >= 0; shift -= 4) {
        add("0123456789abcdef"[(value >> shift) & 15]);
    }
}

static void value(const char *name, DWORD v) {
    if (used > 100) {
        flush();
    }
    add(' ');
    word(name);
    add('=');
    hex(v);
}

/* 番地は、s の中なら先頭からのバイト数、NULL なら ffffffff。 */
static void place(const char *name, const u8 *s, const u8 *at) {
    value(name, at == 0 ? 0xFFFFFFFFu : (DWORD)(at - s));
}

/* 器の先頭 12 バイト (標本と set・cat の結果が入る長さ) を書く。 */
static void bytes(const char *name, const u8 *s) {
    int i;
    flush();
    word(name);
    for (i = 0; i < SHOWN; i++) {
        add(' ');
        add("0123456789abcdef"[s[i] >> 4]);
        add("0123456789abcdef"[s[i] & 15]);
    }
    flush();
}

static void number(const char *name, DWORD v) {
    value(name, v);
    value("errno", (DWORD)*_errno());
    *_errno() = 0;
    flush();
}

/* 未使用のバイトを見分けられる器に写す。 */
static u8 *fresh(u8 *to, const u8 *from) {
    int i;
    for (i = 0; i < ROOM; i++) {
        to[i] = 0xEE;
    }
    for (i = 0; from[i] != 0; i++) {
        to[i] = from[i];
    }
    to[i] = 0;
    return to;
}

/* "aあAいa" (932)、全角の英字、後ろの無い先行バイト、跡の字が '\' になる "ソ"。 */
static const u8 *const samples[] = {
    (const u8 *)"", (const u8 *)"abcABC", (const u8 *)"a\x82\xa0" "A\x82\xa2" "a", (const u8 *)"\x82\x60\x82\x81z",
    (const u8 *)"ab\x82", (const u8 *)"\x83\x5c\\x\x83\x5c", (const u8 *)"\x82\xa0\x82\xa0\x82\xa2",
};
static const u8 *const sets[] = {(const u8 *)"", (const u8 *)"a", (const u8 *)"\x82\xa0", (const u8 *)"\\\x82\xa2", (const u8 *)"aA\x82\xa0"};
static const unsigned int chars[] = {0, 'a', '\\', 0x5c, 0x82a0, 0x835c, 0x82, 0xa0};

#define COUNT(a) ((int)(sizeof(a) / sizeof((a)[0])))

static void one(const u8 *s) {
    u8 room[ROOM];
    u8 other[ROOM];
    int i;
    int j;
    N n;
    bytes("sample", fresh(room, s));
    value("len", (DWORD)_mbslen(s));
    value("strlen", (DWORD)_mbstrlen((const char *)s));
    value("clen", (DWORD)_mbclen(s));
    value("nextc", _mbsnextc(s));
    place("inc", s, _mbsinc(s));
    for (n = 0; s[n] != 0; n++) {
        place("dec", s, _mbsdec(s, s + n + 1));
    }
    place("dec first", s, _mbsdec(s, s));
    for (n = 0; n <= 5; n += n < 3 ? 1 : 2) {
        value("nccnt", (DWORD)_mbsnccnt(s, n));
        value("nbcnt", (DWORD)_mbsnbcnt(s, n));
        place("ninc", s, _mbsninc(s, n));
        _mbsncpy(fresh(room, (const u8 *)""), s, n);
        bytes("ncpy", room);
        _mbsnbcpy(fresh(room, (const u8 *)""), s, n);
        bytes("nbcpy", room);
        _mbsncat(fresh(room, (const u8 *)"q"), s, n);
        bytes("ncat", room);
        _mbsnbcat(fresh(room, (const u8 *)"q"), s, n);
        bytes("nbcat", room);
    }
    for (i = 0; i < COUNT(chars); i++) {
        place("chr", s, _mbschr(s, chars[i]));
        place("rchr", s, _mbsrchr(s, chars[i]));
    }
    for (i = 0; i < COUNT(sets); i++) {
        place("str", s, _mbsstr(s, sets[i]));
        value("spn", (DWORD)_mbsspn(s, sets[i]));
        value("cspn", (DWORD)_mbscspn(s, sets[i]));
        place("pbrk", s, _mbspbrk(s, sets[i]));
        place("spnp", s, _mbsspnp(s, sets[i]));
    }
    for (j = 0; j < COUNT(samples); j++) {
        value("cmp", (DWORD)_mbscmp(s, samples[j]));
        value("icmp", (DWORD)_mbsicmp(s, samples[j]));
        for (n = 1; n <= 3; n += 2) {
            value("ncmp", (DWORD)_mbsncmp(s, samples[j], n));
            value("nicmp", (DWORD)_mbsnicmp(s, samples[j], n));
            value("nbcmp", (DWORD)_mbsnbcmp(s, samples[j], n));
            value("nbicmp", (DWORD)_mbsnbicmp(s, samples[j], n));
        }
    }
    /* 後ろの無い先行バイトの文字列を書き換える関数は、実機が終わりの 0 を越えて落ちるので呼ばない。 */
    if (s != samples[4]) {
        bytes("upr", _mbsupr(fresh(room, s)));
        bytes("lwr", _mbslwr(fresh(room, s)));
        bytes("rev", _mbsrev(fresh(room, s)));
        bytes("set", _mbsset(fresh(room, s), '-'));
        bytes("set2", _mbsset(fresh(room, s), 0x82a4));
        for (n = 1; n <= 3; n += 2) {
            bytes("nset", _mbsnset(fresh(room, s), '-', n));
            bytes("nset2", _mbsnset(fresh(room, s), 0x82a4, n));
            bytes("nbset", _mbsnbset(fresh(room, s), '-', n));
            bytes("nbset2", _mbsnbset(fresh(room, s), 0x82a4, n));
        }
    }
    fresh(other, (const u8 *)"");
    _mbccpy(other, s);
    bytes("ccpy", other);
    _mbscat(_mbscpy(fresh(room, (const u8 *)""), s), s);
    bytes("cat", room);
    {
        u8 *copy = _mbsdup(s);
        bytes("dup", fresh(room, copy));
        free(copy);
    }
    for (i = 0; i < COUNT(sets); i++) {
        u8 *token;
        fresh(room, s);
        for (token = _mbstok(room, sets[i]); token != 0; token = _mbstok(0, sets[i])) {
            place("token", room, token);
        }
        bytes("after", room);
    }
}

/* 引数を調べない関数は読んで落ちるので、__try で受けて例外の番号を書く。 */
#define TRIED(name, expression)        \
    __try {                            \
        number(name, expression);      \
    } __except (1) {                   \
        value(name " fault", (DWORD)_exception_code()); \
        flush();                       \
    }

void entry(void) {
    static const int pages[] = {932, 1252};
    u8 room[ROOM];
    int page;
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    for (page = 0; page < 2; page++) {
        value("page", (DWORD)_setmbcp(pages[page]));
        flush();
        for (i = 0; i < COUNT(samples); i++) {
            if (page == 0 || i == 2 || i == 3) {
                one(samples[i]);
            }
        }
        /* 数が写す字より多いつなぎ。 */
        bytes("ncat long", _mbsncat(fresh(room, (const u8 *)"q"), samples[1], 9));
        bytes("nbcat long", _mbsnbcat(fresh(room, (const u8 *)"q"), samples[1], 9));
    }
    *_errno() = 0;
    flush();
    TRIED("chr", _mbschr(0, 'a') == 0);
    TRIED("rchr", _mbsrchr(0, 'a') == 0);
    TRIED("cmp", (DWORD)_mbscmp(0, samples[1]));
    TRIED("icmp", (DWORD)_mbsicmp(samples[1], 0));
    TRIED("str", _mbsstr(0, samples[1]) == 0);
    TRIED("spn", (DWORD)_mbsspn(0, samples[1]));
    TRIED("cspn", (DWORD)_mbscspn(samples[1], 0));
    TRIED("pbrk", _mbspbrk(0, samples[1]) == 0);
    TRIED("spnp", _mbsspnp(samples[1], 0) == 0);
    TRIED("inc", _mbsinc(0) == 0);
    TRIED("dec", _mbsdec(0, fresh(room, samples[1])) == 0);
    ExitProcess(42);
}
