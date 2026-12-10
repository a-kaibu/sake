/*
 * Direct3D の版の行列を測る: v7 の DirectDraw に IDirect3D・2・3・7 を問い合わせると
 * 何が通り、返ったオブジェクトは版をまたいでどう振る舞い、
 * CreateDevice はどの IID で何を返すか。
 *
 * 出力には、実行のたびに変わる値 (アドレス) を含めない。
 */
#include "out.h"
#include "ddraw.h"

static const GUID IID_DD7 = {0x15e65ec0, 0x3b9c, 0x11d2, {0xb9, 0x2f, 0x00, 0x60, 0x97, 0x97, 0xea, 0x5b}};
static const GUID IID_D3D1 = {0x3bba0080, 0x2421, 0x11cf, {0xa3, 0x1a, 0x00, 0xaa, 0x00, 0xb9, 0x33, 0x56}};
static const GUID IID_D3D2 = {0x6aae1ec1, 0x662a, 0x11d0, {0x88, 0x9d, 0x00, 0xaa, 0x00, 0xbb, 0xb7, 0x6a}};
static const GUID IID_D3D3 = {0xbb223240, 0xe72b, 0x11d0, {0xa9, 0xb4, 0x00, 0xaa, 0x00, 0xc0, 0x99, 0x3e}};
static const GUID IID_D3D7 = {0xf5049e77, 0x4861, 0x11d2, {0xa4, 0x07, 0x00, 0xa0, 0xc9, 0x06, 0x29, 0xa8}};
static const GUID IID_BOGUS = {0xdeadbeef, 0x1234, 0x5678, {0x90, 0xab, 0xcd, 0xef, 0x01, 0x23, 0x45, 0x67}};
/* 装置の IID */
static const GUID IID_HAL = {0x84e63de0, 0x46aa, 0x11cf, {0x81, 0x6f, 0x00, 0x00, 0xc0, 0x20, 0x15, 0x6e}};
static const GUID IID_RGB = {0xa4665c60, 0x2673, 0x11cf, {0xa3, 0x1a, 0x00, 0xaa, 0x00, 0xb9, 0x33, 0x56}};

typedef HRESULT(WINAPI *QIFN)(void *self, const void *iid, void **out);
typedef DWORD(WINAPI *RELF)(void *self);

static void zero(void *bytes, DWORD len) {
    DWORD i;
    for (i = 0; i < len; i++) {
        ((BYTE *)bytes)[i] = 0;
    }
}

static void poke32(void *bytes, DWORD at, DWORD value) {
    DWORD *p = (DWORD *)((BYTE *)bytes + at);
    *p = value;
}

/* QueryInterface の行を書く。戻りは新しい参照 (無ければ NULL)。 */
static void *qi_row(void *obj, const char *name, const GUID *iid) {
    void **vt = *(void ***)obj;
    void *outp = NULL;
    HRESULT hr = ((QIFN)vt[0])(obj, iid, &outp);
    put(name);
    put("=");
    put_hex((DWORD)hr);
    put(",out");
    put_hex((DWORD)(outp != NULL));
    put("\r\n");
    return outp;
}

