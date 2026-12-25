/*
 * DirectDraw の版の行列を測る: DirectDrawCreateEx はどの IID で何を返し、
 * 返ったオブジェクトの QueryInterface は版をまたいでどう振る舞い、
 * CreateSurface はどの大きさの記述を受け付けるか。
 * 加えて v4・v2 のオブジェクト経由で各スロットを素朴な引数で呼び、
 * 版による振る舞いの差を確かめる。
 *
 * 出力には、実行のたびに変わる値 (アドレス) を含めない。
 */
#include "out.h"
#include "ddraw.h"

static const GUID IID_DD7 = {0x15e65ec0, 0x3b9c, 0x11d2, {0xb9, 0x2f, 0x00, 0x60, 0x97, 0x97, 0xea, 0x5b}};
static const GUID IID_DD4 = {0x9c59509a, 0x39bd, 0x11d1, {0x8c, 0x4a, 0x00, 0xc0, 0x4f, 0xd9, 0x30, 0xc5}};
static const GUID IID_DD2 = {0xb3a6f3e0, 0x2b43, 0x11cf, {0xa2, 0xde, 0x00, 0xaa, 0x00, 0xb9, 0x33, 0x56}};
static const GUID IID_DD1 = {0x6c14db80, 0xa733, 0x11ce, {0xa5, 0x21, 0x00, 0x20, 0xaf, 0x0b, 0xe5, 0x60}};
static const GUID IID_BOGUS = {0xdeadbeef, 0x1234, 0x5678, {0x90, 0xab, 0xcd, 0xef, 0x01, 0x23, 0x45, 0x67}};
static const GUID IID_S1 = {0x6c14db81, 0xa733, 0x11ce, {0xa5, 0x21, 0x00, 0x20, 0xaf, 0x0b, 0xe5, 0x60}};
static const GUID IID_S2 = {0x22382021, 0x2e43, 0x11cf, {0xa2, 0xde, 0x00, 0xaa, 0x00, 0xb9, 0x33, 0x56}};
static const GUID IID_S3 = {0xda044e00, 0x69b2, 0x11d0, {0xa4, 0x7d, 0x00, 0xaa, 0x00, 0xb9, 0x33, 0x56}};
static const GUID IID_S4 = {0x0b2b8630, 0xad35, 0x11d0, {0x8e, 0xa6, 0x00, 0x60, 0x08, 0xad, 0x44, 0xcb}};
static const GUID IID_S7 = {0x06675a80, 0x3b9b, 0x11d2, {0xb9, 0x2f, 0x00, 0x60, 0x97, 0x97, 0xea, 0x5b}};

typedef HRESULT(WINAPI *QIFN)(void *self, const void *iid, void **out);
typedef DWORD(WINAPI *RELF)(void *self);
typedef DWORD(WINAPI *ADDF)(void *self);
typedef HRESULT(WINAPI *CREATE)(void *self, DWORD desc, DWORD out, DWORD outer);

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

/* CreateSurface に記述の大きさを色々与える — 面は作れたらすぐ解放する。 */
static void desc_size_row(void *obj, void **vt, DWORD size, DWORD caps) {
    BYTE desc[0x80];
    DWORD i;
    void *surf = NULL;
    HRESULT hr;
    for (i = 0; i < sizeof desc; i++) {
        desc[i] = 0;
    }
    poke32(desc, 0, size);
    poke32(desc, 4, 0x1007); /* DDSD_CAPS|HEIGHT|WIDTH|PIXELFORMAT */
    poke32(desc, 8, 2);   /* height */
    poke32(desc, 12, 2);  /* width */
    poke32(desc, 0x68, caps);
    /* 画素形式 (0x48 から): size 0x20、flags 0x40 (RGB)、bit_count 32、RGB マスク */
    poke32(desc, 0x48, 0x20);
    poke32(desc, 0x4c, 0x40);
    poke32(desc, 0x54, 32);
    poke32(desc, 0x58, 0x00ff0000u);
    poke32(desc, 0x5c, 0x0000ff00u);
    poke32(desc, 0x60, 0x000000ffu);
    hr = ((CREATE)vt[6])(obj, (DWORD)desc, (DWORD)&surf, 0);
    put("cs");
    put_hex(size);
    put("=");
    put_hex((DWORD)hr);
    put(",out");
    put_hex((DWORD)(surf != NULL));
    put("\r\n");
    if (surf != NULL) {
        void **svt = *(void ***)surf;
        ((RELF)svt[2])(surf);
    }
}

