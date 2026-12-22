/*
 * CreateSurface の規則を測る検査 (ddcreate.c・ddmips.c・dddepth.c・ddformat.c) の共通の部品。
 */
#ifndef SAKE_GUEST_DDMAKE_H
#define SAKE_GUEST_DDMAKE_H

#include "ddroots.h"

#define HAS_CAPS 0x1u
#define HAS_SIZE 0x6u
#define HAS_PITCH 0x8u
#define HAS_BACKS 0x20u
#define HAS_DEPTH 0x40u
#define HAS_FORMAT 0x1000u
#define HAS_LEVELS 0x20000u

#define COMPLEX 0x8u
#define FLIP 0x10u
#define PLAIN 0x40u
#define SYSTEM 0x800u
#define TEXTURE 0x1000u
#define VIDEO 0x4000u
#define ZBUFFER 0x20000u
#define MIPMAP 0x400000u

/* 作る面。`count` は DDSD_MIPMAPCOUNT と DDSD_ZBUFFERBITDEPTH の同じ欄。 */
struct wanted {
    DWORD flags;
    DWORD width;
    DWORD height;
    DWORD count;
    DWORD caps[4];
    DWORD format[7];
};

/* 版 `root` の DirectDraw で作る。渡す出力先は前もって 0x5a5a5a5a にする。 */
static HRESULT make(DWORD root, const struct wanted *wanted, void **made) {
    DWORD i;
    clear(root < 2 ? 0x7c : 0x6c);
    desc[1] = wanted->flags;
    desc[2] = wanted->height;
    desc[3] = wanted->width;
    desc[6] = wanted->count;
    if ((wanted->flags & HAS_FORMAT) != 0) {
        desc[18] = 32;
        for (i = 0; i < 7; i++) {
            desc[19 + i] = wanted->format[i];
        }
    }
    desc[26] = wanted->caps[0];
    if (root < 2) {
        for (i = 1; i < 4; i++) {
            desc[26 + i] = wanted->caps[i];
        }
    }
    *made = (void *)0x5a5a5a5a;
    return ((CALL4)SLOT(dd[root], 6))(dd[root], desc, made, NULL);
}

/* 記述の全部の欄のうち、画素の番地でも、画面の大きさで決まる主面の大きさでもないもの。 */
static void described(void *surface, DWORD root) {
    static DWORD got[31];
    DWORD i;
    for (i = 0; i < 31; i++) {
        got[i] = 0;
    }
    got[0] = root < 2 ? 0x7c : 0x6c;
    word("desc", (DWORD)((CALL2)SLOT(surface, 22))(surface, got));
    for (i = 1; i < got[0] / 4; i++) {
        if (i != 9 && got[i] != 0 && !((got[26] & 0x200) != 0 && i >= 2 && i <= 4)) {
            char name[3] = {(char)('0' + i / 10), (char)('0' + i % 10), 0};
            word(name, got[i]);
        }
    }
}

/* 作った答えを一行に書き、作れれば記述を書く。作れなければ書き込まれた出力先を書く。 */
static inline HRESULT made_row(DWORD root, const struct wanted *wanted, void **made) {
    HRESULT hr = make(root, wanted, made);
    word("hr", (DWORD)hr);
    if (hr == 0) {
        described(*made, root);
    } else {
        word("out", (DWORD)*made);
        *made = NULL;
    }
    put("\r\n");
    return hr;
}

static inline void only(DWORD root, const struct wanted *wanted) {
    void *made;
    if (made_row(root, wanted, &made) == 0) {
        release(made);
    }
}

static inline void end_all(void) {
    DWORD root;
    for (root = 0; root < ROOT_COUNT; root++) {
        release(dd[root]);
    }
}

#endif
