/* 書体の実体のファイルの道筋を読む、DirectWrite のゲストの共通の部分。 */
#ifndef SAKE_GUEST_DWPATH_H
#define SAKE_GUEST_DWPATH_H

#include "dwfonts.h"

/* 書体 `font` のファイルの道筋を text に読む。 */
static void read_path(void *face) {
    void *file = NULL;
    void *loader = NULL;
    void *local = NULL;
    const void *key = NULL;
    DWORD one = 1, size = 0;
    text[0] = 0;
    if (SLOT(face, 4, FILESFN)(face, &one, &file) != 0) {
        return;
    }
    SLOT(file, 3, KEYFN)(file, &key, &size);
    SLOT(file, 4, OUTFN)(file, &loader);
    if (SLOT(loader, 0, QIFN)(loader, &IID_LOCAL_LOADER, &local) == 0) {
        SLOT(local, 5, PATHFN)(local, key, size, text, COUNT(text));
        release(local);
    }
    release(loader);
    release(file);
}

static inline const WCHAR *file_name(void) {
    const WCHAR *name = text;
    DWORD i;
    for (i = 0; text[i] != 0; i++) {
        if (text[i] == '\\') {
            name = &text[i + 1];
        }
    }
    return name;
}

/* 家族の初めの書体が、機械のフォント (C:\WINDOWS\FONTS) でなく利用者が自分で入れたフォントか。利用者のフォントは機械の
 * 一部でないので、数えず、書かない。 */
static inline BOOL own_font(void *family) {
    static const WCHAR USERS[] = {'C', ':', '\\', 'U', 'S', 'E', 'R', 'S', '\\', 0};
    void *font = NULL;
    void *face = NULL;
    DWORD i;
    SLOT(family, 5, ATFN)(family, 0, &font);
    if (SLOT(font, 13, OUTFN)(font, &face) != 0) {
        release(font);
        return 0;
    }
    read_path(face);
    release(face);
    release(font);
    for (i = 0; USERS[i] != 0; i++) {
        WCHAR c = text[i];
        if (c >= 'a' && c <= 'z') {
            c = (WCHAR)(c - 'a' + 'A');
        }
        if (c != USERS[i]) {
            return 0;
        }
    }
    return 1;
}

/* 集まり `from` の、機械のフォントの家族の数。 */
static inline DWORD machine_families(void *from) {
    DWORD families = SLOT(from, 3, GETFN)(from), i, shown = 0;
    for (i = 0; i < families; i++) {
        void *family = NULL;
        SLOT(from, 4, ATFN)(from, i, &family);
        shown += own_font(family) ? 0u : 1u;
        release(family);
    }
    return shown;
}

#endif
