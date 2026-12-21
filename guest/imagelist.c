/*
 * comctl32 の画像の並び (ImageList_Read・ImageList_GetIconSize・ImageList_GetImageCount・ImageList_GetBkColor・
 * ImageList_GetImageInfo・ImageList_Destroy) を問うゲスト。Delphi の TImageList は資源の中の流れを
 * ImageList_Read で読む。
 *
 * ゲストが作った IStream を渡し、comctl32 が呼ぶ手続きと頼むバイト数と、読んだ後の並びの大きさ・数・背景色・
 * 画像の枠・ビットマップの形 (GetObjectA) を書く。流れの形は 28 バイトの見出し、色のビットマップ、
 * (ILC_MASK なら) 1 ビットのマスクのビットマップで、どちらも BITMAPFILEHEADER と BITMAPINFOHEADER が先に付く。
 * 途中で終わる流れと、見出しの目印・版・大きさの違う流れも渡す。
 */
#include "out.h"
#include "gdi.h"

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

typedef struct {
    HBITMAP image;
    HBITMAP mask;
    int unused1;
    int unused2;
    RECT rect;
} IMAGEINFO;

IMPORT int WINAPI GetDIBits(HDC dc, HBITMAP bitmap, UINT start, UINT lines, void *bits, void *info, UINT usage);
IMPORT HANDLE WINAPI ImageList_Read(Stream *stream);
IMPORT BOOL WINAPI ImageList_Destroy(HANDLE list);
IMPORT int WINAPI ImageList_GetImageCount(HANDLE list);
IMPORT COLORREF WINAPI ImageList_GetBkColor(HANDLE list);
IMPORT BOOL WINAPI ImageList_GetIconSize(HANDLE list, int *cx, int *cy);
IMPORT BOOL WINAPI ImageList_GetImageInfo(HANDLE list, int index, IMAGEINFO *info);

#define MARK 1234u
#define E_FAIL_ 0x80004005u
#define ILC_MASK 0x0001u
#define KEEP 0x7FFFFFFFu

static BYTE data[80000];
static DWORD size;
static DWORD at;
static BOOL loud;
/* 流れの終わりで S_OK と少ないバイト数を返すか、E_FAIL を返すか。 */
static LONG short_answer;
/* 画素の上の 8 ビット。 */
static BYTE high;
/* 流れの後ろに足すバイトの数。 */
static DWORD tail;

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

static void whole(const Head *head, DWORD bpp) {
    DWORD rows = (head->max + 3) / 4;
    put_head(head);
    put_bitmap(head->cx * 4, head->cy * rows, bpp);
    if (head->flags & ILC_MASK) {
        put_bitmap(head->cx * 4, head->cy * rows, 1);
    }
}

/* 画素を 32 ビットで GetDIBits で読み、行ごとの初めの三つの画素と全ての画素の要約を書く。 */
static void show_pixels(HBITMAP bitmap, LONG width, LONG height) {
    static BITMAPINFO256 info;
    static DWORD pixels[64 * 144];
    HDC dc = CreateCompatibleDC(NULL);
    LONG x;
    LONG y;
    int got;
    info.header.size = sizeof(BITMAPINFOHEADER);
    info.header.width = width;
    info.header.height = -height;
    info.header.planes = 1;
    info.header.bit_count = 32;
    info.header.compression = BI_RGB;
    got = GetDIBits(dc, bitmap, 0, (UINT)height, pixels, &info, DIB_RGB_COLORS);
    put_value("  lines", (DWORD)got);
    put("\r\n");
    for (y = 0; y < height; y++) {
        DWORD hash = 2166136261u;
        for (x = 0; x < width; x++) {
            hash = (hash ^ pixels[y * width + x]) * 16777619u;
        }
        put("  ");
        put_hex(pixels[y * width]);
        put(" ");
        put_hex(pixels[y * width + 1]);
        put(" ");
        put_hex(pixels[y * width + 2]);
        put_value(" hash", hash);
        put("\r\n");
    }
    DeleteDC(dc);
}

