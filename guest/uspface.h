/* usp10 の幅と描画のゲスト (`uspshape.c`・`uspstr.c`・`uspdraw.c`・`uspdrawp.c`) が共に使う、書体の一覧と、グリフの列の作り方。 */
#ifndef SAKE_GUEST_USPFACE_H
#define SAKE_GUEST_USPFACE_H

#include "textout.h"
#include "uspdecl.h"

static const struct shown FACES[] = {
    {"memory", "Kikizake 7e471000", -20, 400, 0},
    {"gothic", "MS Gothic", -16, 400, 128},
    {"pgothic", "MS PGothic", -26, 400, 0},
    {"ui.bold", "MS UI Gothic", -26, 700, 128},
};

#define ROOM 32
static ITEM items[ROOM];
static int found;
static WORD glyphs[ROOM], clusters[ROOM], visible[ROOM];
static int steps[ROOM], offsets[2 * ROOM], abc[3], made;
static void *cache;

/* グリフの列と置き方の書き先を、測る前の値で埋める。 */
static inline void cleared(void) {
    int i;
    for (i = 0; i < ROOM; i++) {
        glyphs[i] = clusters[i] = visible[i] = 0xEEEE;
        steps[i] = offsets[2 * i] = offsets[2 * i + 1] = -7;
    }
    abc[0] = abc[1] = abc[2] = made = -7;
}

#endif
