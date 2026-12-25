/*
 * 画像の並びへ同じ大きさのアイコンを足し、置き換える関数 (ImageList_ReplaceIcon) を問うゲスト。
 *
 * - `list.<印>`: 画像 3 枚の並びの、終わりに足す (-1)・置き換える・外の番号・-2。
 * - `fresh.<印>`: 画像の無い並びへ初めに足すときの最後のエラーと、帯を伸ばすところ。
 * - `back`: 背景の色のある並び。
 * - `mono`: 色の面の無いアイコンとカーソル。
 * - `none`: NULL の並び・NULL のアイコン・消したアイコン。
 */
#include "imagelist.h"

typedef struct {
    BOOL icon;
    DWORD x;
    DWORD y;
    HBITMAP mask;
    HBITMAP color;
} ICONINFO;

IMPORT int WINAPI ImageList_ReplaceIcon(HANDLE list, int index, HICON icon);
IMPORT HICON WINAPI CreateIconIndirect(ICONINFO *info);
IMPORT BOOL WINAPI DestroyIcon(HICON icon);

static HICON icon_of(BOOL icon, int alpha, BOOL colored) {
    ICONINFO info;
    HICON made;
    info.icon = icon;
    info.x = info.y = 0;
    info.mask = checker(CX, colored ? CY : CY * 2);
    info.color = colored ? colors(CX, CY, 6, alpha) : NULL;
    made = CreateIconIndirect(&info);
    DeleteObject(info.mask);
    if (colored) {
        DeleteObject(info.color);
    }
    return made;
}

static void whole(HANDLE list) {
    IMAGEINFO info;
    put(" ");
    value("count", (DWORD)ImageList_GetImageCount(list));
    newline();
    if (ImageList_GetImageInfo(list, 0, &info)) {
        show_strip("  image", info.image, TRUE);
        show_strip("  mask", info.mask, TRUE);
    }
}

/* 16 色の並びは上の 8 ビットのあるアイコンにディザをかけるので、色の面に上の 8 ビットの無いアイコンを使う。 */
static HICON pick(UINT flags, HICON alpha, HICON plain) {
    return flags == 0x5u || flags == 0x1u ? plain : alpha;
}

static void replace(const char *name, HANDLE list, int index, HICON icon) {
    put(name);
    value("index", (DWORD)index);
    SetLastError(MARK);
    answer("", (DWORD)ImageList_ReplaceIcon(list, index, icon));
}

void entry(void) {
    static const UINT FLAGS[] = {0x21u, 0x20u, 0xFFu, 0xFEu, 0x19u, 0x11u, 0x5u, 0x1u};
    HICON plain;
    HICON opaque;
    HICON mixed;
    HICON cursor;
    HICON mono;
    HICON gone;
    HANDLE list;
    DWORD i;
    int j;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("iconlist: start\r\n");
    plain = icon_of(TRUE, 0, TRUE);
    opaque = icon_of(TRUE, 1, TRUE);
    mixed = icon_of(TRUE, 2, TRUE);
    cursor = icon_of(FALSE, 1, TRUE);
    mono = icon_of(TRUE, 0, FALSE);
    gone = icon_of(TRUE, 0, TRUE);
    DestroyIcon(gone);
    for (i = 0; i < sizeof(FLAGS) / sizeof(FLAGS[0]); i++) {
        put("list");
        value("flags", FLAGS[i]);
        newline();
        list = made(FLAGS[i], CX, 1);
        replace(" plain", list, -1, plain);
        whole(list);
        replace(" opaque", list, 0, pick(FLAGS[i], opaque, plain));
        whole(list);
        replace(" mixed", list, 2, pick(FLAGS[i], mixed, plain));
        whole(list);
        replace(" last", list, 3, pick(FLAGS[i], opaque, plain));
        replace(" beyond", list, 4, pick(FLAGS[i], opaque, plain));
        replace(" far", list, -2, pick(FLAGS[i], opaque, plain));
        whole(list);
        ImageList_Destroy(list);
        put("fresh");
        value("flags", FLAGS[i]);
        newline();
        list = ImageList_Create(CX, CY, FLAGS[i], 1, 1);
        replace(" zero", list, 0, plain);
        for (j = 0; j < 7; j++) {
            replace(" add", list, -1, j % 2 != 0 ? pick(FLAGS[i], opaque, plain) : plain);
        }
        whole(list);
        ImageList_Destroy(list);
        put("back");
        value("flags", FLAGS[i]);
        newline();
        list = made(FLAGS[i], CX, 1);
        ImageList_SetBkColor(list, CLR_BACK);
        replace(" plain", list, -1, plain);
        replace(" opaque", list, 0, pick(FLAGS[i], opaque, plain));
        whole(list);
        replace(" mono", list, 1, mono);
        replace(" cursor", list, 2, pick(FLAGS[i], cursor, plain));
        whole(list);
        ImageList_SetBkColor(list, CLR_NONE);
        whole(list);
        ImageList_Destroy(list);
        put("mono");
        value("flags", FLAGS[i]);
        newline();
        list = made(FLAGS[i], CX, 1);
        replace(" mono", list, 1, mono);
        whole(list);
        ImageList_Destroy(list);
    }
    put("none\r\n");
    list = made(0x21u, CX, 1);
    replace(" nolist", NULL, -1, plain);
    replace(" nolist", NULL, 0, NULL);
    replace(" noicon", list, -1, NULL);
    replace(" noicon", list, 0, NULL);
    replace(" noicon", list, 9, NULL);
    replace(" gone", list, -1, gone);
    replace(" gone", list, 0, gone);
    replace(" gone", list, 9, gone);
    whole(list);
    ImageList_Destroy(list);
    put("iconlist: end\r\n");
    ExitProcess(42);
}
