/*
 * DirectDraw 7 の EnumSurfaces が呼び返しへ渡す面の参照の数と、呼び返しの中で面を手放したときの列挙を測る。
 *
 * - 呼び返しの中の参照の数 (AddRef の戻りから 1 を引く) と、列挙の後に残る数 (呼び返しが手放さないとき)。
 * - 呼び返しが渡された面を一度手放したときに、列挙の後に残る数。
 * - 呼び返しが、まだ渡されていないもう一つの面を全て手放したときに、その面が列挙されるか (列挙の数)。
 *
 * 出力には実行のたびに変わる値 (アドレス) を含めない。
 */
#include "out.h"
#include "ddraw.h"

typedef void *HMODULE;
IMPORT HMODULE WINAPI LoadLibraryA(const char *name);
IMPORT void *WINAPI GetProcAddress(HMODULE mod, const char *name);

static const GUID IID_DD7 = {0x15e65ec0, 0x3b9c, 0x11d2, {0xb9, 0x2f, 0x00, 0x60, 0x97, 0x97, 0xea, 0x5b}};
static SURFACE *s1;
static SURFACE *s2;
static DWORD calls;
static DWORD seen[4];
static DWORD which[4];

static void zero_bytes(void *bytes, DWORD len) {
    DWORD i;
    for (i = 0; i < len; i++) ((BYTE *)bytes)[i] = 0;
}

/* 面 `surface` の今の参照の数 (一つ足して戻りを読み、足した分を手放す)。 */
static DWORD refs_of(SURFACE *surface) {
    DWORD now = surface->vtbl->add_ref(surface);
    surface->vtbl->release(surface);
    return now - 1;
}

/* 渡された面が作った面のどちらか (1 か 2、どちらでもなければ 0)。 */
static DWORD name_of(SURFACE *surface) {
    if (surface == s1) return 1;
    if (surface == s2) return 2;
    return 0;
}

/* 呼び返し: 面の参照の数を覚え、手放さない。 */
static HRESULT WINAPI keep_cb(SURFACE *surface, DDSURFACEDESC2 *desc, void *ctx) {
    (void)desc;
    (void)ctx;
    seen[calls & 3] = refs_of(surface);
    which[calls & 3] = name_of(surface);
    calls = calls + 1;
    return 1;
}

/* 呼び返し: 渡された面を一度手放し、手放した後の参照の数を覚える。 */
static HRESULT WINAPI release_cb(SURFACE *surface, DDSURFACEDESC2 *desc, void *ctx) {
    (void)desc;
    (void)ctx;
    which[calls & 3] = name_of(surface);
    surface->vtbl->release(surface);
    seen[calls & 3] = refs_of(surface);
    calls = calls + 1;
    return 1;
}

/* 呼び返し: 初めの呼び返しで、渡された面を手放し、もう一つの作った面を参照が尽きるまで手放す。 */
static HRESULT WINAPI drop_other_cb(SURFACE *surface, DDSURFACEDESC2 *desc, void *ctx) {
    SURFACE *other;
    (void)desc;
    (void)ctx;
    which[calls & 3] = name_of(surface);
    surface->vtbl->release(surface);
    if (calls == 0) {
        other = surface == s1 ? s2 : s1;
        seen[0] = other->vtbl->release(other);
        while (seen[0] != 0) seen[0] = other->vtbl->release(other);
    }
    calls = calls + 1;
    return 1;
}

static void report(const char *name, HRESULT hr) {
    DWORD i;
    line(name, (DWORD)hr);
    put(name);
    put("-calls=");
    put_hex(calls);
    put("\r\n");
    for (i = 0; i < calls && i < 4; i = i + 1) {
        put(name);
        put(".");
        put_hex(i);
        put("=");
        put_hex(which[i]);
        put(",");
        put_hex(seen[i]);
        put("\r\n");
    }
}

void entry(void) {
    HMODULE m;
    HRESULT(WINAPI * createex)(GUID *, void **, const GUID *, void *);
    DD *dd7;
    DDSURFACEDESC2 desc;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    m = LoadLibraryA("ddraw.dll");
    createex = (void *)GetProcAddress(m, "DirectDrawCreateEx");
    dd7 = NULL;
    line("createex", (DWORD)createex(NULL, (void **)&dd7, &IID_DD7, NULL));
    line("coop", (DWORD)dd7->vtbl->set_cooperative_level(dd7, NULL, 8));
    zero_bytes(&desc, sizeof desc);
    desc.size = sizeof desc;
    desc.flags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT;
    desc.width = 8;
    desc.height = 4;
    desc.caps.caps = DDSCAPS_OFFSCREENPLAIN | DDSCAPS_SYSTEMMEMORY;
    line("s1", (DWORD)dd7->vtbl->create_surface(dd7, &desc, &s1, NULL));
    desc.width = 16;
    line("s2", (DWORD)dd7->vtbl->create_surface(dd7, &desc, &s2, NULL));
    line("s1-refs", refs_of(s1));

    /* 手放さない呼び返し: 中の数と、列挙の後に残る数。 */
    calls = 0;
    report("keep", dd7->vtbl->enum_surfaces(dd7, 0x11, NULL, NULL, keep_cb));
    line("keep-s1-after", refs_of(s1));
    line("keep-s2-after", refs_of(s2));
    /* 呼び返しへ渡すときに参照を足さないなら、呼び返しの中で手放すと面が無くなるので、ここで終える。 */
    if (seen[0] < 2) {
        line("added", 0);
        ExitProcess(42);
        ExitProcess(42);
    }
    line("added", 1);
    /* 足された分があれば手放して、作ったときの数へ戻す。 */
    while (refs_of(s1) > 1) s1->vtbl->release(s1);
    while (refs_of(s2) > 1) s2->vtbl->release(s2);

    /* 渡された面を一度手放す呼び返し。 */
    calls = 0;
    report("release", dd7->vtbl->enum_surfaces(dd7, 0x11, NULL, NULL, release_cb));
    line("release-s1-after", refs_of(s1));
    line("release-s2-after", refs_of(s2));

    /* 初めの呼び返しで、まだ渡されていない面を参照が尽きるまで手放す。 */
    calls = 0;
    report("drop", dd7->vtbl->enum_surfaces(dd7, 0x11, NULL, NULL, drop_other_cb));
    ExitProcess(42);
    ExitProcess(42);
}