static void show_bitmap(const char *name, HBITMAP bitmap) {
    BITMAP shape;
    put(name);
    if (bitmap == NULL) {
        put("=none\r\n");
        return;
    }
    shape.width = 0;
    put_value(" object", (DWORD)GetObjectA(bitmap, sizeof(shape), &shape));
    put_value(" width", (DWORD)shape.width);
    put_value(" height", (DWORD)shape.height);
    put_value(" row", (DWORD)shape.width_bytes);
    put_value(" planes", shape.planes);
    put_value(" bpp", shape.bits_pixel);
    put_value(" bits", shape.bits != NULL);
    put("\r\n");
    show_pixels(bitmap, shape.width, shape.height);
}

static void show_info(HANDLE list, int index) {
    IMAGEINFO info;
    BOOL got;
    info.rect.left = info.rect.top = info.rect.right = info.rect.bottom = 77;
    info.image = info.mask = NULL;
    info.unused1 = info.unused2 = 77;
    SetLastError(MARK);
    got = ImageList_GetImageInfo(list, index, &info);
    put_value(" info index", (DWORD)index);
    put_value(" got", (DWORD)got);
    put_value(" error", GetLastError());
    put_value(" unused1", (DWORD)info.unused1);
    put_value(" unused2", (DWORD)info.unused2);
    put_value(" left", (DWORD)info.rect.left);
    put_value(" top", (DWORD)info.rect.top);
    put_value(" right", (DWORD)info.rect.right);
    put_value(" bottom", (DWORD)info.rect.bottom);
    put("\r\n");
    if (index == 0) {
        show_bitmap(" image", info.image);
        show_bitmap(" mask", info.mask);
    }
}

/* 作った流れを `bytes` バイトで切って読ませる。 */
static void read_list(const char *name, DWORD bytes, BOOL detail) {
    HANDLE list;
    int cx = 77;
    int cy = 77;
    BOOL got;
    DWORD i;
    if (bytes != KEEP) {
        size = bytes;
    }
    for (i = 0; i < tail; i++) {
        data[size++] = (BYTE)(0x11u * (i % 15 + 1));
    }
    at = 0;
    loud = detail;
    put(name);
    put_value(" size", size);
    put("\r\n");
    SetLastError(MARK);
    list = ImageList_Read(&stream);
    put_value(" list", list != NULL);
    put_value(" error", GetLastError());
    put_value(" at", at);
    put("\r\n");
    loud = FALSE;
    if (list == NULL) {
        return;
    }
    SetLastError(MARK);
    got = ImageList_GetIconSize(list, &cx, &cy);
    put_value(" size got", (DWORD)got);
    put_value(" cx", (DWORD)cx);
    put_value(" cy", (DWORD)cy);
    put_value(" error", GetLastError());
    put_value(" count", (DWORD)ImageList_GetImageCount(list));
    put_value(" background", ImageList_GetBkColor(list));
    put_value(" error", GetLastError());
    put("\r\n");
    if (detail) {
        show_info(list, 0);
        show_info(list, 5);
        show_info(list, ImageList_GetImageCount(list) - 1);
        show_info(list, ImageList_GetImageCount(list));
        show_info(list, -1);
    }
    SetLastError(MARK);
    got = ImageList_Destroy(list);
    put_value(" destroy", (DWORD)got);
    put_value(" error", GetLastError());
    put("\r\n");
}

static const Head SMALL = {0x4C49u, 0x0101u, 8, 9, 4, 12, 12, 0xFFFFFFFFu, 0x10FFu};
static const Head BIG = {0x4C49u, 0x0101u, 29, 34, 4, 16, 16, 0xFFFFFFFFu, 0x10FFu};