/* モードの列挙で呼ばれる — 数えて進めるだけ。 */
static HRESULT WINAPI modes_cb(void *desc, void *ctx) {
    DWORD *count = (DWORD *)ctx;
    (void)desc;
    *count += 1;
    return 1;
}

/* 面の列挙で呼ばれる — 数えて進めて、面はその場で解放する。 */
static HRESULT WINAPI surfs_cb(void *surf, void *desc, void *ctx) {
    DWORD *count = (DWORD *)ctx;
    (void)desc;
    *count += 1;
    if (surf != NULL) {
        ((RELF)(*(void ***)surf)[2])(surf);
    }
    return 1;
}

static void zero(void *bytes, DWORD len) {
    DWORD i;
    for (i = 0; i < len; i++) {
        ((BYTE *)bytes)[i] = 0;
    }
}

static void copy_name(char *dst, const char *src) {
    int i = 0;
    while (src[i] != 0 && i < 60) {
        dst[i] = src[i];
        i++;
    }
    dst[i] = 0;
}

static void cat_name(char *dst, const char *src) {
    int i = 0;
    int j = 0;
    while (dst[i] != 0 && i < 60) {
        i++;
    }
    while (src[j] != 0 && i < 62) {
        dst[i] = src[j];
        i++;
        j++;
    }
    dst[i] = 0;
}


static void copy_name(char *dst, const char *src);
static void cat_name(char *dst, const char *src);

/* 作った面の版の行列と Lock・GetSurfaceDesc の大きさの規則を測る。 */
static void surf_rows(void *surf, const char *tag, int is_v4) {
    char name[64];
    void **svt = *(void ***)surf;
    void *q;
    HRESULT hr;
    BYTE desc[0x80];
    DWORD pitch;

#define SROW(label, value)     zero(name, sizeof name);     copy_name(name, tag);     cat_name(name, label);     line(name, (DWORD)(value))

#define SQ(iid, label)     q = NULL;     hr = ((QIFN)svt[0])(surf, iid, &q);     zero(name, sizeof name);     copy_name(name, tag);     cat_name(name, label);     line(name, (DWORD)hr);     zero(name, sizeof name);     copy_name(name, tag);     cat_name(name, label "-out");     line(name, (DWORD)(q != NULL));     if (q != NULL) { ((RELF)(*(void ***)q)[2])(q); }

    SQ(&IID_S1, "s-qi1");
    /* QI で手に入る v1 面インターフェイス経由の Lock — 大きさの規則が界面ごとか確かめる */
    {
        void *s1 = NULL;
        hr = ((QIFN)svt[0])(surf, &IID_S1, &s1);
        if (s1 != NULL) {
            void **v1vt = *(void ***)s1;
            zero(desc, sizeof desc);
            poke32(desc, 0, 0x6c);
            hr = ((HRESULT(WINAPI *)(void *, void *, void *, DWORD, void *))v1vt[25])(s1, NULL, desc, 1, NULL);
            SROW("s1-lock6c", hr);
            if (hr == 0) {
                ((HRESULT(WINAPI *)(void *, void *))v1vt[32])(s1, NULL);
            }
            zero(desc, sizeof desc);
            poke32(desc, 0, 0x7c);
            hr = ((HRESULT(WINAPI *)(void *, void *, void *, DWORD, void *))v1vt[25])(s1, NULL, desc, 1, NULL);
            SROW("s1-lock7c", hr);
            if (hr == 0) {
                ((HRESULT(WINAPI *)(void *, void *))v1vt[32])(s1, NULL);
            }
            ((RELF)v1vt[2])(s1);
        }
        /* v7 面インターフェイス経由でも */
        s1 = NULL;
        hr = ((QIFN)svt[0])(surf, &IID_S7, &s1);
        if (s1 != NULL) {
            void **v7vt = *(void ***)s1;
            zero(desc, sizeof desc);
            poke32(desc, 0, 0x6c);
            hr = ((HRESULT(WINAPI *)(void *, void *, void *, DWORD, void *))v7vt[25])(s1, NULL, desc, 1, NULL);
            SROW("s7-lock6c", hr);
            if (hr == 0) {
                ((HRESULT(WINAPI *)(void *, void *))v7vt[32])(s1, NULL);
            }
            ((RELF)v7vt[2])(s1);
        }
    }
    SQ(&IID_S2, "s-qi2");
    SQ(&IID_S3, "s-qi3");
    SQ(&IID_S4, "s-qi4");
    SQ(&IID_S7, "s-qi7");
    SQ(&IID_BOGUS, "s-qibog");

    /* Lock — 版に合う大きさと、もう一方の大きさ */
    zero(desc, sizeof desc);
    poke32(desc, 0, is_v4 ? 0x7c : 0x6c);
    hr = ((HRESULT(WINAPI *)(void *, void *, void *, DWORD, void *))svt[25])(surf, NULL, desc, 1, NULL);
    SROW("s-lock", hr);
    SROW("s-lockptr", desc[0x24] != 0 || desc[0x25] != 0 || desc[0x26] != 0 || desc[0x27] != 0);
    pitch = (DWORD)desc[0x10] | ((DWORD)desc[0x11] << 8);
    SROW("s-lockpitch", pitch);
    if (hr == 0) {
        hr = ((HRESULT(WINAPI *)(void *, void *))svt[32])(surf, NULL);
        SROW("s-unlock", hr);
    }
    zero(desc, sizeof desc);
    poke32(desc, 0, is_v4 ? 0x6c : 0x7c);
    hr = ((HRESULT(WINAPI *)(void *, void *, void *, DWORD, void *))svt[25])(surf, NULL, desc, 1, NULL);
    SROW("s-lockother", hr);
    if (hr == 0) {
        ((HRESULT(WINAPI *)(void *, void *))svt[32])(surf, NULL);
    }

    /* GetSurfaceDesc — 版に合う大きさ */
    zero(desc, sizeof desc);
    poke32(desc, 0, is_v4 ? 0x7c : 0x6c);
    hr = ((HRESULT(WINAPI *)(void *, void *))svt[22])(surf, desc);
    SROW("s-getdesc", hr);

#undef SQ
#undef SROW
}

