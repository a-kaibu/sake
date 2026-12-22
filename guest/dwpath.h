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

static const WCHAR *file_name(void) {
    const WCHAR *name = text;
    DWORD i;
    for (i = 0; text[i] != 0; i++) {
        if (text[i] == '\\') {
            name = &text[i + 1];
        }
    }
    return name;
}

#endif