void entry(void) {
    void *dd7 = NULL;
    void *d3d1;
    void *d3d2;
    void *d3d3;
    void *d3d7;
    void *qi;
    HRESULT hr;

    out = GetStdHandle(STD_OUTPUT_HANDLE);

    hr = DirectDrawCreateEx(NULL, &dd7, &IID_DD7, NULL);
    line("ex-dd7", (DWORD)hr);
    if (dd7 == NULL) {
        ExitProcess(43);
    }

    /* 版の行列 — v7 の本体に各版を問い合わせる */
    d3d1 = qi_row(dd7, "qi-d3d1", &IID_D3D1);
    d3d2 = qi_row(dd7, "qi-d3d2", &IID_D3D2);
    d3d3 = qi_row(dd7, "qi-d3d3", &IID_D3D3);
    d3d7 = qi_row(dd7, "qi-d3d7", &IID_D3D7);
    qi = qi_row(dd7, "qi-bogus", &IID_BOGUS);
    if (qi != NULL) {
        ((RELF)(*(void ***)qi)[2])(qi);
    }

    /* v3 のオブジェクトの振る舞い */
    if (d3d3 != NULL) {
        void **vt = *(void ***)d3d3;
        qi = qi_row(d3d3, "d3d3-qi-d3d7", &IID_D3D7);
        if (qi != NULL) {
            ((RELF)(*(void ***)qi)[2])(qi);
        }
        qi = qi_row(d3d3, "d3d3-qi-d3d3", &IID_D3D3);
        line("d3d3-same", (DWORD)(qi == d3d3));
        if (qi != NULL) {
            ((RELF)(*(void ***)qi)[2])(qi);
        }
        qi = qi_row(d3d3, "d3d3-qi-d3d2", &IID_D3D2);
        if (qi != NULL) {
            ((RELF)(*(void ***)qi)[2])(qi);
        }
        qi = qi_row(d3d3, "d3d3-qi-bogus", &IID_BOGUS);
        if (qi != NULL) {
            ((RELF)(*(void ***)qi)[2])(qi);
        }

        /* CreateDevice — v3 は slot 8 (index)。まず面が要る */
        {
            void *surf = NULL;
            void *dev = NULL;
            void **dvt = *(void ***)dd7;
            BYTE desc[0x80];
            zero(desc, sizeof desc);
            poke32(desc, 0, 0x7c);
            poke32(desc, 4, 0x1007);
            poke32(desc, 8, 64);
            poke32(desc, 12, 64);
            poke32(desc, 0x68, 0x40 | 0x2000); /* OFFSCREENPLAIN|3DDEVICE 風 */
            poke32(desc, 0x48, 0x20);
            poke32(desc, 0x4c, 0x40);
            poke32(desc, 0x54, 32);
            poke32(desc, 0x58, 0x00ff0000u);
            poke32(desc, 0x5c, 0x0000ff00u);
            poke32(desc, 0x60, 0x000000ffu);
            /* 協調レベル */
            line("coop", (DWORD)((HRESULT(WINAPI *)(void *, DWORD, DWORD))dvt[20])(dd7, 0, 8));
            hr = ((HRESULT(WINAPI *)(void *, DWORD, void **, void *))dvt[6])(dd7, (DWORD)desc, &surf, NULL);
            line("mksurf", (DWORD)hr);
            if (surf != NULL) {
                /* v3 の CreateDevice(self, iid, surface, out) — 4引数 */
                hr = ((HRESULT(WINAPI *)(void *, void *, void *, void **))vt[8])(d3d3, (void *)&IID_HAL, surf, &dev);
                line("mkdev-hal", (DWORD)hr);
                line("mkdev-hal-out", (DWORD)(dev != NULL));
                if (dev != NULL) {
                    ((RELF)(*(void ***)dev)[2])(dev);
                }
                dev = NULL;
                hr = ((HRESULT(WINAPI *)(void *, void *, void *, void **))vt[8])(d3d3, (void *)&IID_RGB, surf, &dev);
                line("mkdev-rgb", (DWORD)hr);
                line("mkdev-rgb-out", (DWORD)(dev != NULL));
                if (dev != NULL) {
                    ((RELF)(*(void ***)dev)[2])(dev);
                }
                dev = NULL;
                hr = ((HRESULT(WINAPI *)(void *, void *, void *, void **))vt[8])(d3d3, (void *)&IID_BOGUS, surf, &dev);
                line("mkdev-bogus", (DWORD)hr);
                ((RELF)(*(void ***)surf)[2])(surf);
            }
        }
        line("d3d3-rel", ((RELF)vt[2])(d3d3));
    }

    /* v2・v1 のオブジェクトでも版をまたぐ */
    if (d3d2 != NULL) {
        qi = qi_row(d3d2, "d3d2-qi-d3d7", &IID_D3D7);
        if (qi != NULL) {
            ((RELF)(*(void ***)qi)[2])(qi);
        }
        line("d3d2-rel", ((RELF)(*(void ***)d3d2)[2])(d3d2));
    }
    if (d3d1 != NULL) {
        qi = qi_row(d3d1, "d3d1-qi-d3d7", &IID_D3D7);
        if (qi != NULL) {
            ((RELF)(*(void ***)qi)[2])(qi);
        }
        line("d3d1-rel", ((RELF)(*(void ***)d3d1)[2])(d3d1));
    }
    if (d3d7 != NULL) {
        qi = qi_row(d3d7, "d3d7-qi-d3d7", &IID_D3D7);
        line("d3d7-same", (DWORD)(qi == d3d7));
        if (qi != NULL) {
            ((RELF)(*(void ***)qi)[2])(qi);
        }
        line("d3d7-rel", ((RELF)(*(void ***)d3d7)[2])(d3d7));
    }
    line("dd7-rel", ((RELF)(*(void ***)dd7)[2])(dd7));
    ExitProcess(42);
}
