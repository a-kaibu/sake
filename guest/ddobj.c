/*
 * DirectDraw のクリッパとパレットの小さいスロット (QueryInterface・Initialize・
 * IsClipListChanged) の規則を測る。オブジェクトは v7 の本体で作る — インターフェイスに版は無い。
 *
 * 出力には、実行のたびに変わる値 (アドレス) を含めない。
 */
#include "out.h"
#include "ddraw.h"

static const GUID IID_IDirectDraw7 = {0x15e65ec0, 0x3b9c, 0x11d2, {0xb9, 0x2f, 0x00, 0x60, 0x97, 0x97, 0xea, 0x5b}};
static const GUID IID_CLIPPER = {0x6c14db85, 0xa733, 0x11ce, {0xa5, 0x21, 0x00, 0x20, 0xaf, 0x0b, 0xe5, 0x60}};
static const GUID IID_PALETTE = {0x6c14db84, 0xa733, 0x11ce, {0xa5, 0x21, 0x00, 0x20, 0xaf, 0x0b, 0xe5, 0x60}};
static const GUID IID_UNKNOWN = {0x00000000, 0x0000, 0x0000, {0xc0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46}};
static const GUID IID_BOGUS = {0xdeadbeef, 0x1234, 0x5678, {0x90, 0xab, 0xcd, 0xef, 0x01, 0x23, 0x45, 0x67}};

static void zero(void *bytes, DWORD len) {
    DWORD i;
    for (i = 0; i < len; i++) {
        ((BYTE *)bytes)[i] = 0;
    }
}

typedef struct {
    DWORD size;
    DWORD kind;
    DWORD count;
    DWORD bytes;
    DDRECT bound;
    DDRECT rects[2];
} RGN2;

void entry(void) {
    DD *dd = NULL;
    CLIPPER *clipper = NULL;
    PALETTE *palette = NULL;
    PALETTEENTRY entries[256];
    void *qi;
    BOOL changed;
    RGN2 rgn;
    DWORD i;

    out = GetStdHandle(STD_OUTPUT_HANDLE);
    if (DirectDrawCreateEx(NULL, (void **)&dd, &IID_IDirectDraw7, NULL) != DD_OK) {
        ExitProcess(1);
    }
    line("create", (DWORD)(dd != NULL));
    line("coop", (DWORD)dd->vtbl->set_cooperative_level(dd, NULL, 8));

    /* クリッパ */
    line("mkclip", (DWORD)dd->vtbl->create_clipper(dd, 0, &clipper, NULL));
    line("mkclip-out", (DWORD)(clipper != NULL));
    if (clipper != NULL) {
        qi = NULL;
        line("clip-qi-self", (DWORD)clipper->vtbl->query_interface(clipper, &IID_CLIPPER, &qi));
        line("clip-qi-same", (DWORD)(qi == clipper));
        if (qi != NULL) {
            ((CLIPPER *)qi)->vtbl->release(qi);
        }
        qi = NULL;
        line("clip-qi-bogus", (DWORD)clipper->vtbl->query_interface(clipper, &IID_BOGUS, &qi));
        line("clip-qi-bogus-out", (DWORD)(qi != NULL));
        if (qi != NULL) {
            ((CLIPPER *)qi)->vtbl->release(qi);
        }
        line("clip-qi-null", (DWORD)clipper->vtbl->query_interface(clipper, &IID_CLIPPER, NULL));
        qi = NULL;
        line("clip-qi-iunknown", (DWORD)clipper->vtbl->query_interface(clipper, &IID_UNKNOWN, &qi));
        line("clip-qi-iunknown-out", (DWORD)(qi != NULL));
        if (qi != NULL) {
            ((CLIPPER *)qi)->vtbl->release(qi);
        }
        line("clip-init-null", (DWORD)clipper->vtbl->initialize(clipper, NULL, 0));
        line("clip-init-dd", (DWORD)clipper->vtbl->initialize(clipper, dd, 0));
        changed = 0xdead;
        line("clip-changed0", (DWORD)clipper->vtbl->is_clip_list_changed(clipper, &changed));
        line("clip-changed0-val", (DWORD)changed);
        /* リストを決めた後で変わるか */
        zero(&rgn, sizeof rgn);
        rgn.size = 0x20;
        rgn.count = 1;
        rgn.bytes = 16;
        rgn.rects[0].left = 0;
        rgn.rects[0].top = 0;
        rgn.rects[0].right = 4;
        rgn.rects[0].bottom = 4;
        line("clip-setlist", (DWORD)clipper->vtbl->set_clip_list(clipper, NULL, 0));
        changed = 0xdead;
        line("clip-changed1", (DWORD)clipper->vtbl->is_clip_list_changed(clipper, &changed));
        line("clip-changed1-val", (DWORD)changed);
        line("clip-changed-null", (DWORD)clipper->vtbl->is_clip_list_changed(clipper, NULL));
        line("clip-rel", clipper->vtbl->release(clipper));
    }

    /* パレット — 4 ビット (16 エントリ) */
    for (i = 0; i < 256; i++) {
        entries[i].red = (BYTE)(i * 16);
        entries[i].green = (BYTE)i;
        entries[i].blue = 0;
        entries[i].flags = 0;
    }
    line("mkpal", (DWORD)dd->vtbl->create_palette(dd, 1, entries, &palette, NULL));
    line("mkpal-out", (DWORD)(palette != NULL));
    if (palette != NULL) {
        qi = NULL;
        line("pal-qi-self", (DWORD)palette->vtbl->query_interface(palette, &IID_PALETTE, &qi));
        line("pal-qi-same", (DWORD)(qi == palette));
        if (qi != NULL) {
            ((PALETTE *)qi)->vtbl->release(qi);
        }
        qi = NULL;
        line("pal-qi-bogus", (DWORD)palette->vtbl->query_interface(palette, &IID_BOGUS, &qi));
        line("pal-qi-bogus-out", (DWORD)(qi != NULL));
        if (qi != NULL) {
            ((PALETTE *)qi)->vtbl->release(qi);
        }
        /* pal-qi-null: 正しい IID に NULL の出力先だと実機でクラッシュ — 測定不能 */
        qi = NULL;
        line("pal-qi-iunknown", (DWORD)palette->vtbl->query_interface(palette, &IID_UNKNOWN, &qi));
        line("pal-qi-iunknown-out", (DWORD)(qi != NULL));
        if (qi != NULL) {
            ((PALETTE *)qi)->vtbl->release(qi);
        }
        line("pal-init-null", (DWORD)palette->vtbl->initialize(palette, NULL, 0, NULL));
        line("pal-rel", palette->vtbl->release(palette));
    }

    line("rel", dd->vtbl->release(dd));
    ExitProcess(42);
    for (i = 0; i < 1; i++) {
        break;
    }
}