/* 版のある古いインターフェイスの各スロットを素朴な引数で測る。tag は dd4 か dd2。 */
static void slot_rows(void *obj, void **vt, const char *tag, int is_v4) {
    char name[64];
    DWORD rc;
    HRESULT hr;
    void *surf = NULL;
    void *dup = NULL;
    void *clip = NULL;
    void *pal = NULL;
    DWORD count;
    DWORD val;
    BYTE desc[0x80];
    BYTE caps1[0x200];
    BYTE caps2[0x200];
    BYTE table[1024];
    DWORD fourcc[8];

#define ROW(label, value) \
    zero(name, sizeof name); \
    copy_name(name, tag); \
    cat_name(name, label); \
    line(name, (DWORD)(value))

    /* WaitForVerticalBlank — 状態を変える呼び出しの前に測る */
    hr = ((HRESULT(WINAPI *)(void *, DWORD, void *))vt[22])(obj, 0, NULL);
    ROW("-waitvb0", hr);

    /* AddRef — 増えた参照はすぐ戻す */
    rc = ((ADDF)vt[1])(obj);
    ROW("-addref", rc);
    ((RELF)vt[2])(obj);

    /* Compact (排他でない) */
    hr = ((HRESULT(WINAPI *)(void *))vt[3])(obj);
    ROW("-compact", hr);

    /* CreateClipper */
    hr = ((HRESULT(WINAPI *)(void *, DWORD, void **, void *))vt[4])(obj, 0, &clip, NULL);
    ROW("-mkclip", hr);
    ROW("-mkclip-out", clip != NULL);
    if (clip != NULL) {
        ((RELF)(*(void ***)clip)[2])(clip);
    }

    /* CreatePalette — 協調レベルは設定済み、256 色の表 */
    zero(table, sizeof table);
    hr = ((HRESULT(WINAPI *)(void *, DWORD, void *, void **, void *))vt[5])(obj, 0x800, table, &pal, NULL);
    ROW("-mkpal", hr);
    ROW("-mkpal-out", pal != NULL);
    if (pal != NULL) {
        ((RELF)(*(void ***)pal)[2])(pal);
    }

    /* DuplicateSurface — まず版に合う記述で面を作る */
    zero(desc, sizeof desc);
    poke32(desc, 0, is_v4 ? 0x7c : 0x6c);
    poke32(desc, 4, 0x1007);
    poke32(desc, 8, 2);
    poke32(desc, 12, 2);
    poke32(desc, 0x68, 0x40);
    poke32(desc, 0x48, 0x20);
    poke32(desc, 0x4c, 0x40);
    poke32(desc, 0x54, 32);
    poke32(desc, 0x58, 0x00ff0000u);
    poke32(desc, 0x5c, 0x0000ff00u);
    poke32(desc, 0x60, 0x000000ffu);
    hr = ((CREATE)vt[6])(obj, (DWORD)desc, (DWORD)&surf, 0);
    ROW("-mkbase", hr);
    if (surf != NULL) {
        surf_rows(surf, tag, is_v4);
        hr = ((HRESULT(WINAPI *)(void *, void *, void **))vt[7])(obj, surf, &dup);
        ROW("-dup", hr);
        ROW("-dup-out", dup != NULL);
        if (dup != NULL) {
            ((RELF)(*(void ***)dup)[2])(dup);
        }
        ((RELF)(*(void ***)surf)[2])(surf);
    }

    /* pitch の規則 — 幅を変えたビデオ記憶域の面で測る (SYSTEMMEMORY なし) */
    {
        DWORD widths[4];
        int wi;
        widths[0] = 2;
        widths[1] = 8;
        widths[2] = 40;
        widths[3] = 64;
        for (wi = 0; wi < 4; wi++) {
            void *ws = NULL;
            HRESULT hr2;
            zero(desc, sizeof desc);
            poke32(desc, 0, is_v4 ? 0x7c : 0x6c);
            poke32(desc, 4, 0x1007);
            poke32(desc, 8, 2);
            poke32(desc, 12, widths[wi]);
            poke32(desc, 0x68, 0x40);
            poke32(desc, 0x48, 0x20);
            poke32(desc, 0x4c, 0x40);
            poke32(desc, 0x54, 32);
            poke32(desc, 0x58, 0x00ff0000u);
            poke32(desc, 0x5c, 0x0000ff00u);
            poke32(desc, 0x60, 0x000000ffu);
            hr2 = ((CREATE)vt[6])(obj, (DWORD)desc, (DWORD)&ws, 0);
            if (hr2 == 0 && ws != NULL) {
                BYTE ld[0x80];
                HRESULT hr3;
                void **wvt = *(void ***)ws;
                zero(ld, sizeof ld);
                poke32(ld, 0, is_v4 ? 0x7c : 0x6c);
                hr3 = ((HRESULT(WINAPI *)(void *, void *, void *, DWORD, void *))wvt[25])(ws, NULL, ld, 1, NULL);
                if (hr3 == 0) {
                    DWORD pv = (DWORD)ld[0x10] | ((DWORD)ld[0x11] << 8);
                    char nm[64];
                    zero(nm, sizeof nm);
                    copy_name(nm, tag);
                    cat_name(nm, "-pitch");
                    {
                        char d8[2];
                        d8[0] = (char)('0' + wi);
                        d8[1] = 0;
                        cat_name(nm, d8);
                    }
                    line(nm, pv);
                    ((HRESULT(WINAPI *)(void *, void *))wvt[32])(ws, NULL);
                }
                ((RELF)wvt[2])(ws);
            }
        }
    }

    /* EnumDisplayModes — 数えるだけ */
    count = 0;
    hr = ((HRESULT(WINAPI *)(void *, DWORD, void *, void *, void *))vt[8])(obj, 0, NULL, &count, modes_cb);
    ROW("-edm", hr);
    ROW("-edm-n", count);

    /* EnumSurfaces — 旗の値を色々 */
    count = 0;
    hr = ((HRESULT(WINAPI *)(void *, DWORD, void *, void *, void *))vt[9])(obj, 3, NULL, &count, surfs_cb);
    ROW("-esu3", hr);
    ROW("-esu3-n", count);
    count = 0;
    hr = ((HRESULT(WINAPI *)(void *, DWORD, void *, void *, void *))vt[9])(obj, 0, NULL, &count, surfs_cb);
    ROW("-esu0", hr);

    /* FlipToGDISurface */
    hr = ((HRESULT(WINAPI *)(void *))vt[10])(obj);
    ROW("-flipgdi", hr);

    /* GetCaps — 2つの大きなバッファ */
    zero(caps1, sizeof caps1);
    zero(caps2, sizeof caps2);
    poke32(caps1, 0, 0x17c);
    poke32(caps2, 0, 0x17c);
    hr = ((HRESULT(WINAPI *)(void *, void *, void *))vt[11])(obj, caps1, caps2);
    ROW("-getcaps", hr);

    /* GetDisplayMode — 版に合う大きさの記述 */
    zero(desc, sizeof desc);
    poke32(desc, 0, is_v4 ? 0x7c : 0x6c);
    hr = ((HRESULT(WINAPI *)(void *, void *))vt[12])(obj, desc);
    ROW("-getmode", hr);
    {
        DWORD w = 0, h = 0;
        BYTE *p = (BYTE *)desc;
        h = (DWORD)p[8] | ((DWORD)p[9] << 8) | ((DWORD)p[10] << 16) | ((DWORD)p[11] << 24);
        w = (DWORD)p[12] | ((DWORD)p[13] << 8) | ((DWORD)p[14] << 16) | ((DWORD)p[15] << 24);
        ROW("-mode-h", h);
        ROW("-mode-w", w);
    }

    /* GetFourCCCodes */
    count = 8;
    zero(fourcc, sizeof fourcc);
    hr = ((HRESULT(WINAPI *)(void *, DWORD *, DWORD *))vt[13])(obj, &count, fourcc);
    ROW("-fourcc", hr);
    ROW("-fourcc-n", count);

    /* GetGDISurface */
    val = 0;
    hr = ((HRESULT(WINAPI *)(void *, DWORD *))vt[14])(obj, &val);
    ROW("-gdisurf", hr);

    /* GetMonitorFrequency */
    val = 0;
    hr = ((HRESULT(WINAPI *)(void *, DWORD *))vt[15])(obj, &val);
    ROW("-monfreq", hr);

    /* GetScanLine */
    val = 0;
    hr = ((HRESULT(WINAPI *)(void *, DWORD *))vt[16])(obj, &val);
    ROW("-scanline", hr);

    /* GetVerticalBlankStatus */
    val = 0;
    hr = ((HRESULT(WINAPI *)(void *, DWORD *))vt[17])(obj, &val);
    ROW("-vblank", hr);

    /* Initialize */
    hr = ((HRESULT(WINAPI *)(void *, void *))vt[18])(obj, NULL);
    ROW("-init", hr);

    /* RestoreDisplayMode */
    hr = ((HRESULT(WINAPI *)(void *))vt[19])(obj);
    ROW("-restoremode", hr);

    /* SetDisplayMode — 0 寸法は無効なので画面を変えずに検証経路だけ測る */
    if (is_v4) {
        hr = ((HRESULT(WINAPI *)(void *, DWORD, DWORD, DWORD, DWORD, DWORD))vt[21])(obj, 0, 0, 32, 0, 0);
        ROW("-setmode0", hr);
    } else {
        /* v2: 3 引数のはず — だがクラッシュの嫌疑があるので両方の引数数で分けて測る */
        hr = ((HRESULT(WINAPI *)(void *, DWORD, DWORD, DWORD, DWORD, DWORD))vt[21])(obj, 0, 0, 32, 0, 0);
        ROW("-setmode0x5", hr);
    }

#undef ROW
}

