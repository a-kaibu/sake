/*
 * GIF と JPEG のデコーダーが、見出しを読むために流れのどこまでを読むかの測定。見出しの終わりが 4096 バイトの塊の境の前後に来るように、
 * 注釈を足したファイルをゲストの中で作り、作った後と絵を取った後の流れの位置を書く。
 */
#include "wictried.h"

/* 合わせて total バイトの、一つ most バイトまでの JPEG の注釈。 */
static void add_marks(DWORD total, DWORD most) {
    while (total != 0) {
        DWORD size = total <= most ? total : total - most < 4 ? most - 4 : most, i;
        made[len] = 0xff;
        made[len + 1] = 0xfe;
        made[len + 2] = (unsigned char)((size - 2) >> 8);
        made[len + 3] = (unsigned char)(size - 2);
        for (i = 4; i < size; i++) {
            made[len + i] = 0x7a;
        }
        len += size;
        total -= size;
    }
}

/* 走査の見出しの終わりを edge に置いた JPEG。 */
static void jpeg(DWORD edge, DWORD most) {
    DWORD size, scan = 2;
    const unsigned char *from = base(1, &size);
    while (from[scan + 1] != 0xda) {
        scan += 2 + ((DWORD)from[scan + 2] << 8 | from[scan + 3]);
    }
    scan += 2 + ((DWORD)from[scan + 2] << 8 | from[scan + 3]);
    len = 0;
    add(from, 20);
    add_marks(edge - scan, most);
    add(from + 20, size - 20);
    tried(most == 1000 ? "jpeg-many" : "jpeg-one", edge);
}

/* 絵の見出しの終わりを edge に置いた GIF。second なら、一つ目の絵の後の注釈で二つ目の絵の見出しを置く。 */
static void gif(DWORD edge, int second) {
    static const unsigned char trailer[] = {0x3b};
    DWORD size;
    const unsigned char *from = base(2, &size);
    len = 0;
    add(from, 25);
    if (second) {
        add(shot, sizeof shot);
    }
    add_notes(edge - 10 - len);
    add(shot, sizeof shot);
    add(trailer, 1);
    tried(second ? "gif-second" : "gif-first", edge);
}

void entry(void) {
    static const signed char near[] = {-40, -11, -10, -9, -1, 0, 1, 2, 4, 5, 6, 40};
    DWORD k, i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wic = factory();
    for (k = 1; k < 4; k++) {
        for (i = 0; i < sizeof near; i++) {
            DWORD edge = k * 4096 + (DWORD)(int)near[i];
            jpeg(edge, 1000);
            jpeg(edge, 60000);
            gif(edge, 0);
            gif(edge, 1);
        }
    }
    RELEASE(wic);
    ExitProcess(42);
}
