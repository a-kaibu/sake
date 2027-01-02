/*
 * DirectDraw の Flip の連鎖の縦断シナリオ: オフスクリーンの連鎖 (裏の面が 1 つと 2 つ) を作り、
 * GetAttachedSurface で辿る並び、面の記述 (先頭は DDSD_BACKBUFFERCOUNT を持つ)、Flip の内容の
 * 回転 (画素の要約で確かめる)、目標を指定した Flip、誤りの答え (連鎖でない面や裏の面での Flip、
 * 種類の無い連鎖、排他でない主面の連鎖)、排他レベルの主面の連鎖の Flip を書く。
 *
 * 画素は Lock した面のメモリを直に読む (FNV-1a の要約)。出力には、実行のたびに変わる値
 * (アドレス、画面の大きさ) を含めない。
 */
#include "out.h"
#include "ddraw.h"

#define DDSCAPS_COMPLEX 0x8u
#define DDSCAPS_FLIP 0x10u
#define DDSCAPS_TEXTURE 0x1000u
#define DDSCAPS_3DDEVICE 0x2000u
#define DDSD_BACKBUFFERCOUNT 0x20u

static const GUID IID_IDirectDraw7 = {0x15e65ec0, 0x3b9c, 0x11d2, {0xb9, 0x2f, 0x00, 0x60, 0x97, 0x97, 0xea, 0x5b}};

static void zero(void *bytes, DWORD len) {
    DWORD i;
    for (i = 0; i < len; i++) {
        ((BYTE *)bytes)[i] = 0;
    }
}

/* 面の画素の FNV-1a の要約 (32 ビットの形式)。Lock して読み、Unlock する。 */
static void hash(const char *name, SURFACE *surface) {
    DDSURFACEDESC2 d;
    DWORD y;
    DWORD sum = 2166136261u;
    HRESULT hr;
    zero(&d, sizeof d);
    d.size = sizeof d;
    hr = surface->vtbl->lock(surface, NULL, &d, DDLOCK_WAIT, NULL);
    put(name);
    put(" lock=");
    put_hex((DWORD)hr);
    if (hr == DD_OK) {
        const BYTE *row = (const BYTE *)d.surface;
        for (y = 0; y < 4; y++) {
            DWORD x;
            const BYTE *at = row + (LONG)y * d.pitch;
            for (x = 0; x < 8 * 4; x++) {
                sum = (sum ^ at[x]) * 16777619u;
            }
        }
        put(" hash=");
        put_hex(sum);
        put(" unlock=");
        put_hex((DWORD)surface->vtbl->unlock(surface, NULL));
    }
    put("\r\n");
}

/* 面を Lock して Unlock できるか (画素は読まない。主面の内容は画面の都合で変わりうるので比べない)。 */
static void locktest(const char *name, SURFACE *surface) {
    DDSURFACEDESC2 d;
    HRESULT hr;
    zero(&d, sizeof d);
    d.size = sizeof d;
    hr = surface->vtbl->lock(surface, NULL, &d, DDLOCK_WAIT, NULL);
    put(name);
    put(" lock=");
    put_hex((DWORD)hr);
    if (hr == DD_OK) {
        put(" unlock=");
        put_hex((DWORD)surface->vtbl->unlock(surface, NULL));
    }
    put("\r\n");
}

/* 面を一色で塗る (Lock して直に書く。転送の意味と切り分ける)。 */
static void paint(const char *name, SURFACE *surface, DWORD color) {
    DDSURFACEDESC2 d;
    DWORD y;
    HRESULT hr;
    zero(&d, sizeof d);
    d.size = sizeof d;
    hr = surface->vtbl->lock(surface, NULL, &d, DDLOCK_WAIT, NULL);
    line(name, (DWORD)hr);
    if (hr != DD_OK) {
        return;
    }
    for (y = 0; y < 4; y++) {
        DWORD x;
        DWORD *row = (DWORD *)((BYTE *)d.surface + (LONG)y * d.pitch);
        for (x = 0; x < 8; x++) {
            row[x] = color;
        }
    }
    line("paint.unlock", (DWORD)surface->vtbl->unlock(surface, NULL));
}

