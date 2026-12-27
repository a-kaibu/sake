/* imagehlp の証明書の表の後ろにバイトのあるファイルと、表より短いファイルの端。 */
#include "imagecert.h"

/* 表の後ろに `extra` バイトを足して、数え、見出し、足すのと外すのを見る。 */
static void tail(const char *name, DWORD start, DWORD size, DWORD extra, const DWORD *words, int count) {
    SHAPE none = {0, 16, 0, 0};
    put(name);
    put("\r\n");
    for (int pass = 0; pass < 2; pass++) {
        build(none);
        for (int i = 0; i < count; i++) {
            word(image + start + 4 * i, words[i]);
        }
        word(image + 0x98 + 96 + 32, start);
        word(image + 0x98 + 96 + 36, size);
        image_size = start + size + extra;
        fill(image + start + size, extra, 0x77);
        store(NAME, image_size);
        HANDLE file = open_with(GENERIC_READ | GENERIC_WRITE);
        if (pass == 0) {
            enumerate(file, 0xff, 8, 1);
            header(file, 0);
            header(file, 1);
            data(file, 0, 128, 0);
            adding(file, 9, 0x200, 2);
        } else {
            removing(file, 0);
        }
        file_state(file);
        CloseHandle(file);
    }
}

#define T 0x00020200u
#define TAIL(name, start, size, extra, ...) \
    do { \
        static const DWORD w[] = {__VA_ARGS__}; \
        tail(name, start, size, extra, w, (int)(sizeof(w) / sizeof(w[0]))); \
    } while (0)

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    TAIL("after one", 0x800, 32, 1, 12, T, 1, 0, 12, T, 2, 0);
    TAIL("after four", 0x800, 32, 4, 12, T, 1, 0, 12, T, 2, 0);
    TAIL("after seven", 0x800, 32, 7, 12, T, 1, 0, 12, T, 2, 0);
    TAIL("after eight", 0x800, 32, 8, 12, T, 1, 0, 12, T, 2, 0);
    TAIL("after nine", 0x800, 32, 9, 12, T, 1, 0, 12, T, 2, 0);
    TAIL("size one", 0x800, 1, 0, 12);
    TAIL("size four", 0x800, 4, 0, 4);
    TAIL("size seven", 0x800, 7, 0, 12, T);
    TAIL("size eight", 0x800, 8, 0, 8, T);
    TAIL("size eight long", 0x800, 8, 0, 100, T);
    TAIL("size twelve", 0x800, 12, 0, 12, T, 1);
    TAIL("size twelve short", 0x800, 12, 0, 8, T, 1);
    TAIL("size four filled", 0x800, 4, 4, 4);
    TAIL("size four long tail", 0x800, 4, 16, 4);
    TAIL("remain four filled", 0x800, 20, 4, 12, T, 1, 0, 12);
    TAIL("remain four tail", 0x800, 20, 12, 12, T, 1, 0, 12);
    TAIL("remain eight", 0x800, 24, 0, 12, T, 1, 0, 8, T);
    TAIL("past end", 0x800, 64, 0, 12, T, 1, 0, 12, T, 2, 0);
    TAIL("past end by one", 0x800, 33, 0, 12, T, 1, 0, 12, T, 2, 0);
    TAIL("unaligned two", 0x804, 40, 0, 12, T, 1, 12, T, 2, 0, 0, 0, 0);
    TAIL("unaligned typed", 0x804, 40, 0, 0, 24, T, 1, 2, 3, 4, 8, T, 0);
    TAIL("unaligned four only", 0x804, 12, 0, 12, T, 1);
    DeleteFileA(NAME);
    ExitProcess(42);
}
