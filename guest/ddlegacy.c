/*
 * 古い IDirectDraw (v1) の規則を測る: DirectDrawCreate で作り、
 * QueryInterface・協調レベル・DDSURFACEDESC の面・v1 面のスロット・照会の往復。
 * v1 の構造はヘッダに無いのでオフセットで触る。
 */
#include "out.h"
#include "ddraw.h"

IMPORT HRESULT WINAPI DirectDrawCreate(GUID *driver, void **dd, void *outer);

/* IID のビット (little endian のバイト列)。 */
static const BYTE IID_V1[16] = {0x80, 0xdb, 0x14, 0x6c, 0x33, 0xa7, 0xce, 0x11, 0xa5, 0x21, 0x00, 0x20, 0xaf, 0x0b, 0xe5, 0x60};
static const BYTE IID_V7[16] = {0xc0, 0x5e, 0xe6, 0x15, 0x9c, 0x3b, 0xd2, 0x11, 0xb9, 0x2f, 0x00, 0x60, 0x97, 0x97, 0xea, 0x5b};
static const BYTE IID_SURF7[16] = {0x80, 0x5a, 0x67, 0x06, 0x9b, 0x3b, 0xd2, 0x11, 0xb9, 0x2f, 0x00, 0x60, 0x97, 0x97, 0xea, 0x5b};
static const BYTE IID_BOGUS[16] = {0x75, 0x7a, 0x67, 0x06, 0x63, 0x79, 0xd2, 0x11, 0xb9, 0x2f, 0x00, 0x60, 0x97, 0x97, 0xea, 0x5b};

typedef HRESULT(WINAPI *QI)(void *self, const void *iid, void **out);
typedef DWORD(WINAPI *REL)(void *self);

static void zero_bytes(void *bytes, DWORD len) {
    DWORD i;
    for (i = 0; i < len; i++) ((BYTE *)bytes)[i] = 0;
}

static void poke32(void *bytes, DWORD at, DWORD value) {
    DWORD *p = (DWORD *)((BYTE *)bytes + at);
    *p = value;
}

static DWORD peek32(void *bytes, DWORD at) {
    DWORD *p = (DWORD *)((BYTE *)bytes + at);
    return *p;
}

/* vtable の n 番目を呼ぶ型。 */
typedef HRESULT(WINAPI *SLOT0)(void *self);
typedef HRESULT(WINAPI *SLOT1)(void *self, DWORD a);
typedef HRESULT(WINAPI *SLOT2)(void *self, DWORD a, DWORD b);
typedef HRESULT(WINAPI *SLOT3)(void *self, DWORD a, DWORD b, DWORD c);
typedef HRESULT(WINAPI *SLOT4)(void *self, DWORD a, DWORD b, DWORD c, DWORD d);

