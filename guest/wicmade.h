/* 位置を測るファイルをゲストの中で作る道具 (wicreach.c・wicparts.c・wicrecount.c)。元のファイルは wicstepfiles.h。 */
#ifndef SAKE_GUEST_WICMADE_H
#define SAKE_GUEST_WICMADE_H
#include "wicmeta.h"
#include "wicstepfiles.h"

/* 後に付ける、読まれないはずのバイトの数。 */
#define TAIL 9000

static unsigned char made[40000];
static DWORD len;

static void add(const unsigned char *from, DWORD count) {
    DWORD i;
    for (i = 0; i < count; i++) {
        made[len + i] = from[i];
    }
    len += count;
}

/* 合わせて total バイトの、一つ 200 バイトまでの GIF の注釈。 */
static inline void add_notes(DWORD total) {
    while (total != 0) {
        DWORD size = total <= 200 ? total : total - 200 < 5 ? 195 : 200, i;
        made[len] = 0x21;
        made[len + 1] = 0xfe;
        made[len + 2] = (unsigned char)(size - 4);
        for (i = 3; i + 1 < size; i++) {
            made[len + i] = 0x7a;
        }
        made[len + size - 1] = 0;
        len += size;
        total -= size;
    }
}

static void at(void *stream, const char *what, HRESULT hr) {
    DWORD error = GetLastError(), place[2] = {FILLED, FILLED};
    put("  ");
    put(what);
    put("=");
    put_hex((DWORD)hr);
    if (error != MARK) {
        put(" error=");
        put_hex(error);
    }
    CALL4(stream, STREAM_SEEK, 0, 0, 1, place);
    put(" at=");
    put_hex(place[0]);
    put("\r\n");
    SetLastError(MARK);
}

/* 読まれないはずのバイトを後に付ける。 */
static inline void add_tail(void) {
    DWORD i;
    for (i = 0; i < TAIL; i++) {
        made[len + i] = 0;
    }
    len += TAIL;
}

static const unsigned char *base(DWORD number, DWORD *size) {
    DWORD i, start = 0;
    for (i = 0; i < number; i++) {
        start += files[i].size;
    }
    *size = files[number].size;
    return small + start;
}

/* 一つの絵。中身は一画素。 */
static const unsigned char shot[] = {0x2c, 0, 0, 0, 0, 1, 0, 1, 0, 0, 2, 2, 0x44, 1, 0};

#endif
