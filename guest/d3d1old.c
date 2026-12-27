/*
 * IDirect3D の最初の版のうち、ライトとマテリアルの作成、装置の能力と統計とテクスチャの形式の問い合わせ、テクスチャのハンドル。
 * 番地とハンドルの値は書かず、同じかどうかだけを書く。
 */
#include "ddpix.h"
#include "d3dim.h"

static const GUID SOFT_RGB = {0xa4665c60u, 0x2673, 0x11cf, {0xa3, 0x1a, 0x00, 0xaa, 0x00, 0xb9, 0x33, 0x56}};
static const GUID IFACES[5] = {
    {0x4417c146u, 0x33ad, 0x11cf, {0x81, 0x6f, 0x00, 0x00, 0xc0, 0x20, 0x15, 0x6e}},
    {0x93281503u, 0x8cf8, 0x11d0, {0x89, 0xab, 0x00, 0xa0, 0xc9, 0x05, 0x41, 0x29}},
    {0xca9c46f4u, 0xd3c5, 0x11d1, {0xb7, 0x5a, 0x00, 0x60, 0x08, 0x52, 0xb3, 0x12}},
    {0x2cdcd9e0u, 0x25a0, 0x11cf, {0xa3, 0x1a, 0x00, 0xaa, 0x00, 0xb9, 0x33, 0x56}},
    {0x93281502u, 0x8cf8, 0x11d0, {0x89, 0xab, 0x00, 0xa0, 0xc9, 0x05, 0x41, 0x29}},
};
static const struct form COLOR = IS_RGB32;

typedef HRESULT(WINAPI *ONE)(void *, void *);
typedef HRESULT(WINAPI *TWO)(void *, void *, void *);
typedef HRESULT(WINAPI *NONE_)(void *);
typedef HRESULT(WINAPI *RANGE)(void *, DWORD, DWORD);
typedef HRESULT(WINAPI *MAKE)(void *, void **, void *);

static void *root;
static void *device;

static void say(const char *name, HRESULT hr) {
    put("  ");
    put(name);
    word("hr", (DWORD)hr);
}

static void end_line(void) {
    put("\r\n");
}

static void words_of(const DWORD *from, DWORD count) {
    DWORD i;
    for (i = 0; i < count; i++) {
        put(i % 8 == 0 ? "\r\n    " : " ");
        put_hex(from[i]);
    }
}

static void *surface(DWORD caps, DWORD color) {
    struct wanted wanted = {HAS_CAPS | HAS_SIZE | HAS_FORMAT, 16, 16, 0, {caps, 0, 0, 0}, {0, 0, 0, 0, 0, 0, 0}};
    void *made = NULL;
    BYTE *pixels;
    DWORD i;
    HRESULT hr;
    for (i = 0; i < 7; i++) {
        wanted.format[i] = COLOR.format[i];
    }
    hr = make(3, &wanted, &made);
    if (hr != 0) {
        say("surface", hr);
        end_line();
        ExitProcess(1);
    }
    pixels = open_pixels(made);
    for (i = 0; i < 16; i++) {
        store(pixels + i * 4, 4, color + i);
    }
    close_pixels(made);
    return made;
}

static void faces_of(void *object, DWORD first, DWORD count) {
    DWORD i;
    for (i = first; i < first + count; i++) {
        void *face = NULL;
        word("face", i);
        word("hr", (DWORD)((TWO)SLOT(object, 0))(object, (void *)&IFACES[i], &face));
        if (face != NULL) {
            word("same", face == object);
            word("refs", release(face));
        }
    }
}

static void parts(void) {
    void *light = NULL;
    void *material = NULL;
    DWORD set[20] = {80, 0x3f800000u};
    DWORD kept[20] = {80};
    DWORD handle = 0;
    DWORD i;
    say("light", ((MAKE)SLOT(root, 5))(root, &light, NULL));
    if (light != NULL) {
        word("refs", refs(light));
        word("root", refs(root));
        word("release", release(light));
    }
    end_line();
    say("material", ((MAKE)SLOT(root, 6))(root, &material, NULL));
    if (material == NULL) {
        end_line();
        return;
    }
    word("refs", refs(material));
    word("root", refs(root));
    end_line();
    put(" ");
    faces_of(material, 0, 3);
    end_line();
    say("set", ((ONE)SLOT(material, 4))(material, set));
    say("get", ((ONE)SLOT(material, 5))(material, kept));
    words_of(kept, 20);
    end_line();
    say("handle", ((TWO)SLOT(material, 6))(material, device, &handle));
    word("got", handle != 0);
    end_line();
    say("reserve", ((NONE_)SLOT(material, 7))(material));
    say("unreserve", ((NONE_)SLOT(material, 8))(material));
    end_line();
    word("release", release(material));
    end_line();
    (void)i;
}

