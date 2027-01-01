#include "out.h"

/* msvcrt の _msize・_aligned_*・qsort_s・bsearch_s・_lfind・_lsearch・_memccpy・_swab・_strset・_rotl。比べる関数を呼ぶ順も書く。 */

typedef int(__cdecl *Compare)(const void *, const void *);
typedef int(__cdecl *Told)(void *, const void *, const void *);
IMPORT void *__cdecl malloc(SIZE_T size);
IMPORT void *__cdecl calloc(SIZE_T count, SIZE_T size);
IMPORT void *__cdecl realloc(void *block, SIZE_T size);
IMPORT void __cdecl free(void *block);
IMPORT SIZE_T __cdecl _msize(void *block);
IMPORT void *__cdecl _aligned_malloc(SIZE_T size, SIZE_T alignment);
IMPORT void *__cdecl _aligned_realloc(void *block, SIZE_T size, SIZE_T alignment);
IMPORT void __cdecl _aligned_free(void *block);
IMPORT void __cdecl qsort_s(void *base, SIZE_T count, SIZE_T width, Told compare, void *context);
IMPORT void *__cdecl bsearch_s(const void *key, const void *base, SIZE_T count, SIZE_T width, Told compare, void *context);
IMPORT void *__cdecl _lfind(const void *key, const void *base, unsigned int *count, unsigned int width, Compare compare);
IMPORT void *__cdecl _lsearch(const void *key, void *base, unsigned int *count, unsigned int width, Compare compare);
IMPORT void *__cdecl _memccpy(void *to, const void *from, int c, SIZE_T count);
IMPORT void __cdecl _swab(char *from, char *to, int count);
IMPORT char *__cdecl _strset(char *text, int c);
IMPORT char *__cdecl _strnset(char *text, int c, SIZE_T count);
IMPORT unsigned int __cdecl _rotl(unsigned int value, int shift);
IMPORT unsigned int __cdecl _rotr(unsigned int value, int shift);
IMPORT unsigned long __cdecl _lrotl(unsigned long value, int shift);
IMPORT unsigned long __cdecl _lrotr(unsigned long value, int shift);
IMPORT int *__cdecl _errno(void);

static void error(void) {
    line("  errno", (DWORD)*_errno());
    *_errno() = 0;
}

static int __cdecl numbers(const void *a, const void *b) {
    line("    compare", (DWORD)(*(const int *)a * 1000 + *(const int *)b));
    return *(const int *)a - *(const int *)b;
}

static int __cdecl directed(void *context, const void *a, const void *b) {
    return numbers(a, b) * *(const int *)context;
}

static void all(const char *name, const int *values, unsigned int count) {
    unsigned int at;
    put(name);
    put("\r\n");
    for (at = 0; at < count; at++) {
        line("  value", (DWORD)values[at]);
    }
}

static void shown(const char *name, const char *text) {
    put(name);
    put(" [");
    put(text);
    put("]\r\n");
}

void entry(void) {
    static const int unsorted[12] = {7, 3, 11, 1, 9, 5, 2, 12, 8, 4, 10, 6};
    int values[16];
    int down = -1;
    int key;
    unsigned int count;
    unsigned int at;
    char *block;
    char text[16] = "abcdefgh";
    char moved[24] = "................";
    SIZE_T size;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    *_errno() = 0;
    put("msize\r\n");
    for (size = 0; size < 20; size += 3) {
        block = malloc(size);
        line("  malloc", (DWORD)_msize(block));
        block = realloc(block, size + 100);
        line("  larger", (DWORD)_msize(block));
        block = realloc(block, 2);
        line("  smaller", (DWORD)_msize(block));
        free(block);
    }
    block = calloc(3, 7);
    line("  calloc", (DWORD)_msize(block));
    free(block);
    line("  null", (DWORD)_msize(NULL));
    error();
    put("aligned\r\n");
    for (size = 1; size <= 4096; size *= 16) {
        block = _aligned_malloc(100, size);
        line("  on", ((SIZE_T)block & (size - 1)) == 0);
        block[0] = 'a';
        block[99] = 'z';
        block = _aligned_realloc(block, 300, size);
        line("  kept", block[0] == 'a' && block[99] == 'z' && ((SIZE_T)block & (size - 1)) == 0);
        _aligned_free(block);
    }
    line("  odd", _aligned_malloc(10, 24) == NULL);
    error();
    line("  zero alignment", _aligned_malloc(10, 0) == NULL);
    error();
    _aligned_free(NULL);
    error();
    for (at = 0; at < 12; at++) {
        values[at] = unsorted[at];
    }
    put("qsort_s\r\n");
    qsort_s(values, 12, sizeof(int), directed, &down);
    all("  down", values, 12);
    key = 9;
    line("  found", (DWORD)((int *)bsearch_s(&key, values, 12, sizeof(int), directed, &down) - values));
    key = 13;
    line("  missing", bsearch_s(&key, values, 12, sizeof(int), directed, &down) == NULL);
    qsort_s(values, 12, 0, directed, &down);
    error();
    qsort_s(values, 12, sizeof(int), NULL, &down);
    error();
    put("lfind\r\n");
    count = 5;
    key = values[3];
    line("  at", (DWORD)((int *)_lfind(&key, values, &count, sizeof(int), numbers) - values));
    key = 100;
    line("  none", _lfind(&key, values, &count, sizeof(int), numbers) == NULL);
    line("  added", (DWORD)((int *)_lsearch(&key, values, &count, sizeof(int), numbers) - values));
    line("  count", count);
    line("  again", (DWORD)((int *)_lsearch(&key, values, &count, sizeof(int), numbers) - values));
    line("  count", count);
    put("bytes\r\n");
    line("  found", (DWORD)((char *)_memccpy(moved, text, 'd', 8) - moved));
    shown("  moved", moved);
    line("  none", _memccpy(moved, text, 'x', 6) == NULL);
    shown("  moved", moved);
    _swab(text, moved, 7);
    error();
    shown("  swab", moved);
    _swab(text, moved, -2);
    error();
    _swab(text, moved, 1);
    error();
    shown("  swab", moved);
    shown("  strnset", _strnset(text, '-', 3));
    shown("  strnset", _strnset(text, '+', 40));
    shown("  strset", _strset(text, '#'));
    put("rotate\r\n");
    for (at = 0; at < 6; at++) {
        static const int shifts[6] = {0, 1, 31, 32, 33, -1};
        line("  rotl", _rotl(0x12345678u, shifts[at]));
        line("  rotr", _rotr(0x12345678u, shifts[at]));
        line("  lrotl", (DWORD)_lrotl(0x80000001u, shifts[at]));
        line("  lrotr", (DWORD)_lrotr(0x80000001u, shifts[at]));
    }
    error();
    ExitProcess(42);
}
