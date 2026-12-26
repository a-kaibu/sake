/*
 * Direct3D 5・6 のビューポートと光のオブジェクトの QueryInterface と、装置の EnumTextureFormats。
 */
#include "d3d6pix.h"

int _fltused = 0;

typedef HRESULT(WINAPI *FORMATS)(const DWORD *format, void *context);

static const struct known PARTS[] = {
    {"view1", {0x4417c146u, 0x33ad, 0x11cf, {0x81, 0x6f, 0x00, 0x00, 0xc0, 0x20, 0x15, 0x6e}}},
    {"view2", {0x93281500u, 0x8cf8, 0x11d0, {0x89, 0xab, 0x00, 0xa0, 0xc9, 0x05, 0x41, 0x29}}},
    {"view3", {0xb0ab3b61u, 0x33d7, 0x11d1, {0xa9, 0x81, 0x00, 0xc0, 0x4f, 0xd7, 0xb1, 0x74}}},
    {"mat1", {0x4417c144u, 0x33ad, 0x11cf, {0x81, 0x6f, 0x00, 0x00, 0xc0, 0x20, 0x15, 0x6e}}},
    {"mat2", {0x93281503u, 0x8cf8, 0x11d0, {0x89, 0xab, 0x00, 0xa0, 0xc9, 0x05, 0x41, 0x29}}},
    {"mat3", {0xca9c46f4u, 0xd3c5, 0x11d1, {0xb7, 0x5a, 0x00, 0x60, 0x08, 0x52, 0xb3, 0x12}}},
    {"light", {0x4417c142u, 0x33ad, 0x11cf, {0x81, 0x6f, 0x00, 0x00, 0xc0, 0x20, 0x15, 0x6e}}},
    {"unk", {0x00000000u, 0x0000, 0x0000, {0xc0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46}}},
};

static void asked(const char *name, void *object) {
    DWORD i;
    for (i = 0; i < sizeof PARTS / sizeof PARTS[0]; i++) {
        void *got = (void *)0x5a5a5a5a;
        HRESULT hr = ((CALL3)SLOT(object, 0))(object, &PARTS[i].iid, &got);
        say(name, hr);
        put(" ");
        put(PARTS[i].name);
        if (hr != 0) {
            word("out", (DWORD)got);
        } else {
            word("same", got == object);
            word("refs", refs(object));
            word("left", release(got));
        }
        put("\r\n");
    }
}

/* 版 2 は面の記述、版 3 は画素の形式を渡す。 */
static HRESULT WINAPI listed(const DWORD *format, void *context) {
    DWORD count = *(DWORD *)context;
    *(DWORD *)context = count + 1;
    put("    format");
    words(format, format[0] / 4);
    put("\r\n");
    return 1;
}

static HRESULT WINAPI listed_once(const DWORD *format, void *context) {
    (void)format;
    ++*(DWORD *)context;
    return 0;
}

static void formats(void) {
    DWORD count = 0;
    say("formats", DEVICE(enum_texture_formats)(device, (const void *)listed, &count));
    word("count", count);
    count = 0;
    say("formats", DEVICE(enum_texture_formats)(device, (const void *)listed_once, &count));
    word("count", count);
    say("null", DEVICE(enum_texture_formats)(device, NULL, NULL));
    put("\r\n");
}

static void version_of(DWORD version) {
    DWORD i;
    open_version(version, SIDE);
    put(at->name);
    put("\r\n");
    open_view();
    ROOT(create_light)(root3d, &light, NULL);
    asked("view", view);
    asked("light", light);
    formats();
    for (i = 0; i < 2; i++) {
        word("end", release(i == 0 ? view : light));
    }
    close_version();
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d6ask: start\r\n");
    open_all(OLD);
    version_of(0);
    version_of(1);
    end_all();
    put("d3d6ask: exit\r\n");
    ExitProcess(42);
}
