/* imagehlp の証明書の表の歩き方: 表の中身を手置きして、数える位置と見出しの位置を測る。 */
#include "imagecert.h"

/* 表の中身を語の並びで手置きする: 長さ、版と型。`start` は表の位置、`size` は表の大きさ。 */
static void raw(const char *name, DWORD start, DWORD size, const DWORD *words, int count) {
    SHAPE none = {0, 16, 0, 0};
    put(name);
    put("\r\n");
    build(none);
    for (int i = 0; i < count; i++) {
        word(image + start + 4 * i, words[i]);
    }
    word(image + 0x98 + 96 + 32, start);
    word(image + 0x98 + 96 + 36, size);
    image_size = start + size;
    store(NAME, image_size);
    HANDLE file = open_with(GENERIC_READ);
    enumerate(file, 0xff, 8, 1);
    enumerate(file, 0, 8, 1);
    enumerate(file, 2, 8, 1);
    for (DWORD i = 0; i < 4; i++) {
        header(file, i);
    }
    CloseHandle(file);
}

#define T 0x00020200u
#define RAW(name, start, size, ...) \
    do { \
        static const DWORD w[] = {__VA_ARGS__}; \
        raw(name, start, size, w, (int)(sizeof(w) / sizeof(w[0]))); \
    } while (0)

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    RAW("zero typed", 0x800, 24, 12, T, 0x11111111, 0, 0, T);
    RAW("zero revision", 0x800, 24, 12, T, 0x11111111, 0, 0, 0x00000010u);
    RAW("zero all", 0x800, 24, 12, T, 0x11111111, 0, 0, 0);
    RAW("zero all long", 0x800, 40, 12, T, 0x11111111, 0, 0, 0, 0, 0, 0, 0);
    RAW("zero all short", 0x800, 20, 12, T, 0x11111111, 0, 0);
    RAW("zero remain seven", 0x800, 23, 12, T, 0x11111111, 0, 0, T);
    RAW("one zero", 0x800, 8, 0, T);
    RAW("one zero blank", 0x800, 8, 0, 0);
    RAW("remain four", 0x800, 20, 12, T, 0x11111111, 0, 12);
    RAW("remain one", 0x800, 17, 12, T, 0x11111111, 0, 12);
    RAW("tiny table", 0x800, 4, 4);
    RAW("tiny table eight", 0x800, 8, 8, T);
    RAW("three entries", 0x800, 48, 12, T, 1, 0, 12, T, 2, 0, 12, T, 3, 0);
    RAW("at two", 0x802, 40, 0x000c0000u, 0x02000000u, 0x00010002u, 0, 0x000c0000u, 0x02000000u, 0x00020002u, 0, 0, 0);
    RAW("at four a", 0x804, 32, 12, T, 1, 0, 12, T, 2, 0);
    RAW("at four b", 0x804, 40, 12, T, 1, 12, T, 2, 0, 0, 0, 0);
    RAW("at four c", 0x804, 40, 20, T, 1, 2, 3, 12, T, 4, 0, 0);
    RAW("at four d", 0x804, 40, 8, T, 12, T, 4, 0, 12, T, 5, 0);
    RAW("at four e", 0x804, 40, 16, T, 1, 2, 12, T, 4, 0, 0, 0);
    RAW("at eight", 0x808, 32, 12, T, 1, 0, 12, T, 2, 0);
    RAW("odd length", 0x800, 40, 9, T, 1, 0, 9, T, 2, 0, 0, 0);
    RAW("huge length", 0x800, 32, 12, T, 1, 0, 0xfffffff9u, T, 2, 0);
    RAW("wraps", 0x800, 32, 0xfffffff0u, T, 1, 0, 12, T, 2, 0);
    DeleteFileA(NAME);
    ExitProcess(42);
}
