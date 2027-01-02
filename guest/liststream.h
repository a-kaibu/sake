/*
 * ImageList_Read へ渡す、ゲストが作った IStream と、その中身 (guest/imagelist.c・guest/deedmods.c)。
 *
 * 流れの形は 28 バイトの見出し、色のビットマップ、(ILC_MASK なら) 1 ビットのマスクのビットマップ。読む側が呼んだ、読むほかの手続きは
 * 出力に書き、読んだ所は loud のときだけ書く。
 */
#ifndef SAKE_GUEST_LISTSTREAM_H
#define SAKE_GUEST_LISTSTREAM_H

#include "out.h"

typedef unsigned char BYTE;

typedef struct Stream Stream;
typedef struct {
    LONG(WINAPI *query_interface)(Stream *self, const void *iid, void **object);
    DWORD(WINAPI *add_ref)(Stream *self);
    DWORD(WINAPI *release)(Stream *self);
    LONG(WINAPI *read)(Stream *self, void *to, DWORD bytes, DWORD *got);
    LONG(WINAPI *write)(Stream *self, const void *from, DWORD bytes, DWORD *put);
    LONG(WINAPI *seek)(Stream *self, DWORD low, DWORD high, DWORD origin, DWORD *position);
    LONG(WINAPI *set_size)(Stream *self, DWORD low, DWORD high);
    LONG(WINAPI *copy_to)(Stream *self, Stream *to, DWORD low, DWORD high, DWORD *read, DWORD *written);
    LONG(WINAPI *commit)(Stream *self, DWORD flags);
    LONG(WINAPI *revert)(Stream *self);
    LONG(WINAPI *lock)(Stream *self, DWORD low, DWORD high, DWORD low_size, DWORD high_size, DWORD kind);
    LONG(WINAPI *unlock)(Stream *self, DWORD low, DWORD high, DWORD low_size, DWORD high_size, DWORD kind);
    LONG(WINAPI *stat)(Stream *self, void *stat, DWORD flag);
    LONG(WINAPI *clone)(Stream *self, Stream **copy);
} StreamVtbl;
struct Stream {
    const StreamVtbl *vtbl;
};

#define E_FAIL_ 0x80004005u
#define ILC_MASK 0x0001u

static BYTE data[80000];
static DWORD size;
static DWORD at;
static BOOL loud;
/* 流れの終わりで S_OK と少ないバイト数を返すか、E_FAIL を返すか。 */
static LONG short_answer;
/* 画素の上の 8 ビット。 */
static BYTE high;

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static void other(const char *name) {
    put("  call ");
    put(name);
    put("\r\n");
}

