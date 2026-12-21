/*
 * IDirectDrawSurface7 の照会と小さいスロット: GetPixelFormat・GetCaps・QueryInterface・
 * GetBltStatus・GetUniquenessValue・PageLock/Unlock・LOD・Priority・GetDDInterface・
 * PrivateData の規則を測る。
 *
 * ヘッダの面 vtable は Unlock で終わっているので、それより後のスロットは
 * 位置 (インデックス) で直接呼ぶ。
 */
#include "out.h"
#include "ddraw.h"

typedef void *HMODULE;
IMPORT HMODULE WINAPI LoadLibraryA(const char *name);
IMPORT void *WINAPI GetProcAddress(HMODULE mod, const char *name);

static const GUID IID_DD7 = {0x15e65ec0, 0x3b9c, 0x11d2, {0xb9, 0x2f, 0x00, 0x60, 0x97, 0x97, 0xea, 0x5b}};
static const GUID IID_DDS7 = {0x06675a80, 0x3b9b, 0x11d2, {0xb9, 0x2f, 0x00, 0x60, 0x97, 0x97, 0xea, 0x5b}};
static const GUID IID_BOGUS = {0xdeadbeef, 0x1234, 0x5678, {0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08}};

/* 面 vtable の Unlock より後のスロットの位置 */
#define SLOT_GETDDINTERFACE 36
#define SLOT_PAGELOCK 37
#define SLOT_PAGEUNLOCK 38
#define SLOT_SETSURFACEDESC 39
#define SLOT_SETPRIVATEDATA 40
#define SLOT_GETPRIVATEDATA 41
#define SLOT_FREEPRIVATEDATA 42
#define SLOT_GETUNIQUENESS 43
#define SLOT_CHANGEUNIQUENESS 44
#define SLOT_SETPRIORITY 45
#define SLOT_GETPRIORITY 46
#define SLOT_SETLOD 47
#define SLOT_GETLOD 48

typedef DWORD(WINAPI *SLOT1)(void *self);
typedef DWORD(WINAPI *SLOT2)(void *self, DWORD a);
typedef DWORD(WINAPI *SLOT2P)(void *self, void *a);
typedef DWORD(WINAPI *SLOT3)(void *self, DWORD a, void *b);
typedef DWORD(WINAPI *SLOT4)(void *self, const void *a, void *b, DWORD c, DWORD d);

static void zero_bytes(void *bytes, DWORD len) {
    DWORD i;
    for (i = 0; i < len; i++) ((BYTE *)bytes)[i] = 0;
}

/* 位置でスロットを呼ぶ。 */
static void **slot_table(SURFACE *s) {
    return *(void ***)s;
}

