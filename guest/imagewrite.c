/*
 * comctl32 の ImageList_Write を問うゲスト。色の形・画像の数・背景色・重ねの指定の違う並びを流れへ書かせ、Write を呼ぶ順と
 * 大きさと中身を書く。Write が失敗する流れ、足りないバイト数を答える流れ、S_FALSE を返す流れの答えも書く。
 */
#include "imagelist.h"
#include "liststream.h"

IMPORT BOOL WINAPI ImageList_Write(HANDLE list, Stream *stream);
IMPORT HANDLE WINAPI ImageList_Read(Stream *stream);
IMPORT HANDLE WINAPI ImageList_LoadImageA(HINSTANCE instance, LPCSTR name, int cx, int grow, COLORREF mask, UINT type, UINT flags);
IMPORT BOOL WINAPI ImageList_SetOverlayImage(HANDLE list, int image, int number);

/* 何番目の Write から `answers` を返すか。 */
static DWORD from_call;
/* `from_call` の呼び出しだけが `answers` を返す。 */
static BOOL single;
static DWORD calls;
static LONG answers;
static DWORD short_by;

static LONG WINAPI w_write(Stream *self, const void *from, DWORD bytes, DWORD *done) {
    const BYTE *read = (const BYTE *)from;
    BOOL hit = single ? calls == from_call : calls >= from_call;
    DWORD i;
    (void)self;
    put("  write");
    value("call", calls);
    value("bytes", bytes);
    value("done", done != NULL);
    newline();
    for (i = 0; loud && i < bytes; i++) {
        char pair[3];
        DWORD high_half = read[i] >> 4;
        DWORD low_half = read[i] & 15u;
        pair[0] = (char)(high_half < 10 ? '0' + high_half : 'a' + (high_half - 10));
        pair[1] = (char)(low_half < 10 ? '0' + low_half : 'a' + (low_half - 10));
        pair[2] = 0;
        put(i % 32 == 0 ? "   " : "");
        put(pair);
        if (i % 32 == 31 || i + 1 == bytes) {
            newline();
        }
    }
    calls++;
    if (done != NULL) {
        *done = hit ? bytes - short_by : bytes;
    }
    return hit ? answers : 0;
}

static const StreamVtbl writing = {
    s_query, s_add_ref, s_release, s_read, w_write, s_seek, s_set_size, s_copy_to, s_commit, s_revert, s_lock, s_lock, s_stat, s_clone,
};
static Stream sink = {&writing};

static void written(const char *name, HANDLE list) {
    calls = 0;
    put(name);
    newline();
    SetLastError(MARK);
    answer(" written", (DWORD)ImageList_Write(list, &sink));
}

static HANDLE filled(UINT flags, int images, int initial) {
    HANDLE list = ImageList_Create(CX, CY, flags, initial, 2);
    HBITMAP image = colors(CX * images, CY, 0, 0);
    HBITMAP mask = (flags & ILC_MASK) != 0 ? checker(CX * images, CY) : NULL;
    value("list", list != NULL);
    value("add", (DWORD)ImageList_Add(list, image, mask));
    newline();
    DeleteObject(image);
    if (mask != NULL) {
        DeleteObject(mask);
    }
    return list;
}

void entry(void) {
    static const UINT depths[7] = {0x19u, 0x11u, 0x09u, 0x05u, 0xFFu, 0x01u, 0x18u};
    HANDLE list;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("imagewrite: start\r\n");
    open_screen();
    loud = TRUE;
    from_call = 0xFFFFFFFFu;
    written("plain", filled(0x20u, 3, 3));
    list = filled(0x21u, 3, 3);
    written("masked", list);
    ImageList_SetBkColor(list, 0x00405060u);
    ImageList_SetOverlayImage(list, 2, 1);
    ImageList_SetOverlayImage(list, 0, 4);
    written("colored.overlaid", list);
    ImageList_Remove(list, 0);
    written("removed", list);
    written("empty", ImageList_Create(CX, CY, 0x21u, 0, 1));
    written("rows", filled(0x21u, 7, 7));
    written("spare", filled(0x21u, 1, 9));
    for (i = 0; i < 7; i++) {
        value("flags", depths[i]);
        newline();
        /* 8 ビットの帯は、色表に無い色を足さずに空の並びを書く。 */
        written("depth", depths[i] == 0x09u ? ImageList_Create(CX, CY, depths[i], 2, 2) : filled(depths[i], 2, 2));
    }
    list = ImageList_Create(CX, CY, 0x20u, 2, 1);
    {
        HBITMAP image = colors(CX * 2, CY, 0, 2);
        ImageList_Add(list, image, NULL);
    }
    written("alpha", list);
    loud = FALSE;
    list = filled(0x21u, 2, 2);
    written("quiet", list);
    for (i = 0; i < 10; i++) {
        from_call = i;
        answers = (LONG)E_FAIL_;
        value("from", i);
        newline();
        written("fail", list);
    }
    from_call = 0;
    answers = 1;
    written("false", list);
    answers = 0;
    short_by = 1;
    written("short", list);
    from_call = 3;
    written("short.later", list);
    from_call = 0xFFFFFFFFu;
    written("no.list", NULL);
    single = TRUE;
    from_call = 0;
    answers = (LONG)E_FAIL_;
    written("fail.head.only", list);
    from_call = 3;
    written("fail.bits.only", list);
    single = FALSE;
    from_call = 0xFFFFFFFFu;
    for (i = 0; i < 3; i++) {
        static const DWORD kinds[3] = {0x10FFu, 0x0021u, 0x0020u};
        Head head = SMALL;
        head.flags = kinds[i];
        head.count = 2;
        head.max = 5;
        head.grow = 4;
        head.cx = 4;
        head.cy = 3;
        whole(&head, 32);
        at = 0;
        loud = FALSE;
        value("read.flags", kinds[i]);
        list = ImageList_Read(&stream);
        value("list", list != NULL);
        newline();
        loud = TRUE;
        written("read", list);
    }
    for (i = 0; i < 4; i++) {
        static const UINT ids[2] = {2, 7};
        HINSTANCE self = GetModuleHandleA(NULL);
        value("loaded", i);
        list = ImageList_LoadImageA(self, (LPCSTR)(DWORD)ids[i % 2], 4, 2, i < 2 ? CLR_DEFAULT : CLR_NONE, 0, i % 2 == 0 ? 0 : 0x2000u);
        value("list", list != NULL);
        newline();
        written("loaded", list);
    }
    put("imagewrite: end\r\n");
    ExitProcess(42);
}