static void caps(void) {
    static const DWORD SIZES[5][2] = {{172, 172}, {204, 204}, {252, 252}, {0, 172}, {172, 100}};
    DWORD hal[63];
    DWORD hel[63];
    DWORD stats[6] = {24, 7, 7, 7, 7, 7};
    DWORD i;
    DWORD j;
    for (i = 0; i < 5; i++) {
        for (j = 0; j < 63; j++) {
            hal[j] = 0xcdcdcdcdu;
            hel[j] = 0xcdcdcdcdu;
        }
        hal[0] = SIZES[i][0];
        hel[0] = SIZES[i][1];
        say("caps", ((TWO)SLOT(device, 4))(device, hal, hel));
        word("case", i);
        words_of(hal, 63);
        words_of(hel, 63);
        end_line();
    }
    say("stats", ((ONE)SLOT(device, 7))(device, stats));
    words_of(stats, 6);
    stats[0] = 0;
    say("stats0", ((ONE)SLOT(device, 7))(device, stats));
    say("statsnull", ((ONE)SLOT(device, 7))(device, NULL));
    end_line();
}

static DWORD stop_after;
static DWORD visited;

static HRESULT WINAPI listed(const DWORD *desc, void *context) {
    put("  listed");
    word("same", context == &visited);
    words_of(desc, 27);
    end_line();
    visited++;
    return visited == stop_after ? 0 : 1;
}

static void formats(void) {
    for (stop_after = 0; stop_after < 2; stop_after++) {
        visited = 0;
        say("formats", ((TWO)SLOT(device, 14))(device, (void *)listed, &visited));
        word("count", visited);
        end_line();
    }
    say("nocallback", ((TWO)SLOT(device, 14))(device, NULL, &visited));
    end_line();
}

static DWORD handle_of(void *texture) {
    DWORD handle = 0;
    say("handle", ((TWO)SLOT(texture, 4))(texture, device, &handle));
    word("got", handle != 0);
    return handle;
}

static void pixels_of(void *made) {
    BYTE *pixels = open_pixels(made);
    DWORD i;
    for (i = 0; i < 4; i++) {
        put(" ");
        put_hex(load(pixels + i * 4, 4));
    }
    close_pixels(made);
}

static void textures(void) {
    void *first = surface(TEXTURE | SYSTEM, 0x110000u);
    void *second = surface(TEXTURE | SYSTEM, 0x220000u);
    void *a = NULL;
    void *b = NULL;
    void *newer = NULL;
    DWORD one;
    DWORD two;
    DWORD again;
    say("query", ((TWO)SLOT(first, 0))(first, (void *)&IFACES[3], &a));
    say("query", ((TWO)SLOT(second, 0))(second, (void *)&IFACES[3], &b));
    end_line();
    if (a == NULL || b == NULL) {
        return;
    }
    word("refs", refs(first));
    faces_of(a, 3, 2);
    end_line();
    one = handle_of(a);
    two = handle_of(b);
    again = handle_of(a);
    word("stable", one == again);
    word("apart", one != two);
    end_line();
    say("query2", ((TWO)SLOT(first, 0))(first, (void *)&IFACES[4], &newer));
    if (newer != NULL) {
        DWORD other = 0;
        say("handle2", ((TWO)SLOT(newer, 3))(newer, device, &other));
        word("got", other != 0);
        word("release", release(newer));
    }
    end_line();
    say("swap", ((TWO)SLOT(device, 5))(device, a, b));
    end_line();
    again = handle_of(a);
    word("first", again == one);
    word("second", again == two);
    again = handle_of(b);
    word("first", again == one);
    word("second", again == two);
    end_line();
    pixels_of(first);
    pixels_of(second);
    end_line();
    say("load", ((ONE)SLOT(a, 6))(a, b));
    pixels_of(first);
    pixels_of(second);
    end_line();
    say("loadnull", ((ONE)SLOT(a, 6))(a, NULL));
    say("changed", ((RANGE)SLOT(a, 5))(a, 0, 1));
    say("unload", ((NONE_)SLOT(a, 7))(a));
    end_line();
    again = handle_of(a);
    word("kept", again != 0);
    end_line();
    word("a", release(a));
    word("b", release(b));
    word("first", release(first));
    word("second", release(second));
    end_line();
}

void entry(void) {
    void *target;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d1old: start\r\n");
    open_all(OLD);
    say("root", ((CALL3)SLOT(dd[3], 0))(dd[3], &D3DS[0].iid, &root));
    end_line();
    target = surface(PLAIN | SYSTEM | 0x2000, 0);
    say("open", ((CALL3)SLOT(target, 0))(target, &SOFT_RGB, &device));
    end_line();
    parts();
    caps();
    formats();
    textures();
    word("device", release(device));
    word("target", release(target));
    word("root", release(root));
    end_line();
    end_all();
    put("d3d1old: exit\r\n");
    ExitProcess(42);
}
