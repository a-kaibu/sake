/*
 * GIF の作りの一つずつを 4096 バイトの塊の境の前後に置いて、見出しを読んだ後の流れの位置を書く測定。
 */
#include "wictried.h"

/* 塊の境に置く、GIF の作りの一つずつ。 */
static const unsigned char control[] = {0x21, 0xf9, 4, 0, 9, 0, 0, 0};
static const unsigned char repeats[] = {0x21, 0xff, 11, 'N', 'E', 'T', 'S', 'C', 'A', 'P', 'E', '2', '.', '0', 3, 1, 0, 0, 0};
static const unsigned char other[] = {0x21, 0xff, 11, 'M', 'I', 'N', 'E', ' ', 'O', 'W', 'N', '1', '.', '0', 3, 1, 0, 0, 2, 5, 6, 0};
static const unsigned char named[] = {0x21, 0xff, 5, 'S', 'H', 'O', 'R', 'T', 3, 1, 0, 0, 0};
static const unsigned char plain[] = {0x21, 1, 12, 0, 0, 0, 0, 1, 0, 1, 0, 8, 8, 1, 0, 2, 'h', 'i', 0};
static const unsigned char note[] = {0x21, 0xfe, 5, 'h', 'e', 'l', 'l', 'o', 3, 'y', 'o', 'u', 0};
static const unsigned char colored[] = {0x2c, 0, 0, 0, 0, 1, 0, 1, 0, 0x81, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 2, 2, 0x44, 1, 0};
static const struct {
    const char *name;
    const unsigned char *bytes;
    DWORD size;
} parts[] = {{"control", control, sizeof control}, {"repeats", repeats, sizeof repeats}, {"other", other, sizeof other}, {"named", named, sizeof named}, {"plain", plain, sizeof plain}, {"note", note, sizeof note}, {"colored", colored, sizeof colored}, {"shot", shot, sizeof shot}};

/* 一つの作りを edge から置いた GIF。 */
static void part(DWORD number, DWORD edge) {
    static const unsigned char trailer[] = {0x3b};
    DWORD size;
    const unsigned char *from = base(2, &size);
    len = 0;
    add(from, 25);
    add_notes(edge - len);
    add(parts[number].bytes, parts[number].size);
    add(shot, sizeof shot);
    add(trailer, 1);
    tried(parts[number].name, edge);
}

void entry(void) {
    DWORD k, i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wic = factory();
    for (k = 0; k < sizeof parts / sizeof *parts; k++) {
        for (i = 0; i < parts[k].size + 3; i++) {
            part(k, 4097 - i);
        }
    }
    RELEASE(wic);
    ExitProcess(42);
}
