/*
 * DirectDraw 7 の残りの小さいスロット: Initialize・Compact・DuplicateSurface・
 * EvaluateMode/StartModeTest・面の Initialize/SetSurfaceDesc/BltBatch/オーバレイ系の規則を測る。
 * モードの試験やオーバレイの実働は危ないので、検証の経路と無い機能への返答を中心に。
 */
#include "out.h"
#include "ddraw.h"

static const GUID IID_DD7 = {0x15e65ec0, 0x3b9c, 0x11d2, {0xb9, 0x2f, 0x00, 0x60, 0x97, 0x97, 0xea, 0x5b}};

typedef HRESULT(WINAPI *CREATEEX)(GUID *, void **, const GUID *, void *);

static void zero_bytes(void *bytes, DWORD len) {
    DWORD i;
    for (i = 0; i < len; i++) ((BYTE *)bytes)[i] = 0;
}

static DWORD CALLBACK zordercb(SURFACE *s, DWORD flags, void *context) {
    (void)s;
    (void)flags;
    (void)context;
    return 1;
}

void entry(void) {
    DD *dd7;
    SURFACE *surf;
    SURFACE *copy;
    DDSURFACEDESC2 d;
    HRESULT hr;
    LONG x;
    LONG y;
    DWORD timeout;
    void *bogus;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    dd7 = NULL;
    hr = DirectDrawCreateEx(NULL, (void **)&dd7, &IID_DD7, NULL);
    line("createex", (DWORD)hr);
    line("coop", (DWORD)dd7->vtbl->set_cooperative_level(dd7, NULL, 8));

    /* オフスクリーン面を一枚 */
    zero_bytes(&d, sizeof d);
    d.size = sizeof d;
    d.flags = 0x7;
    d.width = 32;
    d.height = 32;
    d.caps.caps = 0x40;
    surf = NULL;
    line("surf", (DWORD)dd7->vtbl->create_surface(dd7, &d, &surf, NULL));

    /* Initialize — 一度作ったオブジェクトに */
    bogus = (void *)0xdead0000;
    line("init-null", (DWORD)dd7->vtbl->initialize(dd7, NULL));
    line("init-guid", (DWORD)dd7->vtbl->initialize(dd7, (GUID *)&IID_DD7));
    line("init-bogus", (DWORD)dd7->vtbl->initialize(dd7, bogus));

    /* Compact */
    line("compact", (DWORD)dd7->vtbl->compact(dd7));

    /* DuplicateSurface */
    copy = NULL;
    line("dup-valid", (DWORD)dd7->vtbl->duplicate_surface(dd7, surf, &copy));
    put("dup-out=");
    put_hex((DWORD)copy != 0);
    put("\r\n");
    line("dup-null", (DWORD)dd7->vtbl->duplicate_surface(dd7, surf, NULL));
    line("dup-nulls", (DWORD)dd7->vtbl->duplicate_surface(dd7, NULL, &copy));

    /* StartModeTest — 危ないので数 0 と検証の経路だけ */
    line("smt-null", (DWORD)dd7->vtbl->start_mode_test(dd7, NULL, 0, 0));
    line("smt-flag", (DWORD)dd7->vtbl->start_mode_test(dd7, NULL, 0, 0xdead));

    /* EvaluateMode */
    timeout = 0xdeadbeef;
    line("em0", (DWORD)dd7->vtbl->evaluate_mode(dd7, 0, &timeout));
    put("em0-t=");
    put_hex(timeout);
    put("\r\n");
    timeout = 0xdeadbeef;
    line("em1", (DWORD)dd7->vtbl->evaluate_mode(dd7, 1, &timeout));
    put("em1-t=");
    put_hex(timeout);
    put("\r\n");
    line("em-null", (DWORD)dd7->vtbl->evaluate_mode(dd7, 0, NULL));
    line("em-flag", (DWORD)dd7->vtbl->evaluate_mode(dd7, 2, &timeout));

    /* 面の Initialize */
    line("sinit-null", (DWORD)surf->vtbl->initialize(surf, NULL, NULL));
    line("sinit-dd", (DWORD)surf->vtbl->initialize(surf, dd7, &d));

    /* SetSurfaceDesc */
    line("ssd-null", (DWORD)((HRESULT(WINAPI *)(SURFACE *, void *, DWORD))((void **)surf->vtbl)[39])(surf, NULL, 0));
    line("ssd-flag", (DWORD)((HRESULT(WINAPI *)(SURFACE *, void *, DWORD))((void **)surf->vtbl)[39])(surf, &d, 1));

    /* BltBatch */
    line("bb-null0", (DWORD)surf->vtbl->blt_batch(surf, NULL, 0, 0));
    line("bb-flag", (DWORD)surf->vtbl->blt_batch(surf, NULL, 0, 1));

    /* オーバレイでない面へのオーバレイ系 */
    line("aodr", (DWORD)surf->vtbl->add_overlay_dirty_rect(surf, NULL));
    x = 0xdead;
    y = 0xbeef;
    line("gop", (DWORD)surf->vtbl->get_overlay_position(surf, &x, &y));
    put("gop-xy=");
    put_hex((DWORD)x);
    put(",");
    put_hex((DWORD)y);
    put("\r\n");
    line("sop", (DWORD)surf->vtbl->set_overlay_position(surf, 3, 4));
    line("eoz-null", (DWORD)surf->vtbl->enum_overlay_z_orders(surf, 0, NULL, NULL));
    line("eoz-cb", (DWORD)surf->vtbl->enum_overlay_z_orders(surf, 0, NULL, zordercb));
    line("eoz-flag", (DWORD)surf->vtbl->enum_overlay_z_orders(surf, 4, NULL, zordercb));
    line("uo-null", (DWORD)((HRESULT(WINAPI *)(SURFACE *, void *, void *, void *, DWORD, void *))((void **)surf->vtbl)[33])(surf, NULL, NULL, NULL, 0, NULL));
    line("uod", (DWORD)((HRESULT(WINAPI *)(SURFACE *, DWORD))((void **)surf->vtbl)[34])(surf, 0));
    line("uod-flag", (DWORD)((HRESULT(WINAPI *)(SURFACE *, DWORD))((void **)surf->vtbl)[34])(surf, 2));
    line("uoz", (DWORD)((HRESULT(WINAPI *)(SURFACE *, DWORD, void *))((void **)surf->vtbl)[35])(surf, 0, NULL));
    line("uoz-null", (DWORD)((HRESULT(WINAPI *)(SURFACE *, DWORD, void *))((void **)surf->vtbl)[35])(surf, 4, NULL));

    /* 複製の寿命: 元の面を先に手放すと実機では複製の Lock でプロセスが
       落ちる (2025-12 測定 — rel-first=0 の次で停止)。ゲームはこの道を
       使えないので、プローブはクラッシュする列を載せない。 */
    if (copy != NULL) {
        line("copy-rel", (DWORD)copy->vtbl->release(copy));
    }
    line("rel", (DWORD)surf->vtbl->release(surf));
    ExitProcess(42);
}