int WINAPI entry(void) {
    HMODULE m;
    HRESULT(WINAPI * createex)(GUID *, void **, const GUID *, void *);
    DD *dd7;
    SURFACE *s1;
    DDSURFACEDESC2 desc;
    HRESULT hr;
    DWORD v;
    DWORD v2;
    void *obj;
    void **slots;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    m = LoadLibraryA("ddraw.dll");
    createex = (void *)GetProcAddress(m, "DirectDrawCreateEx");
    dd7 = NULL;
    hr = createex(NULL, (void **)&dd7, &IID_DD7, NULL);
    line("createex", (DWORD)hr);
    line("coop", (DWORD)dd7->vtbl->set_cooperative_level(dd7, NULL, 8));

    /* オフスクリーン面を作る */
    zero_bytes(&desc, sizeof desc);
    desc.size = sizeof desc;
    desc.flags = 0x7;
    desc.caps.caps = 0x40;
    desc.width = 64;
    desc.height = 64;
    s1 = NULL;
    line("surface", (DWORD)dd7->vtbl->create_surface(dd7, &desc, &s1, NULL));
    slots = slot_table(s1);

    /* GetPixelFormat — 形式を読む */
    {
        BYTE pf[64];
        zero_bytes(pf, sizeof pf);
        *(DWORD *)pf = 0x20;
        line("pixfmt", (DWORD)s1->vtbl->get_pixel_format(s1, (DDPIXELFORMAT *)pf));
        put("pf=");
        put_hex(*(DWORD *)(pf + 4));
        put(",");
        put_hex(*(DWORD *)(pf + 8));
        put(",");
        put_hex(*(DWORD *)(pf + 0x14));
        put(",");
        put_hex(*(DWORD *)(pf + 0x18));
        put(",");
        put_hex(*(DWORD *)(pf + 0x1c));
        put("\r\n");
    }

    /* GetCaps — 面の caps */
    {
        BYTE caps[32];
        zero_bytes(caps, sizeof caps);
        line("scaps", (DWORD)s1->vtbl->get_caps(s1, (DDSCAPS2 *)caps));
        put("scaps=");
        put_hex(*(DWORD *)caps);
        put("\r\n");
    }

    /* QueryInterface — 自分の IID なら同じオブジェクト、他は NOINTERFACE */
    obj = NULL;
    line("qi-self", (DWORD)s1->vtbl->query_interface(s1, &IID_DDS7, &obj));
    line("qi-same", (DWORD)(obj == (void *)s1));
    obj = NULL;
    line("qi-dd", (DWORD)s1->vtbl->query_interface(s1, &IID_DD7, &obj));
    obj = NULL;
    line("qi-bogus", (DWORD)s1->vtbl->query_interface(s1, &IID_BOGUS, &obj));

    /* GetBltStatus — flags だけ (出力なし)。1=IN_FLIGHT? を問う */
    line("bltstat1", (DWORD)s1->vtbl->get_blt_status(s1, 1));
    line("bltstat2", (DWORD)s1->vtbl->get_blt_status(s1, 2));
    line("bltstat0", (DWORD)s1->vtbl->get_blt_status(s1, 0));

    /* UniquenessValue — 読みと変化 */
    v = 0xdeadbeef;
    line("uniq", ((SLOT2P)slots[SLOT_GETUNIQUENESS])(s1, &v));
    line("uniq-v", v);
    line("uniqchg", ((SLOT1)slots[SLOT_CHANGEUNIQUENESS])(s1));
    v2 = 0xdeadbeef;
    line("uniq2", ((SLOT2P)slots[SLOT_GETUNIQUENESS])(s1, &v2));
    line("uniq2-v", v2);
    line("uniqchg2", ((SLOT1)slots[SLOT_CHANGEUNIQUENESS])(s1));
    v = 0xdeadbeef;
    line("uniq3", ((SLOT2P)slots[SLOT_GETUNIQUENESS])(s1, &v));
    line("uniq3-v", v);

    /* PageLock/PageUnlock */
    line("pglock", ((SLOT2)slots[SLOT_PAGELOCK])(s1, 0));
    line("pgunlock", ((SLOT2)slots[SLOT_PAGEUNLOCK])(s1, 0));
    line("pglock1", ((SLOT2)slots[SLOT_PAGELOCK])(s1, 1));

    /* LOD はオフスクリーンでは INVALIDOBJECT — 読みだけ */
    v = 0xdeadbeef;
    line("getlod", ((SLOT2P)slots[SLOT_GETLOD])(s1, &v));
    line("getlod-v", v);
    /* Priority — オフスクリーンでは INVALIDOBJECT。set は実機でクラッシュしたので測らない */
    v = 0xdeadbeef;
    line("getpri", ((SLOT2P)slots[SLOT_GETPRIORITY])(s1, &v));
    line("getpri-v", v);

    /* テクスチャの面で LOD/Priority を測る */
    {
        SURFACE *tex;
        void **tslots;
        zero_bytes(&desc, sizeof desc);
        desc.size = sizeof desc;
        desc.flags = 0x1007;
        desc.width = 64;
        desc.height = 64;
        desc.format.size = 0x20;
        desc.format.flags = 0x40;
        desc.format.bit_count = 16;
        desc.format.red_mask = 0xf800;
        desc.format.green_mask = 0x7e0;
        desc.format.blue_mask = 0x1f;
        desc.caps.caps = 0x1800;
        tex = NULL;
        line("tex", (DWORD)dd7->vtbl->create_surface(dd7, &desc, &tex, NULL));
        tslots = slot_table(tex);
        v = 0xdeadbeef;
        line("tex-getlod", ((SLOT2P)tslots[SLOT_GETLOD])(tex, &v));
        line("tex-getlod-v", v);
        line("tex-setlod", ((SLOT2)tslots[SLOT_SETLOD])(tex, 3));
        v = 0xdeadbeef;
        line("tex-getlod2", ((SLOT2P)tslots[SLOT_GETLOD])(tex, &v));
        line("tex-getlod2-v", v);
        v = 0xdeadbeef;
        line("tex-getpri", ((SLOT2P)tslots[SLOT_GETPRIORITY])(tex, &v));
        line("tex-getpri-v", v);
        line("tex-setpri", ((SLOT2)tslots[SLOT_SETPRIORITY])(tex, 5));
        v = 0xdeadbeef;
        line("tex-getpri2", ((SLOT2P)tslots[SLOT_GETPRIORITY])(tex, &v));
        line("tex-getpri2-v", v);
    }

    /* GetDDInterface */
    obj = NULL;
    line("ddiface", ((SLOT2P)slots[SLOT_GETDDINTERFACE])(s1, &obj));
    line("ddiface-dd", (DWORD)(obj == (void *)dd7));
    {
        /* 返されたオブジェクトは参照が一つ増えている: 一度手放した後の数は、増やして減らした後の数より一つ少ない。 */
        DWORD(WINAPI **slot)(void *) = *(DWORD(WINAPI ***)(void *))obj;
        DWORD held;
        slot[1](obj);
        held = slot[2](obj);
        line("ddiface-lent", held - slot[2](obj));
    }

    /* PrivateData — 値の往復 */
    {
        static const GUID KEY = {0x11111111, 0x2222, 0x3333, {0x44, 0x45, 0x46, 0x47, 0x48, 0x49, 0x4a, 0x4b}};
        typedef DWORD(WINAPI *PDSET)(void *, const void *, void *, DWORD, DWORD);
        typedef DWORD(WINAPI *PDGET)(void *, const void *, void *, DWORD *);
        typedef DWORD(WINAPI *PDFREE)(void *, const void *);
        DWORD data;
        DWORD size;
        data = 0xabcd1234;
        line("pd-set", ((PDSET)slots[SLOT_SETPRIVATEDATA])(s1, &KEY, &data, 4, 0));
        size = 4;
        data = 0;
        line("pd-get", ((PDGET)slots[SLOT_GETPRIVATEDATA])(s1, &KEY, &data, &size));
        line("pd-v", data);
        line("pd-size", size);
        line("pd-free", ((PDFREE)slots[SLOT_FREEPRIVATEDATA])(s1, &KEY));
        size = 4;
        data = 0;
        line("pd-get2", ((PDGET)slots[SLOT_GETPRIVATEDATA])(s1, &KEY, &data, &size));
        line("pd-free2", ((PDFREE)slots[SLOT_FREEPRIVATEDATA])(s1, &KEY));
    }

    /* DeleteAttachedSurface — 付けた面の無い面で */
    line("delattach", (DWORD)s1->vtbl->delete_attached_surface(s1, 0, NULL));

    /* EnumAttachedSurfaces — 付けた面の無い面で */
    line("enumattach", (DWORD)s1->vtbl->enum_attached_surfaces(s1, NULL, NULL));

    ExitProcess(42);
    return 42;
}
