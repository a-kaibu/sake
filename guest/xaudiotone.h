/*
 * xaudiotone と xaudiotail が、guest/xaudiomix.h の場面のうち自分の分を順に鳴らす。場面を二つに分けるのは、一つのゲストの命令の数を
 * 性質試験で繰り返せる数に収めるため。
 */
#ifndef SAKE_GUEST_XAUDIOTONE_H
#define SAKE_GUEST_XAUDIOTONE_H

#include "xaudiomix.h"

/* xaudiotone が鳴らす場面の数。残りを xaudiotail が鳴らす。 */
#define HEAD_SCENES 46

static void play_scenes(const char *name, DWORD from, DWORD to) {
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put(name);
    put(": start\r\n");
    CoInitialize(NULL);
    for (i = from; i < to; i++) {
        play(&scenes[i], NULL);
        put(scenes[i].name);
        line(" passes", step);
    }
    close_engine();
    put(name);
    put(": end\r\n");
}

#endif