/* Flip の旗を一つずつ渡し、答えと、回った後の先頭の面の画素を書く。 */
static void flip_flags(SURFACE *front) {
    static const DWORD FLAGS[] = {0x02u, 0x04u, 0x08u, 0x10u, 0x20u, 0x21u, 0x28u, 0x40u, 0x80u, 0x100u, 0x01000000u, 0x02000000u, 0x03000000u, 0x04000000u, 0x05000000u, 0x06000000u, 0x07000000u, 0x08000000u, 0x80000000u};
    DWORD i;
    for (i = 0; i < sizeof FLAGS / sizeof FLAGS[0]; i++) {
        put("flags=");
        put_hex(FLAGS[i]);
        line(" flip", (DWORD)front->vtbl->flip(front, NULL, FLAGS[i]));
        hash("flags.front", front);
    }
}

/* 面の記述: フラグと caps と裏の面の数。 */
static void desc(const char *name, SURFACE *surface) {
    DDSURFACEDESC2 d;
    zero(&d, sizeof d);
    d.size = sizeof d;
    line(name, (DWORD)surface->vtbl->get_surface_desc(surface, &d));
    put(name);
    put(".flags=");
    put_hex(d.flags);
    put(" caps=");
    put_hex(d.caps.caps);
    put(" backs=");
    put_hex(d.back_buffer_count);
    put("\r\n");
}

/* 連鎖を作る。返すのは先頭。 */
static SURFACE *chain(const char *name, DD *dd, DWORD backs, DWORD caps, DWORD width, DWORD height) {
    DDSURFACEDESC2 d;
    SURFACE *surface = NULL;
    zero(&d, sizeof d);
    d.size = sizeof d;
    d.flags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT | DDSD_BACKBUFFERCOUNT | DDSD_PIXELFORMAT;
    d.width = width;
    d.height = height;
    d.back_buffer_count = backs;
    d.caps.caps = DDSCAPS_FLIP | DDSCAPS_COMPLEX | caps;
    d.format.size = sizeof d.format;
    d.format.flags = DDPF_RGB;
    d.format.bit_count = 32;
    d.format.red_mask = 0x00FF0000u;
    d.format.green_mask = 0x0000FF00u;
    d.format.blue_mask = 0x000000FFu;
    line(name, (DWORD)dd->vtbl->create_surface(dd, &d, &surface, NULL));
    return surface;
}

/* GetAttachedSurface で次の面を辿る。 */
static SURFACE *next(const char *name, SURFACE *surface) {
    SURFACE *attached = NULL;
    DDSCAPS2 caps;
    zero(&caps, sizeof caps);
    caps.caps = DDSCAPS_FLIP;
    line(name, (DWORD)surface->vtbl->get_attached_surface(surface, &caps, &attached));
    put(name);
    put(".got=");
    put_hex(attached != NULL);
    put("\r\n");
    return attached;
}

