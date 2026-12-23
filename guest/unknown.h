/* 参照の数を数え、呼ばれるたびに出力の一行へ跡を書く IUnknown。 */
#ifndef SAKE_GUEST_UNKNOWN_H
#define SAKE_GUEST_UNKNOWN_H

#include "row.h"

typedef struct Unknown {
    const void *const *table;
    char name;
    DWORD count;
} Unknown;

/* QueryInterface: 名前と `?`、IID の先頭の 4 バイトを書き、E_NOINTERFACE。 */
static long WINAPI unknown_query(Unknown *self, const DWORD *iid, void **object) {
    add(' ');
    add(self->name);
    add('?');
    add_number(iid[0]);
    *object = NULL;
    return (long)0x80004002u;
}

/* AddRef: 名前と `+` と新しい数を書く。 */
static DWORD WINAPI unknown_keep(Unknown *self) {
    self->count++;
    add(' ');
    add(self->name);
    add('+');
    add_number(self->count);
    return self->count;
}

/* Release: 名前と `-` と新しい数を書く。 */
static DWORD WINAPI unknown_release(Unknown *self) {
    self->count--;
    add(' ');
    add(self->name);
    add('-');
    add_number(self->count);
    return self->count;
}

static const void *const UNKNOWN[3] = {(const void *)unknown_query, (const void *)unknown_keep, (const void *)unknown_release};

#endif
