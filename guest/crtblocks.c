/*
 * msvcrt.dll のまとめて読み書きする関数 (memcpy・memmove・memset・memcmp・memchr・strlen・strchr・strstr・strcmp) を、番地の
 * 揃え方と長さを全て変えて呼び、ゲストの中の 1 バイトずつの数え方と違う回の数と、答えの要約を書く。重なる範囲の memcpy と、
 * 次の頁に触れられない所で終わる文字列も含む。
 *
 * sake では sake の msvcrt.dll、Windows 実機では OS の msvcrt.dll を使い、標準出力と終了コードを比べる。
 */
#include "out.h"
#include "crt.h"

/* 浮動小数点数を使うオブジェクトが参照する印。 */
int _fltused = 0;

#define SIZE 160
#define SHIFTS 9
#define LENGTHS 48
#define PAGE 4096
#define MEM_RESERVE 0x2000u
#define PAGE_NOACCESS 0x01u
#define PAGE_READWRITE 0x04u
IMPORT BOOL WINAPI VirtualProtect(LPVOID address, SIZE_T size, DWORD protect, DWORD *before);

static unsigned char used[SIZE];
static unsigned char expected[SIZE];
static DWORD different;
static DWORD summary;

static void note(DWORD value) {
    summary = summary * 31u + value;
}

static void fill(unsigned char *at) {
    int i;
    for (i = 0; i < SIZE; i++) {
        at[i] = (unsigned char)(i * 7 + 1);
    }
}

static void compare_buffers(void) {
    int i;
    for (i = 0; i < SIZE; i++) {
        different += used[i] != expected[i];
        note(used[i]);
    }
}

static int position(const void *found, const void *base) {
    return found == NULL ? -1 : (int)((const char *)found - (const char *)base);
}

static void agree(int got, int wanted) {
    different += got != wanted;
    note((DWORD)got);
}

static void report(const char *name) {
    put(name);
    line(".different", different);
    put(name);
    line(".summary", summary);
    different = 0;
    summary = 0;
}

/* 元を別の器へ読んでから書く写し (重なっても元の値を写す)。 */
static void copy_apart(int to, int from, int n) {
    unsigned char held[SIZE];
    int i;
    for (i = 0; i < n; i++) {
        held[i] = expected[from + i];
    }
    for (i = 0; i < n; i++) {
        expected[to + i] = held[i];
    }
}

static void copies(void *(*copy)(void *, const void *, size_t)) {
    int to, from, n;
    for (to = 0; to < SHIFTS * 2; to++) {
        for (from = 0; from < SHIFTS * 2; from++) {
            for (n = 0; n < LENGTHS; n++) {
                fill(used);
                fill(expected);
                agree(position(copy(used + to, used + from, (size_t)n), used), to);
                copy_apart(to, from, n);
                compare_buffers();
            }
        }
    }
}

static void sets(void) {
    int to, n, i;
    for (to = 0; to < SHIFTS; to++) {
        for (n = 0; n < LENGTHS; n++) {
            fill(used);
            fill(expected);
            agree(position(memset(used + to, 0x1A5 + n, (size_t)n), used), to);
            for (i = 0; i < n; i++) {
                expected[to + i] = (unsigned char)(0x1A5 + n);
            }
            compare_buffers();
        }
    }
}

/* at から n バイトで、最初の違いの向き。 */
static int order(const unsigned char *a, const unsigned char *b, int n) {
    int i;
    for (i = 0; i < n; i++) {
        if (a[i] != b[i]) {
            return a[i] < b[i] ? -1 : 1;
        }
    }
    return 0;
}

static int first(const unsigned char *at, unsigned char wanted, int n) {
    int i;
    for (i = 0; i < n; i++) {
        if (at[i] == wanted) {
            return i;
        }
    }
    return -1;
}

/* used の a から長さ n の文字列を作る (違いを置く位置 at が長さの中なら 0x80 にする)。 */
static char *text_at(unsigned char *buffer, int start, int n, int at) {
    int i;
    for (i = 0; i < n; i++) {
        buffer[start + i] = (unsigned char)('a' + i % 5);
    }
    if (at < n) {
        buffer[start + at] = 0x80;
    }
    buffer[start + n] = 0;
    return (char *)buffer + start;
}

