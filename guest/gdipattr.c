/*
 * GDI+ の画像の色の調整 (GpImageAttributes) の 6 個の関数と GdipAlloc・GdipFree の答え。
 *
 * 作る・写す・消すの引数の確かめ、色の行列・色の抜き・塗り方の指定の確かめ、確保したブロックの番地の揃いを書く。x64 でも同じ源を使う。
 */
#include "gdiplus.h"

IMPORT DWORD WINAPI GdipCreateImageAttributes(GPOBJ *made);
IMPORT DWORD WINAPI GdipCloneImageAttributes(GPOBJ attributes, GPOBJ *made);
IMPORT DWORD WINAPI GdipDisposeImageAttributes(GPOBJ attributes);
IMPORT DWORD WINAPI GdipSetImageAttributesColorMatrix(GPOBJ attributes, int type, BOOL enable, const REAL *color, const REAL *gray, int flags);
IMPORT DWORD WINAPI GdipSetImageAttributesColorKeys(GPOBJ attributes, int type, BOOL enable, DWORD low, DWORD high);
IMPORT DWORD WINAPI GdipSetImageAttributesWrapMode(GPOBJ attributes, int mode, DWORD color, BOOL clamp);
IMPORT void *WINAPI GdipAlloc(__SIZE_TYPE__ size);
IMPORT void WINAPI GdipFree(void *block);

static const REAL IDENTITY5[25] = {
    ONE, 0, 0, 0, 0, 0, ONE, 0, 0, 0, 0, 0, ONE, 0, 0, 0, 0, 0, ONE, 0, 0, 0, 0, 0, ONE,
};

static void matrices(GPOBJ attributes) {
    static const int TYPES[5] = {0, 4, 5, -1, 2};
    static const int FLAGS[5] = {0, 1, 2, 3, -1};
    int type;
    int flags;
    for (type = 0; type < 5; type++) {
        for (flags = 0; flags < 5; flags++) {
            say("matrix ");
            say_hex((DWORD)TYPES[type]);
            say(" ");
            say_hex((DWORD)FLAGS[flags]);
            say("=");
            say_status(GdipSetImageAttributesColorMatrix(attributes, TYPES[type], TRUE, IDENTITY5, IDENTITY5, FLAGS[flags]));
            say(" ");
            say_status(GdipSetImageAttributesColorMatrix(attributes, TYPES[type], TRUE, IDENTITY5, NULL, FLAGS[flags]));
            say(" ");
            say_status(GdipSetImageAttributesColorMatrix(attributes, TYPES[type], TRUE, NULL, IDENTITY5, FLAGS[flags]));
            say(" ");
            say_status(GdipSetImageAttributesColorMatrix(attributes, TYPES[type], FALSE, NULL, NULL, FLAGS[flags]));
            end_line();
        }
    }
    refused("matrix.null", GdipSetImageAttributesColorMatrix(NULL, 0, TRUE, IDENTITY5, NULL, 0));
}

static void keys(GPOBJ attributes) {
    static const DWORD COLORS[6][2] = {{0, 0}, {0x00102030, 0x00405060}, {0x00405060, 0x00102030}, {0xff000000, 0x00ffffff}, {0x00ff0000, 0x0000ffff}, {0xffffffff, 0xffffffff}};
    static const int TYPES[4] = {0, 4, 5, -1};
    DWORD pair;
    DWORD type;
    for (type = 0; type < 4; type++) {
        for (pair = 0; pair < 6; pair++) {
            say("key ");
            say_hex((DWORD)TYPES[type]);
            say(" ");
            say_hex(pair);
            say("=");
            say_status(GdipSetImageAttributesColorKeys(attributes, TYPES[type], TRUE, COLORS[pair][0], COLORS[pair][1]));
            say(" ");
            say_status(GdipSetImageAttributesColorKeys(attributes, TYPES[type], FALSE, COLORS[pair][0], COLORS[pair][1]));
            end_line();
        }
    }
    refused("key.null", GdipSetImageAttributesColorKeys(NULL, 0, TRUE, 0, 0));
}

static void wraps(GPOBJ attributes) {
    static const int MODES[6] = {0, 1, 4, 5, 100, -1};
    DWORD i;
    for (i = 0; i < 6; i++) {
        say("wrap ");
        say_hex((DWORD)MODES[i]);
        say("=");
        say_status(GdipSetImageAttributesWrapMode(attributes, MODES[i], 0xff112233, FALSE));
        end_line();
    }
    refused("wrap.null", GdipSetImageAttributesWrapMode(NULL, 0, 0, FALSE));
}

static void blocks(void) {
    static const DWORD SIZES[6] = {0, 1, 7, 100, 4096, 0x100000};
    DWORD i;
    for (i = 0; i < 6; i++) {
        void *block = GdipAlloc(SIZES[i]);
        say("alloc ");
        say_hex(SIZES[i]);
        say("=");
        say_status(block != NULL);
        say(" ");
        say_hex((DWORD)((__UINTPTR_TYPE__)block & 7u));
        end_line();
        GdipFree(block);
        refused("free", 0);
    }
    GdipFree(NULL);
    refused("free.null", 0);
}

static void made(const char *when) {
    GPOBJ got = (GPOBJ)UNSET;
    say(when);
    end_line();
    refused("create", GdipCreateImageAttributes(&got));
    refused("create.null", GdipCreateImageAttributes(NULL));
    refused("got.untouched", got == (GPOBJ)UNSET);
    refused("alloc.stopped", GdipAlloc(16) == NULL);
}

void entry(void) {
    __UINTPTR_TYPE__ token;
    GPOBJ attributes = NULL;
    GPOBJ copy = (GPOBJ)UNSET;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    say("gdipattr: start\r\n");
    SetLastError(MARK);
    made("before_startup");
    token = gp_start();
    refused("create", GdipCreateImageAttributes(&attributes));
    refused("create.null", GdipCreateImageAttributes(NULL));
    refused("clone.null", GdipCloneImageAttributes(NULL, &copy));
    refused("clone.null_out", GdipCloneImageAttributes(attributes, NULL));
    refused("clone.untouched", copy == (GPOBJ)UNSET);
    refused("clone", GdipCloneImageAttributes(attributes, &copy));
    refused("clone.other", copy != attributes);
    matrices(copy);
    keys(attributes);
    wraps(copy);
    blocks();
    refused("dispose.null", GdipDisposeImageAttributes(NULL));
    refused("dispose", GdipDisposeImageAttributes(copy));
    refused("dispose", GdipDisposeImageAttributes(attributes));
    GdiplusShutdown(token);
    SetLastError(MARK);
    made("after_shutdown");
    say("gdipattr: end\r\n");
    gp_flush();
    ExitProcess(42);
}