void entry(void) {
    Head head;
    DWORD full;
    DWORD i;
    int cx = 77;
    int cy = 77;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("imagelist: start\r\n");
    whole(&SMALL, 32);
    read_list("small", KEEP, TRUE);
    whole(&BIG, 32);
    read_list("big", KEEP, TRUE);
    /* 一度目と二度目で最後のエラーと呼び方が同じか。 */
    whole(&SMALL, 32);
    read_list("small.again", KEEP, FALSE);
    head = SMALL;
    head.background = 0x00112233u;
    whole(&head, 32);
    read_list("background", KEEP, FALSE);
    head = SMALL;
    head.flags = 0x0021u;
    whole(&head, 32);
    read_list("flags.color32_mask", KEEP, FALSE);
    head.flags = 0x0020u;
    whole(&head, 32);
    read_list("flags.color32", KEEP, FALSE);
    head = SMALL;
    head.magic = 0x4C48u;
    whole(&head, 32);
    read_list("magic", KEEP, TRUE);
    head = SMALL;
    head.version = 0x0102u;
    whole(&head, 32);
    read_list("version.0102", KEEP, TRUE);
    head.version = 0x0100u;
    whole(&head, 32);
    read_list("version.0100", KEEP, TRUE);
    head = SMALL;
    head.count = 0;
    whole(&head, 32);
    read_list("count.zero", KEEP, FALSE);
    whole(&SMALL, 32);
    data[28] = 'X';
    read_list("bitmap.magic", KEEP, TRUE);
    whole(&SMALL, 32);
    full = size;
    for (i = 0; i < 2; i++) {
        static const DWORD cuts[] = {0, 1, 27, 28, 29, 41, 42, 81, 82, 83, 6993, 6994, 7007, 7008, 7047, 7048, 7055, 7056, 7343};
        DWORD k;
        short_answer = i == 0 ? 1 : (LONG)E_FAIL_;
        put_value("short answer", (DWORD)short_answer);
        put("\r\n");
        for (k = 0; k < sizeof(cuts) / sizeof(cuts[0]); k++) {
            whole(&SMALL, 32);
            read_list("cut", cuts[k], FALSE);
        }
    }
    line("full", full);
    whole(&SMALL, 32);
    read_list("end.fail", KEEP, TRUE);
    short_answer = 1;
    whole(&SMALL, 32);
    read_list("end.false", KEEP, FALSE);
    short_answer = 0;
    for (tail = 1; tail <= 64; tail += tail == 1 ? 21 : 42) {
        whole(&SMALL, 32);
        read_list("tail", KEEP, TRUE);
    }
    tail = 0;
    high = 0x80;
    whole(&SMALL, 32);
    read_list("alpha", KEEP, TRUE);
    high = 0;
    whole(&SMALL, 24);
    read_list("bpp24", KEEP, TRUE);
    whole(&SMALL, 8);
    read_list("bpp8", KEEP, TRUE);
    head = SMALL;
    head.flags = 0x0021u;
    whole(&head, 32);
    read_list("flags.color32_mask.detail", KEEP, TRUE);
    head.flags = 0x0020u;
    whole(&head, 32);
    read_list("flags.color32.detail", KEEP, TRUE);
    head = SMALL;
    head.count = 10;
    whole(&head, 32);
    read_list("count.over", KEEP, TRUE);
    SetLastError(MARK);
    line("null.size", (DWORD)ImageList_GetIconSize(NULL, &cx, &cy));
    line("null.size.error", GetLastError());
    line("null.cx", (DWORD)cx);
    SetLastError(MARK);
    line("null.count", (DWORD)ImageList_GetImageCount(NULL));
    line("null.count.error", GetLastError());
    SetLastError(MARK);
    line("null.background", ImageList_GetBkColor(NULL));
    line("null.background.error", GetLastError());
    SetLastError(MARK);
    line("null.destroy", (DWORD)ImageList_Destroy(NULL));
    line("null.destroy.error", GetLastError());
    put("imagelist: end\r\n");
    ExitProcess(42);
}