static void scans(void) {
    int a, b, n, at;
    for (a = 0; a < SHIFTS; a++) {
        for (n = 0; n < LENGTHS; n++) {
            char *x = text_at(used, a, n, n / 2);
            agree((int)strlen(x), n);
            agree(position(strchr(x, 'c'), x), first((unsigned char *)x, 'c', n));
            agree(position(strchr(x, 0x180), x), first((unsigned char *)x, 0x80, n));
            agree(position(strchr(x, 0), x), n);
            agree(position(strchr(x, 'z'), x), -1);
            agree(position(memchr(x, 0x180, (size_t)n), x), first((unsigned char *)x, 0x80, n));
            agree(position(memchr(x, 0, (size_t)n), x), -1);
            agree(position(memchr(x, 0, (size_t)n + 1), x), n);
        }
    }
    report("scans");
    for (a = 0; a < SHIFTS; a++) {
        for (b = 0; b < SHIFTS; b++) {
            for (n = 0; n < LENGTHS; n++) {
                for (at = 0; at <= n; at += 5) {
                    char *x = text_at(used, a, n, n);
                    char *y = text_at(expected, b, n, at);
                    agree(strcmp(x, y), order((unsigned char *)x, (unsigned char *)y, n + 1));
                    agree(strcmp(y, x), order((unsigned char *)y, (unsigned char *)x, n + 1));
                    agree(memcmp(x, y, (size_t)n), order((unsigned char *)x, (unsigned char *)y, n));
                }
            }
        }
    }
    report("compare");
}

static int first_in(const char *text, const char *needle) {
    int i, j;
    for (i = 0;; i++) {
        for (j = 0; needle[j] != 0 && text[i + j] == needle[j]; j++) {
        }
        if (needle[j] == 0) {
            return i;
        }
        if (text[i] == 0) {
            return -1;
        }
    }
}

static void searches(void) {
    static const char *const needles[] = {"", "a", "c", "ab", "ea", "abc", "deab", "abcdeabcd", "\x80", "\x80\x61", "az", "z"};
    int a, n, k;
    for (a = 0; a < SHIFTS; a++) {
        for (n = 0; n < LENGTHS; n++) {
            char *x = text_at(used, a, n, n * 3 / 4);
            for (k = 0; k < (int)(sizeof(needles) / sizeof(needles[0])); k++) {
                agree(position(strstr(x, needles[k]), x), first_in(x, needles[k]));
            }
        }
    }
    report("strstr");
}

/* 触れられない頁の直前で終わる範囲。語の単位で読む実装が次の頁へ出ると、ここで例外になる。 */
static void page_ends(void) {
    unsigned char *pages = (unsigned char *)VirtualAlloc(NULL, PAGE * 2, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE);
    unsigned char *end = pages + PAGE;
    DWORD before = 0;
    int n;
    VirtualProtect(end, PAGE, PAGE_NOACCESS, &before);
    for (n = 0; n < LENGTHS; n++) {
        unsigned char *x = end - n - 1;
        char *text = text_at(pages, (int)(x - pages), n, n);
        agree((int)strlen(text), n);
        agree(position(strchr(text, 'z'), text), -1);
        agree(position(strstr(text, "az"), text), -1);
        agree(strcmp(text, text), 0);
        agree(memcmp(text, text, (size_t)n + 1), 0);
        agree(position(memchr(text, 'z', (size_t)n + 1), text), -1);
        memset(x, 'q', (size_t)n + 1);
        agree(position(memcpy(pages, x, (size_t)n + 1), pages), 0);
        agree(position(memmove(x, pages, (size_t)n + 1), x), 0);
        agree(pages[n], 'q');
    }
    report("page_end");
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    copies(memcpy);
    report("memcpy");
    copies(memmove);
    report("memmove");
    sets();
    report("memset");
    scans();
    searches();
    page_ends();
    ExitProcess(42);
}