void entry(void) {
    void *dd1;
    void *qi_out;
    void *surf;
    HRESULT hr;
    BYTE desc[0x6c];
    static BYTE caps[0x2000];
    void **vt;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);

    dd1 = NULL;
    hr = DirectDrawCreate(NULL, &dd1, NULL);
    line("create", (DWORD)hr);
    line("create-out", (DWORD)(dd1 != NULL));
    if (dd1 == NULL) {
        ExitProcess(42);
    }

    /* QueryInterface — v1 自身・v7・bogus */
    vt = *(void ***)dd1;
    qi_out = NULL;
    line("qi-v1", (DWORD)((QI)vt[0])(dd1, IID_V1, &qi_out));
    put("qi-v1-same=");
    put_hex((DWORD)(qi_out == dd1));
    put("\r\n");
    qi_out = NULL;
    line("qi-v7", (DWORD)((QI)vt[0])(dd1, IID_V7, &qi_out));
    put("qi-v7-out=");
    put_hex((DWORD)(qi_out != NULL));
    put("\r\n");
    if (qi_out != NULL) {
        line("qi-v7-rel", (DWORD)((REL)(*(void ***)qi_out)[2])(qi_out));
    }
    qi_out = NULL;
    line("qi-null", (DWORD)((QI)vt[0])(dd1, IID_V1, NULL));

    /* 協調レベル — slot 20 (set_cooperative_level) */
    line("coop", (DWORD)((SLOT2)vt[20])(dd1, 0, 8));

    /* v1 の面 — DDSURFACEDESC (0x6c) でオフスクリーン。
       flags 0x7 (CAPS|HEIGHT|WIDTH)、caps 0x40 (OFFSCREENPLAIN)。 */
    zero_bytes(desc, sizeof desc);
    poke32(desc, 0, sizeof desc);
    poke32(desc, 4, 0x7);
    poke32(desc, 8, 32);
    poke32(desc, 0xc, 32);
    poke32(desc, 0x68, 0x40);
    surf = NULL;
    line("surf-v1", (DWORD)((SLOT3)vt[6])(dd1, (DWORD)desc, (DWORD)&surf, 0));
    put("surf-v1-out=");
    put_hex((DWORD)(surf != NULL));
    put("\r\n");

    /* 小さい desc — 0x6c でなければ */
    poke32(desc, 0, 0x7c);
    line("surf-bigsize", (DWORD)((SLOT3)vt[6])(dd1, (DWORD)desc, (DWORD)&surf, 0));
    poke32(desc, 0, sizeof desc);

    if (surf != NULL) {
        void **svt = *(void ***)surf;
        /* v1 の面に版 7 の面と、知らない IID を問い合わせる。 */
        qi_out = NULL;
        line("surf-qi-v7", (DWORD)((QI)svt[0])(surf, IID_SURF7, &qi_out));
        put("surf-qi-v7-out=");
        put_hex((DWORD)(qi_out != NULL));
        put("\r\n");
        if (qi_out != NULL) {
            line("surf-qi-v7-rel", ((REL)(*(void ***)qi_out)[2])(qi_out));
        }
        qi_out = NULL;
        line("surf-qi-bogus", (DWORD)((QI)svt[0])(surf, IID_BOGUS, &qi_out));
        /* GetSurfaceDesc — slot 22。v1 の小さい desc が返るはず */
        zero_bytes(desc, sizeof desc);
        poke32(desc, 0, sizeof desc);
        line("surf-desc", (DWORD)((SLOT1)svt[22])(surf, (DWORD)desc));
        put("surf-desc-wh=");
        put_hex(peek32(desc, 0xc));
        put(",");
        put_hex(peek32(desc, 8));
        put(",");
        put_hex(peek32(desc, 0x68));
        put("\r\n");
        /* Lock — slot 25 (NULL rect, desc, flags 1, NULL event) */
        zero_bytes(desc, sizeof desc);
        poke32(desc, 0, sizeof desc);
        line("surf-lock", (DWORD)((HRESULT(WINAPI *)(void *, DWORD, DWORD, DWORD, DWORD))svt[25])(surf, 0, (DWORD)desc, 1, 0));
        put("lock-ptr-nonzero=");
        put_hex(peek32(desc, 0x24) != 0);
        put("\r\n");
        put("lock-pitch=");
        put_hex(peek32(desc, 0x10));
        put("\r\n");
        if (peek32(desc, 0x24) != 0) {
            DWORD *px = (DWORD *)(unsigned long)peek32(desc, 0x24);
            DWORD j;
            for (j = 0; j < 4; j++) px[j] = 0xff0000ffu * (j + 1);
        }
        line("surf-unlock", (DWORD)((SLOT1)svt[32])(surf, 0));
        /* Blt — slot 5 (NULL dest, NULL src, NULL, 0, NULL) — 塗りつぶしは flags 0x200 (FILL) fx 要る。まず NULL の検証 */
        line("surf-blt-null", (DWORD)((HRESULT(WINAPI *)(void *, DWORD, DWORD, DWORD, DWORD, DWORD))svt[5])(surf, 0, 0, 0, 0, 0));
        /* 残りの小さいスロット — vtable の位置で呼ぶ */
        zero_bytes(caps, 0x20);
        line("surf-getcaps", (DWORD)((SLOT1)svt[14])(surf, (DWORD)caps));
        put("surf-getcaps-caps=");
        put_hex(peek32(caps, 0));
        put("\r\n");
        line("surf-enum-attached", (DWORD)((SLOT2)svt[9])(surf, 0, 0));
        line("surf-init-null", (DWORD)((SLOT2)svt[23])(surf, 0, 0));
        /* surf-bltbatch: NULL では実機でクラッシュ — 測定不能 */
        line("surf-rel", (DWORD)((REL)svt[2])(surf));
    }

    /* 照会 — GetCaps slot 11。番兵で埋めた大きいバッファで、実際に書く量を測る */
    {
        DWORD sizes[8];
        DWORD si;
        sizes[0] = 0xd0;
        sizes[1] = 0xd0;
        sizes[2] = 0x108;
        sizes[3] = 4;
        sizes[4] = 0;
        sizes[5] = 0x13c;
        sizes[6] = 0x16c;
        sizes[7] = 0x17c;
        for (si = 0; si < 8; si++) {
            DWORD written;
            DWORD k;
            HRESULT chr;
            for (k = 0; k < sizeof caps; k++) caps[k] = 0xaa;
            poke32(caps, 0, sizes[si]);
            chr = ((SLOT2)vt[11])(dd1, (DWORD)caps, 0);
            written = 0;
            for (k = 4; k < sizeof caps; k++) {
                if (caps[k] != 0xaa) written = k + 1;
            }
            put("caps");
            put_hex(sizes[si]);
            put("=");
            put_hex((DWORD)chr);
            put(",w");
            put_hex(written);
            put("\r\n");
        }
    }
    line("caps-nullnull", (DWORD)((SLOT2)vt[11])(dd1, 0, 0));

    zero_bytes(desc, sizeof desc);
    poke32(desc, 0, sizeof desc);
    line("mode", (DWORD)((SLOT1)vt[12])(dd1, (DWORD)desc));
    put("mode-wh=");
    put_hex(peek32(desc, 0xc));
    put(",");
    put_hex(peek32(desc, 8));
    put("\r\n");

    /* SetDisplayMode — slot 21 (幅・高さ・深さの3引数、v7 のような refresh/flags は無い) */
    line("sdm-bogus", (DWORD)((SLOT3)vt[21])(dd1, 641, 481, 32));
    line("sdm-same", (DWORD)((SLOT3)vt[21])(dd1, 2560, 1440, 32));
    line("rdm", (DWORD)((SLOT0)vt[19])(dd1));

    line("rel", (DWORD)((REL)vt[2])(dd1));
    ExitProcess(42);
    for (i = 0; i < 1; i++) {
        break;
    }
}