static LONG WINAPI s_query(Stream *self, const void *iid, void **object) {
    (void)self;
    (void)iid;
    other("QueryInterface");
    *object = NULL;
    return (LONG)0x80004002u;
}
static DWORD WINAPI s_add_ref(Stream *self) {
    (void)self;
    other("AddRef");
    return 2;
}
static DWORD WINAPI s_release(Stream *self) {
    (void)self;
    other("Release");
    return 1;
}
static LONG WINAPI s_read(Stream *self, void *to, DWORD bytes, DWORD *got) {
    DWORD left = size - at;
    DWORD n = bytes < left ? bytes : left;
    DWORD i;
    (void)self;
    for (i = 0; i < n; i++) {
        ((BYTE *)to)[i] = data[at + i];
    }
    if (loud) {
        put_value("  read at", at);
        put_value(" bytes", bytes);
        put_value(" got", got != NULL);
        put("\r\n");
    }
    at += n;
    if (got != NULL) {
        *got = n;
    }
    return n == bytes ? 0 : short_answer;
}
static LONG WINAPI s_write(Stream *self, const void *from, DWORD bytes, DWORD *done) {
    (void)self;
    (void)from;
    (void)bytes;
    (void)done;
    other("Write");
    return (LONG)E_FAIL_;
}
static LONG WINAPI s_seek(Stream *self, DWORD low, DWORD high, DWORD origin, DWORD *position) {
    (void)self;
    put_value("  seek low", low);
    put_value(" high", high);
    put_value(" origin", origin);
    put_value(" position", position != NULL);
    put("\r\n");
    if (origin == 0) {
        at = low;
    } else if (origin == 1) {
        at += low;
    } else {
        at = size + low;
    }
    if (position != NULL) {
        position[0] = at;
        position[1] = 0;
    }
    return 0;
}
static LONG WINAPI s_set_size(Stream *self, DWORD low, DWORD high) {
    (void)self;
    (void)low;
    (void)high;
    other("SetSize");
    return (LONG)E_FAIL_;
}
static LONG WINAPI s_copy_to(Stream *self, Stream *to, DWORD low, DWORD high, DWORD *read, DWORD *written) {
    (void)self;
    (void)to;
    (void)low;
    (void)high;
    (void)read;
    (void)written;
    other("CopyTo");
    return (LONG)E_FAIL_;
}
static LONG WINAPI s_commit(Stream *self, DWORD flags) {
    (void)self;
    (void)flags;
    other("Commit");
    return (LONG)E_FAIL_;
}
static LONG WINAPI s_revert(Stream *self) {
    (void)self;
    other("Revert");
    return (LONG)E_FAIL_;
}
static LONG WINAPI s_lock(Stream *self, DWORD low, DWORD high, DWORD low_size, DWORD high_size, DWORD kind) {
    (void)self;
    (void)low;
    (void)high;
    (void)low_size;
    (void)high_size;
    (void)kind;
    other("LockRegion");
    return (LONG)E_FAIL_;
}
static LONG WINAPI s_stat(Stream *self, void *stat, DWORD flag) {
    (void)self;
    (void)stat;
    (void)flag;
    other("Stat");
    return (LONG)E_FAIL_;
}
static LONG WINAPI s_clone(Stream *self, Stream **copy) {
    (void)self;
    (void)copy;
    other("Clone");
    return (LONG)E_FAIL_;
}
static const StreamVtbl vtbl = {
    s_query, s_add_ref, s_release, s_read, s_write, s_seek, s_set_size, s_copy_to, s_commit, s_revert, s_lock, s_lock, s_stat, s_clone,
};
static Stream stream = {&vtbl};

static void w16(DWORD value) {
    data[size++] = (BYTE)value;
    data[size++] = (BYTE)(value >> 8);
}
static void w32(DWORD value) {
    w16(value & 0xFFFFu);
    w16(value >> 16);
}

/* 見出しの項目。 */
typedef struct {
    DWORD magic;
    DWORD version;
    DWORD count;
    DWORD max;
    DWORD grow;
    DWORD cx;
    DWORD cy;
    DWORD background;
    DWORD flags;
} Head;

static void put_head(const Head *head) {
    int i;
    size = 0;
    w16(head->magic);
    w16(head->version);
    w16(head->count);
    w16(head->max);
    w16(head->grow);
    w16(head->cx);
    w16(head->cy);
    w32(head->background);
    w16(head->flags);
    for (i = 0; i < 4; i++) {
        w16(0xFFFFu);
    }
}

/* 幅 4 枚分の帯のビットマップ。画素は位置で決まる値。 */
static void put_bitmap(DWORD width, DWORD height, DWORD bpp) {
    DWORD colors = bpp <= 8 ? 1u << bpp : 0;
    DWORD row = ((width * bpp + 31) / 32) * 4;
    DWORD i;
    w16(0x4D42u);
    w32(54 + colors * 4);
    w32(0);
    w32(54 + colors * 4);
    w32(40);
    w32(width);
    w32(height);
    w16(1);
    w16(bpp);
    w32(0);
    w32(row * height);
    w32(0);
    w32(0);
    w32(0);
    w32(0);
    for (i = 0; i < colors; i++) {
        w32(i * (0x00FFFFFFu / (colors - 1)));
    }
    for (i = 0; i < row * height; i++) {
        data[size++] = (bpp == 32 && (i & 3) == 3) ? high : (BYTE)(i * 7 + (i >> 5));
    }
}

static inline void whole(const Head *head, DWORD bpp) {
    DWORD rows = (head->max + 3) / 4;
    put_head(head);
    put_bitmap(head->cx * 4, head->cy * rows, bpp);
    if (head->flags & ILC_MASK) {
        put_bitmap(head->cx * 4, head->cy * rows, 1);
    }
}

static const Head SMALL = {0x4C49u, 0x0101u, 8, 9, 4, 12, 12, 0xFFFFFFFFu, 0x10FFu};

#endif
