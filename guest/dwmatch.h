/* 家族から書体を選ばせて、選ばれた並びを書くゲスト (dwmatch・dwtypomatch) の共通の部分。 */
#ifndef SAKE_GUEST_DWMATCH_H
#define SAKE_GUEST_DWMATCH_H

#include "dwpath.h"

static void add_font(void *font) {
    void *face = NULL;
    add_field(" ", SLOT(font, 4, GETFN)(font));
    add_field("/", SLOT(font, 5, GETFN)(font));
    add_field("/", SLOT(font, 6, GETFN)(font));
    add_field("/", SLOT(font, 10, GETFN)(font));
    if (SLOT(font, 13, OUTFN)(font, &face) == 0) {
        read_path(face);
        release(face);
        add("/");
        add_wide(file_name());
    }
}

static void match(DWORD number, void *family, DWORD weight, DWORD stretch, DWORD style) {
    void *first = NULL;
    void *list = NULL;
    DWORD count, i;
    add_field("m.", number);
    add_field(" ", weight);
    add_field(",", stretch);
    add_field(",", style);
    add(":");
    SLOT(family, 7, MATCHFN)(family, weight, stretch, style, &first);
    add_font(first);
    release(first);
    add(" |");
    SLOT(family, 8, MATCHFN)(family, weight, stretch, style, &list);
    count = SLOT(list, 4, GETFN)(list);
    for (i = 0; i < count; i++) {
        void *got = NULL;
        SLOT(list, 5, ATFN)(list, i, &got);
        add_font(got);
        release(got);
    }
    release(list);
    flush();
}

static inline void name_of(void *family) {
    void *strings = NULL;
    SLOT(family, 6, OUTFN)(family, &strings);
    add_strings(strings);
    release(strings);
}

#endif
