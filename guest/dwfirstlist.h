/* 書体の集まりの初めての取り出しが最後のエラーを 0 にするかを、形式の作成と二つの取り出し方の順ごとに調べるゲストの共通の部分。 */
#ifndef SAKE_GUEST_DWFIRSTLIST_H
#define SAKE_GUEST_DWFIRSTLIST_H

#include "dwfirst.h"

typedef HRESULT(WINAPI *LISTEDFN)(void *self, void **collection, BOOL check);

static inline void listed(const char *name, void *from, BOOL check) {
    void *got = NULL;
    DWORD hr;
    SetLastError(MARK);
    hr = (DWORD)SLOT(from, 3, LISTEDFN)(from, &got, check);
    result(name, (HRESULT)hr);
    release(got);
}

#endif
