/*
 * Direct3D の古いインターフェイスの Initialize と、実行バッファの QueryInterface・Validate・Optimize、
 * EvictManagedTextures、IDirect3DTexture2::PaletteChanged の戻り値。番地は書かない。
 */
#include "ddpix.h"
#include "d3dim.h"

static const GUID SOFT_RGB = {0xa4665c60u, 0x2673, 0x11cf, {0xa3, 0x1a, 0x00, 0xaa, 0x00, 0xb9, 0x33, 0x56}};
static const GUID ASKED[5] = {
    {0x00000000u, 0, 0, {0xc0, 0, 0, 0, 0, 0, 0, 0x46}},
    {0x4417c145u, 0x33ad, 0x11cf, {0x81, 0x6f, 0x00, 0x00, 0xc0, 0x20, 0x15, 0x6e}},
    {0x12345678u, 0, 0, {0, 0, 0, 0, 0, 0, 0, 0}},
    {0x2cdcd9e0u, 0x25a0, 0x11cf, {0xa3, 0x1a, 0x00, 0xaa, 0x00, 0xb9, 0x33, 0x56}},
    {0x93281502u, 0x8cf8, 0x11d0, {0x89, 0xab, 0x00, 0xa0, 0xc9, 0x05, 0x41, 0x29}},
};
static const struct form COLOR = IS_RGB32;

typedef HRESULT(WINAPI *ONE)(void *, void *);
typedef HRESULT(WINAPI *TWO)(void *, void *, void *);
typedef HRESULT(WINAPI *NONE_)(void *);
typedef HRESULT(WINAPI *NUMBER)(void *, DWORD);
typedef HRESULT(WINAPI *RANGE)(void *, DWORD, DWORD);
typedef HRESULT(WINAPI *FOUR)(void *, void *, void *, void *, DWORD);
typedef HRESULT(WINAPI *MAKE)(void *, void **, void *);
typedef HRESULT(WINAPI *BUFFER)(void *, void *, void **, void *);

static void say(const char *name, HRESULT hr) {
    put("  ");
    put(name);
    word("hr", (DWORD)hr);
}

static void end_line(void) {
    put("\r\n");
}

void entry(void) {
    struct wanted wanted = {HAS_CAPS | HAS_SIZE | HAS_FORMAT, 16, 16, 0, {PLAIN | SYSTEM | 0x2000, 0, 0, 0}, {0, 0, 0, 0, 0, 0, 0}};
    DWORD desc[5] = {20, 1, 0, 1024, 0};
    DWORD offset = 0;
    void *root = NULL;
    void *third = NULL;
    void *target = NULL;
    void *image = NULL;
    void *device = NULL;
    void *texture = NULL;
    void *newer = NULL;
    void *buffer = NULL;
    void *view = NULL;
    void *material = NULL;
    void *light = NULL;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d1rest: start\r\n");
    open_all(OLD);
    say("root", ((CALL3)SLOT(dd[3], 0))(dd[3], &D3DS[0].iid, &root));
    say("third", ((CALL3)SLOT(dd[1], 0))(dd[1], &D3DS[2].iid, &third));
    end_line();
    for (i = 0; i < 7; i++) {
        wanted.format[i] = COLOR.format[i];
    }
    say("target", make(3, &wanted, &target));
    wanted.caps[0] = TEXTURE | SYSTEM;
    say("image", make(3, &wanted, &image));
    say("device", ((CALL3)SLOT(target, 0))(target, &SOFT_RGB, &device));
    say("texture", ((TWO)SLOT(image, 0))(image, (void *)&ASKED[3], &texture));
    say("texture2", ((TWO)SLOT(image, 0))(image, (void *)&ASKED[4], &newer));
    end_line();
    say("buffer", ((BUFFER)SLOT(device, 6))(device, desc, &buffer, NULL));
    say("view", ((MAKE)SLOT(third, 6))(third, &view, NULL));
    say("material", ((MAKE)SLOT(root, 6))(root, &material, NULL));
    say("light", ((MAKE)SLOT(root, 5))(root, &light, NULL));
    end_line();
    say("root initialize", ((ONE)SLOT(root, 3))(root, (void *)&SOFT_RGB));
    end_line();
    say("texture initialize", ((TWO)SLOT(texture, 3))(texture, device, image));
    end_line();
    say("buffer initialize", ((TWO)SLOT(buffer, 3))(buffer, device, desc));
    end_line();
    say("view initialize", ((ONE)SLOT(view, 3))(view, third));
    end_line();
    say("material initialize", ((ONE)SLOT(material, 3))(material, root));
    end_line();
    say("light initialize", ((ONE)SLOT(light, 3))(light, root));
    end_line();
    for (i = 0; i < 3; i++) {
        void *asked = (void *)1;
        say("buffer query", ((TWO)SLOT(buffer, 0))(buffer, (void *)&ASKED[i], &asked));
        word("got", asked != NULL);
        if (asked != NULL && asked != (void *)1) {
            word("same", asked == buffer);
            word("refs", release(asked));
        }
        end_line();
    }
    say("validate null", ((FOUR)SLOT(buffer, 8))(buffer, NULL, NULL, NULL, 0));
    say("validate", ((FOUR)SLOT(buffer, 8))(buffer, &offset, NULL, NULL, 0));
    word("offset", offset);
    end_line();
    say("optimize", ((NUMBER)SLOT(buffer, 9))(buffer, 0));
    say("optimize one", ((NUMBER)SLOT(buffer, 9))(buffer, 1));
    end_line();
    say("evict", ((NONE_)SLOT(third, 11))(third));
    end_line();
    say("changed", ((RANGE)SLOT(newer, 4))(newer, 0, 1));
    say("changed far", ((RANGE)SLOT(newer, 4))(newer, 300, 7));
    end_line();
    word("light", release(light));
    word("material", release(material));
    word("view", release(view));
    word("buffer", release(buffer));
    word("newer", release(newer));
    word("texture", release(texture));
    word("device", release(device));
    word("image", release(image));
    word("target", release(target));
    word("third", release(third));
    word("root", release(root));
    end_line();
    end_all();
    put("d3d1rest: exit\r\n");
    ExitProcess(42);
}