void entry(void) {
    void *dd4 = NULL;
    void *dd2 = NULL;
    void *dd1x = NULL;
    void *dd7 = NULL;
    void *qi;
    HRESULT hr;
    void **vt;
    DWORD i;

    out = GetStdHandle(STD_OUTPUT_HANDLE);

    /* 作成の行列 */
    hr = DirectDrawCreateEx(NULL, &dd7, &IID_DD7, NULL);
    line("ex-dd7", (DWORD)hr);
    line("ex-dd7-out", (DWORD)(dd7 != NULL));
    hr = DirectDrawCreateEx(NULL, &dd4, &IID_DD4, NULL);
    line("ex-dd4", (DWORD)hr);
    line("ex-dd4-out", (DWORD)(dd4 != NULL));
    hr = DirectDrawCreateEx(NULL, &dd2, &IID_DD2, NULL);
    line("ex-dd2", (DWORD)hr);
    line("ex-dd2-out", (DWORD)(dd2 != NULL));
    hr = DirectDrawCreateEx(NULL, &dd1x, &IID_DD1, NULL);
    line("ex-dd1", (DWORD)hr);
    line("ex-dd1-out", (DWORD)(dd1x != NULL));
    {
        void *ddx = NULL;
        hr = DirectDrawCreateEx(NULL, &ddx, &IID_BOGUS, NULL);
        line("ex-bogus", (DWORD)hr);
        line("ex-bogus-out", (DWORD)(ddx != NULL));
        if (ddx != NULL) {
            ((RELF)(*(void ***)ddx)[2])(ddx);
        }
    }

    /* v7 のオブジェクトに古い版を問い合わせる — 本当の行列 */
    if (dd7 != NULL) {
        void *got4 = qi_row(dd7, "dd7-qi-dd4", &IID_DD4);
        void *got2;
        void *got1;
        if (got4 != NULL) {
            /* v4 オブジェクトの記述の大きさの行列 */
            vt = *(void ***)got4;
            line("dd4-coop", (DWORD)((HRESULT(WINAPI *)(void *, DWORD, DWORD))vt[20])(got4, 0, 8));
            desc_size_row(got4, vt, 0x7c, 0x40);
            desc_size_row(got4, vt, 0x6c, 0x40);
            desc_size_row(got4, vt, 0x68, 0x40);
            desc_size_row(got4, vt, 4, 0x40);
            /* v4 のオブジェクトから更に版をまたぐ */
            qi = qi_row(got4, "dd4-qi-dd7", &IID_DD7);
            if (qi != NULL) {
                ((RELF)(*(void ***)qi)[2])(qi);
            }
            qi = qi_row(got4, "dd4-qi-dd2", &IID_DD2);
            if (qi != NULL) {
                ((RELF)(*(void ***)qi)[2])(qi);
            }
            qi = qi_row(got4, "dd4-qi-dd4", &IID_DD4);
            line("dd4-same", (DWORD)(qi == got4));
            if (qi != NULL) {
                ((RELF)(*(void ***)qi)[2])(qi);
            }
            qi = qi_row(got4, "dd4-qi-bogus", &IID_BOGUS);
            if (qi != NULL) {
                ((RELF)(*(void ***)qi)[2])(qi);
            }
            /* 残りのスロットを一通り測る */
            slot_rows(got4, vt, "dd4", 1);
        }
        got2 = qi_row(dd7, "dd7-qi-dd2", &IID_DD2);
        if (got2 != NULL) {
            vt = *(void ***)got2;
            line("dd2-coop", (DWORD)((HRESULT(WINAPI *)(void *, DWORD, DWORD))vt[20])(got2, 0, 8));
            desc_size_row(got2, vt, 0x6c, 0x40);
            desc_size_row(got2, vt, 0x7c, 0x40);
            qi = qi_row(got2, "dd2-qi-dd7", &IID_DD7);
            if (qi != NULL) {
                ((RELF)(*(void ***)qi)[2])(qi);
            }
            slot_rows(got2, vt, "dd2", 0);
        }
        got1 = qi_row(dd7, "dd7-qi-dd1", &IID_DD1);
        if (got1 != NULL) {
            ((RELF)(*(void ***)got1)[2])(got1);
        }
        qi = qi_row(dd7, "dd7-qi-bogus", &IID_BOGUS);
        if (qi != NULL) {
            ((RELF)(*(void ***)qi)[2])(qi);
        }
        line("dd4-rel-x", got4 != NULL ? ((RELF)(*(void ***)got4)[2])(got4) : 0xeeee);
        line("dd2-rel-x", got2 != NULL ? ((RELF)(*(void ***)got2)[2])(got2) : 0xeeee);
    }

    if (dd7 != NULL) {
        line("dd7-rel", ((RELF)(*(void ***)dd7)[2])(dd7));
    }
    for (i = 0; i < 1; i++) {
        break;
    }
    ExitProcess(42);
}