/* 裏の面が 3 つの連鎖で、目標を指定した Flip が全ての面の画素をどう動かすかを書く。 */
static void flip_targets(DD *dd) {
    SURFACE *ring[4];
    DWORD i;
    DWORD at;
    ring[0] = chain("chain3", dd, 3, DDSCAPS_OFFSCREENPLAIN | DDSCAPS_SYSTEMMEMORY, 8, 4);
    if (ring[0] == NULL) {
        return;
    }
    for (i = 1; i < 4; i++) {
        ring[i] = next("next3", ring[i - 1]);
        if (ring[i] == NULL) {
            return;
        }
    }
    for (at = 1; at < 4; at++) {
        for (i = 0; i < 4; i++) {
            paint("paint3", ring[i], i + 1);
        }
        put("target3=");
        put_hex(at);
        line(" flip", (DWORD)ring[0]->vtbl->flip(ring[0], ring[at], 0));
        for (i = 0; i < 4; i++) {
            hash("target3", ring[i]);
        }
    }
    for (i = 4; i > 1; i--) {
        line("release3.back", (DWORD)ring[i - 1]->vtbl->release(ring[i - 1]));
        line("release3.backb", (DWORD)ring[i - 1]->vtbl->release(ring[i - 1]));
    }
    line("release3.front", (DWORD)ring[0]->vtbl->release(ring[0]));
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

void entry(void) {
    WNDCLASSA wc;
    HWND window;
    DD *dd = NULL;
    SURFACE *front = NULL;
    SURFACE *back1 = NULL;
    SURFACE *back2 = NULL;
    SURFACE *plain = NULL;
    SURFACE *primary_chain = NULL;
    SURFACE *pback = NULL;
    DDSURFACEDESC2 d;
    HRESULT hr;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("ddflip: start\r\n");

    wc.style = 0;
    wc.proc = proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = GetModuleHandleA(NULL);
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = "SakeDdflip";
    line("class", RegisterClassA(&wc) != 0);
    window = CreateWindowExA(0, "SakeDdflip", "ddflip", WS_POPUP, 100, 100, 160, 120, NULL, NULL, GetModuleHandleA(NULL), NULL);
    line("window", window != NULL);

    line("create", (DWORD)DirectDrawCreateEx(NULL, (void **)&dd, &IID_IDirectDraw7, NULL));
    if (dd == NULL) {
        ExitProcess(1);
    }
    line("coop", (DWORD)dd->vtbl->set_cooperative_level(dd, window, DDSCL_NORMAL));

    /* 裏の面が 1 つのオフスクリーンの連鎖。辿る並びと記述。 */
    front = chain("chain1", dd, 1, DDSCAPS_OFFSCREENPLAIN | DDSCAPS_SYSTEMMEMORY, 8, 4);
    if (front != NULL) {
        desc("desc.front", front);
        back1 = next("next.front", front);
        if (back1 != NULL) {
            desc("desc.back", back1);
            next("next.back", back1);
        }
        /* 内容の回転: 先頭と裏を別の色で塗り、Flip すると入れ替わる。 */
        paint("paint.front", front, 0x00112233u);
        if (back1 != NULL) {
            paint("paint.back", back1, 0x00445566u);
        }
        hash("before.front", front);
        if (back1 != NULL) {
            hash("before.back", back1);
        }
        line("flip", (DWORD)front->vtbl->flip(front, NULL, 0));
        line("flipstatus", (DWORD)front->vtbl->get_flip_status(front, 0));
        line("flipstatus1", (DWORD)front->vtbl->get_flip_status(front, 1));
        line("waitvb", (DWORD)dd->vtbl->wait_for_vertical_blank(dd, 0, NULL));
        line("waitvb1", (DWORD)dd->vtbl->wait_for_vertical_blank(dd, 1, NULL));
        line("waitvb2", (DWORD)dd->vtbl->wait_for_vertical_blank(dd, 2, NULL));
        line("waitvb8", (DWORD)dd->vtbl->wait_for_vertical_blank(dd, 8, NULL));
        hash("after.front", front);
        if (back1 != NULL) {
            hash("after.back", back1);
        }
        /* もう一度 Flip すると元に戻る。 */
        line("flip.again", (DWORD)front->vtbl->flip(front, NULL, 0));
        hash("twice.front", front);
        /* 裏の面での Flip は失敗する。 */
        if (back1 != NULL) {
            line("flip.back", (DWORD)back1->vtbl->flip(back1, NULL, 0));
            {
                /* 裏の面は知っている旗なら DDERR_NOTFLIPPABLE を返すので、画素を回さずに全ての桁を調べられる。 */
                DWORD bit;
                for (bit = 0; bit < 32; bit++) {
                    put("back.bit=");
                    put_hex(bit);
                    line(" flip", (DWORD)back1->vtbl->flip(back1, NULL, 1u << bit));
                }
            }
            line("release.back", (DWORD)back1->vtbl->release(back1));
            /* 列挙で増えた参照をもう一度解放する。 */
            line("release.back2", (DWORD)back1->vtbl->release(back1));
        }
        line("release.front", (DWORD)front->vtbl->release(front));
        /* next.back は先頭を返し、先頭の参照を増やした。もう一度解放する。 */
        line("release.front2", (DWORD)front->vtbl->release(front));
    }

    /* 裏の面が 2 つの連鎖: 回転の順と、目標を指定した Flip。 */
    front = chain("chain2", dd, 2, DDSCAPS_OFFSCREENPLAIN | DDSCAPS_SYSTEMMEMORY, 8, 4);
    if (front != NULL) {
        back1 = next("next2.front", front);
        back2 = back1 != NULL ? next("next2.back1", back1) : NULL;
        paint("paint2.front", front, 0x00000001u);
        if (back1 != NULL) {
            paint("paint2.back1", back1, 0x00000002u);
        }
        if (back2 != NULL) {
            paint("paint2.back2", back2, 0x00000003u);
        }
        line("flip2", (DWORD)front->vtbl->flip(front, NULL, 0));
        hash("rot.front", front);
        if (back1 != NULL) {
            hash("rot.back1", back1);
        }
        if (back2 != NULL) {
            hash("rot.back2", back2);
            /* 目標を指定した Flip: 先頭はその面の画素を見せる。 */
            line("flip.target", (DWORD)front->vtbl->flip(front, back2, 0));
            hash("target.front", front);
            /* 目標に先頭自身は指定できない。 */
            line("flip.self", (DWORD)front->vtbl->flip(front, front, 0));
        }
        flip_flags(front);
        if (back2 != NULL) {
            line("release2.back2", (DWORD)back2->vtbl->release(back2));
            line("release2.back2b", (DWORD)back2->vtbl->release(back2));
        }
        if (back1 != NULL) {
            line("release2.back1", (DWORD)back1->vtbl->release(back1));
            line("release2.back1b", (DWORD)back1->vtbl->release(back1));
        }
        line("release2.front", (DWORD)front->vtbl->release(front));
    }

    flip_targets(dd);

    /* 連鎖でない面の Flip は失敗する。 */
    zero(&d, sizeof d);
    d.size = sizeof d;
    d.flags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT | DDSD_PIXELFORMAT;
    d.width = 8;
    d.height = 4;
    d.caps.caps = DDSCAPS_OFFSCREENPLAIN | DDSCAPS_SYSTEMMEMORY;
    d.format.size = sizeof d.format;
    d.format.flags = DDPF_RGB;
    d.format.bit_count = 32;
    d.format.red_mask = 0x00FF0000u;
    d.format.green_mask = 0x0000FF00u;
    d.format.blue_mask = 0x000000FFu;
    line("plain.create", (DWORD)dd->vtbl->create_surface(dd, &d, &plain, NULL));
    if (plain != NULL) {
        line("plain.flip", (DWORD)plain->vtbl->flip(plain, NULL, 0));
        line("plain.flip.unknown", (DWORD)plain->vtbl->flip(plain, NULL, 0x40u));
        line("plain.release", (DWORD)plain->vtbl->release(plain));
    }

    /* 種類の無い連鎖と 3DDEVICE だけの連鎖は DDERR_INVALIDCAPS。 */
    chain("chain.notype", dd, 1, 0, 8, 4);
    chain("chain.3donly", dd, 1, DDSCAPS_3DDEVICE, 8, 4);

    /* 排他でない主面の連鎖は DDERR_NOEXCLUSIVEMODE。 */
    zero(&d, sizeof d);
    d.size = sizeof d;
    d.flags = DDSD_CAPS | DDSD_BACKBUFFERCOUNT;
    d.back_buffer_count = 1;
    d.caps.caps = DDSCAPS_FLIP | DDSCAPS_COMPLEX | DDSCAPS_PRIMARYSURFACE;
    line("chain.primary.normal", (DWORD)dd->vtbl->create_surface(dd, &d, &primary_chain, NULL));

    /* 排他レベルでは主面の連鎖を作って Flip できる。 */
    line("coop.exclusive", (DWORD)dd->vtbl->set_cooperative_level(dd, window, DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN));
    hr = dd->vtbl->create_surface(dd, &d, &primary_chain, NULL);
    line("chain.primary.exclusive", (DWORD)hr);
    if (hr == DD_OK && primary_chain != NULL) {
        pback = next("next.primary", primary_chain);
        paint("paint.primary", primary_chain, 0x00aabbccu);
        if (pback != NULL) {
            paint("paint.pback", pback, 0x00ddeeffu);
        }
        locktest("pexcl.front", primary_chain);
        line("flip.primary", (DWORD)primary_chain->vtbl->flip(primary_chain, NULL, 0));
        locktest("pexcl.flipped", primary_chain);
        {
            static const DWORD FLAGS[] = {0x10u, 0x20u, 0x40u, 0x03000000u, 0x04000000u};
            DWORD i;
            for (i = 0; i < sizeof FLAGS / sizeof FLAGS[0]; i++) {
                put("primary.flags=");
                put_hex(FLAGS[i]);
                line(" flip", (DWORD)primary_chain->vtbl->flip(primary_chain, NULL, FLAGS[i]));
            }
        }
        if (pback != NULL) {
            locktest("pexcl.back", pback);
            line("release.pback", (DWORD)pback->vtbl->release(pback));
            line("release.pback2", (DWORD)pback->vtbl->release(pback));
        }
        line("release.primary", (DWORD)primary_chain->vtbl->release(primary_chain));
    }

    line("release", (DWORD)dd->vtbl->release(dd));
    put("ddflip: done\r\n");
    ExitProcess(42);
}
