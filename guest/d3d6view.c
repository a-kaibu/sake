/*
 * Direct3D 5・6 のビューポート・材料・光のオブジェクト: 参照の数、記述の往復、付け外しの答え。
 */
#include "d3d6.h"

typedef HRESULT(WINAPI *READ)(void *self, const void *view);
typedef HRESULT(WINAPI *NEXT)(void *self, const void *from, const void *got, DWORD flag);

int _fltused = 0;

static void *views[3];

static void make_views(void) {
    DWORD i;
    for (i = 0; i < 3; i++) {
        say("viewport", ROOT(create_viewport)(root3d, &views[i], NULL));
        word("refs", refs(views[i]));
        word("root", refs(root3d));
        put("\r\n");
    }
}

static void held(void) {
    DWORD i;
    for (i = 0; i < 3; i++) {
        word("v", refs(views[i]));
    }
    word("dev", refs(device));
    put("\r\n");
}

static void read_view(const char *name, void *view, READ read) {
    DWORD got[11];
    DWORD i;
    for (i = 0; i < 11; i++) {
        got[i] = 0x5a5a5a5au;
    }
    got[0] = 44;
    /* まだ決めていない視野の答えは、大きさと深度の範囲のほかは Windows の初期化していないスタックなので、書かない。 */
    if (read(view, got) == 0) {
        say(name, 0);
        words(got, 11);
    } else {
        say(name, read(view, got));
        words(got, 1);
        words(got + 9, 2);
    }
    put("\r\n");
}

/* 一つの記述を渡した答えと、その後の二つの形の記述。`first` は SetViewport、ほかは SetViewport2。 */
static void give(void *view, DWORD first, DWORD size, const LONG *box, const float *range) {
    DWORD given[11];
    DWORD i;
    given[0] = size;
    for (i = 0; i < 4; i++) {
        given[1 + i] = (DWORD)box[i];
    }
    for (i = 0; i < 6; i++) {
        given[5 + i] = bits_of(range[i]);
    }
    say(first ? "set1" : "set2", (first ? VIEW(view, set_viewport) : VIEW(view, set_viewport2))(view, given));
    words(given, 11);
    put("\r\n");
    read_view("get1", view, VIEW(view, get_viewport));
    read_view("get2", view, VIEW(view, get_viewport2));
}

static void write_views(void *view) {
    static const struct {
        DWORD first;
        DWORD size;
        LONG box[4];
        float range[6];
    } GIVEN[] = {
        {1, 44, {1, 2, 8, 6}, {4.0f, 3.0f, 1.5f, 2.5f, 0.25f, 0.75f}},
        {0, 44, {2, 1, 6, 8}, {-1.5f, 0.5f, 3.0f, 1.25f, -0.5f, 2.0f}},
        {1, 44, {1, 2, 8, 6}, {4.0f, -3.0f, 1.5f, 2.5f, 0.25f, 0.75f}},
        {1, 44, {1, 2, 8, 6}, {-4.0f, 3.0f, 1.5f, 2.5f, 0.25f, 0.75f}},
        {1, 44, {1, 2, 8, 6}, {0.0f, 3.0f, 1.5f, 2.5f, 0.25f, 0.75f}},
        {1, 44, {1, 2, 8, 6}, {4.0f, 0.0f, 1.5f, 2.5f, 0.25f, 0.75f}},
        {1, 44, {1, 2, 8, 6}, {4.0f, 3.0f, 0.0f, 0.0f, 0.75f, 0.25f}},
        {1, 44, {1, 2, 0, 6}, {4.0f, 3.0f, 1.0f, 1.0f, 0.0f, 1.0f}},
        {1, 44, {1, 2, 16, 6}, {4.0f, 3.0f, 1.0f, 1.0f, 0.0f, 1.0f}},
        {1, 40, {1, 2, 8, 6}, {4.0f, 3.0f, 1.0f, 1.0f, 0.0f, 1.0f}},
        {0, 44, {2, 1, 6, 8}, {-1.0f, 1.0f, -2.0f, 2.0f, 0.0f, 1.0f}},
        {0, 44, {2, 1, 6, 8}, {-1.0f, 1.0f, 2.0f, -2.0f, 0.0f, 1.0f}},
        {0, 44, {2, 1, 6, 8}, {-1.0f, 1.0f, 0.0f, 2.0f, 0.0f, 1.0f}},
        {0, 44, {2, 1, 6, 8}, {-1.0f, 1.0f, 2.0f, 0.0f, 0.0f, 1.0f}},
        {0, 44, {2, 1, 6, 8}, {-1.0f, 1.0f, 2.0f, 2.0f, 1.0f, 0.0f}},
        {0, 44, {2, 1, 6, 8}, {-1.0f, 1.0f, 2.0f, 2.0f, 0.5f, 0.5f}},
        {0, 44, {2, 1, 0, 8}, {-1.0f, 1.0f, 2.0f, 2.0f, 0.0f, 1.0f}},
        {0, 44, {2, 1, 6, 16}, {-1.0f, 1.0f, 2.0f, 2.0f, 0.0f, 1.0f}},
        {0, 44, {-1, 1, 6, 8}, {-1.0f, 1.0f, 2.0f, 2.0f, 0.0f, 1.0f}},
        {0, 40, {2, 1, 6, 8}, {-1.0f, 1.0f, 2.0f, 2.0f, 0.0f, 1.0f}},
    };
    DWORD i;
    for (i = 0; i < sizeof GIVEN / sizeof GIVEN[0]; i++) {
        give(view, GIVEN[i].first, GIVEN[i].size, GIVEN[i].box, GIVEN[i].range);
    }
}

static void next_of(void *of, NEXT next, void *from, DWORD flag) {
    void *got = (void *)0x5a5a5a5a;
    HRESULT hr = next(of, from, &got, flag);
    say("next", hr);
    word("flag", flag);
    word("got", got == NULL ? 0 : got == (void *)0x5a5a5a5a ? 9 : got == views[0] ? 1 : got == views[1] ? 2 : got == views[2] ? 3 : 8);
    if (hr == 0 && got != NULL && got != (void *)0x5a5a5a5a) {
        word("refs", release(got));
    }
    put("\r\n");
}

static void views_of(void) {
    void *got = (void *)0x5a5a5a5a;
    make_views();
    read_view("alone1", views[0], VIEW(views[0], get_viewport));
    read_view("alone2", views[0], VIEW(views[0], get_viewport2));
    give(views[2], 0, 44, (const LONG[4]){0, 0, 16, 16}, (const float[6]){-1.0f, 1.0f, 2.0f, 2.0f, 0.0f, 1.0f});
    say("none", DEVICE(get_current_viewport)(device, &got));
    word("got", got == (void *)0x5a5a5a5a ? 9 : got != NULL);
    say("early", DEVICE(set_current_viewport)(device, views[0]));
    held();
    say("delete", DEVICE(delete_viewport)(device, views[0]));
    say("add0", DEVICE(add_viewport)(device, views[0]));
    say("add1", DEVICE(add_viewport)(device, views[1]));
    say("again", DEVICE(add_viewport)(device, views[0]));
    held();
    read_view("added2", views[0], VIEW(views[0], get_viewport2));
    next_of(device, DEVICE(next_viewport), NULL, 2);
    next_of(device, DEVICE(next_viewport), NULL, 4);
    next_of(device, DEVICE(next_viewport), views[0], 1);
    next_of(device, DEVICE(next_viewport), views[1], 1);
    next_of(device, DEVICE(next_viewport), views[2], 1);
    next_of(device, DEVICE(next_viewport), NULL, 1);
    next_of(device, DEVICE(next_viewport), NULL, 0);
    next_of(device, DEVICE(next_viewport), NULL, 3);
    held();
    say("current", DEVICE(set_current_viewport)(device, views[0]));
    held();
    say("current", DEVICE(set_current_viewport)(device, views[0]));
    held();
    say("get", DEVICE(get_current_viewport)(device, &got));
    word("got", got == views[0]);
    held();
    release(got);
    write_views(views[0]);
    say("other", DEVICE(set_current_viewport)(device, views[1]));
    held();
    say("delete", DEVICE(delete_viewport)(device, views[0]));
    held();
    say("delete", DEVICE(delete_viewport)(device, views[1]));
    held();
    got = (void *)0x5a5a5a5a;
    say("after", DEVICE(get_current_viewport)(device, &got));
    word("got", got == (void *)0x5a5a5a5a ? 9 : got == views[1] ? 2 : got != NULL);
    held();
}

static void materials(void) {
    void *material;
    void *lone;
    DWORD given[20];
    DWORD got[20];
    DWORD handle = 0x5a5a5a5au;
    DWORD other = 0x5a5a5a5au;
    DWORD valid = 0x5a5a5a5au;
    DWORD i;
    for (i = 0; i < 20; i++) {
        given[i] = bits_of((float)i / 16.0f);
        got[i] = 0x5a5a5a5au;
    }
    given[0] = got[0] = 80;
    given[18] = 0;
    given[19] = 16;
    say("material", ROOT(create_material)(root3d, &material, NULL));
    ROOT(create_material)(root3d, &lone, NULL);
    word("refs", refs(material));
    word("root", refs(root3d));
    put("\r\n");
    say("empty", MATERIAL(material, get_material)(material, got));
    words(got, 20);
    put("\r\n");
    say("set", MATERIAL(material, set_material)(material, given));
    say("get", MATERIAL(material, get_material)(material, got));
    words(got, 20);
    put("\r\n");
    given[0] = 76;
    say("short", MATERIAL(material, set_material)(material, given));
    say("handle", MATERIAL(material, get_handle)(material, device, &handle));
    word("some", handle != 0);
    say("handle", MATERIAL(material, get_handle)(material, device, &other));
    word("same", handle == other);
    word("refs", refs(material));
    word("dev", refs(device));
    put("\r\n");
    say("background", VIEW(views[2], get_background)(views[2], &other, &valid));
    word("got", other);
    word("valid", valid);
    say("add", DEVICE(add_viewport)(device, views[2]));
    say("set", VIEW(views[2], set_background)(views[2], handle));
    say("get", VIEW(views[2], get_background)(views[2], &other, &valid));
    word("same", handle == other);
    word("valid", valid);
    word("refs", refs(material));
    say("bad", VIEW(views[2], set_background)(views[2], 0x7777));
    say("zero", VIEW(views[2], set_background)(views[2], 0));
    DEVICE(delete_viewport)(device, views[2]);
    word("lone", release(lone));
    word("release", release(material));
    word("root", refs(root3d));
    put("\r\n");
}

static void light_row(void *light, const char *name, DWORD size) {
    DWORD got[21];
    DWORD i;
    for (i = 0; i < 21; i++) {
        got[i] = 0x5a5a5a5au;
    }
    got[0] = size;
    say(name, ON(LIGHT, light, get_light)(light, got));
    words(got, 21);
    put("\r\n");
}

static void lights(void) {
    void *made_lights[2];
    void *got = (void *)0x5a5a5a5a;
    DWORD given[20];
    DWORD i;
    for (i = 0; i < 20; i++) {
        given[i] = bits_of((float)i / 16.0f);
    }
    given[0] = 76;
    given[1] = 3;
    say("light", ROOT(create_light)(root3d, &made_lights[0], NULL));
    ROOT(create_light)(root3d, &made_lights[1], NULL);
    word("refs", refs(made_lights[0]));
    word("root", refs(root3d));
    put("\r\n");
    light_row(made_lights[0], "empty76", 76);
    light_row(made_lights[0], "empty80", 80);
    say("set76", ON(LIGHT, made_lights[0], set_light)(made_lights[0], given));
    put("\r\n");
    light_row(made_lights[0], "get76", 76);
    light_row(made_lights[0], "get80", 80);
    given[0] = 80;
    given[19] = 3;
    say("set80", ON(LIGHT, made_lights[0], set_light)(made_lights[0], given));
    put("\r\n");
    light_row(made_lights[0], "get80", 80);
    given[0] = 72;
    say("set72", ON(LIGHT, made_lights[0], set_light)(made_lights[0], given));
    given[0] = 80;
    given[1] = 0;
    say("kind0", ON(LIGHT, made_lights[0], set_light)(made_lights[0], given));
    given[1] = 5;
    say("kind5", ON(LIGHT, made_lights[0], set_light)(made_lights[0], given));
    put("\r\n");
    say("delete", VIEW(views[2], delete_light)(views[2], made_lights[0]));
    say("add", VIEW(views[2], add_light)(views[2], made_lights[0]));
    word("refs", refs(made_lights[0]));
    say("again", VIEW(views[2], add_light)(views[2], made_lights[0]));
    say("elsewhere", VIEW(views[1], add_light)(views[1], made_lights[0]));
    say("second", VIEW(views[2], add_light)(views[2], made_lights[1]));
    put("\r\n");
    for (i = 0; i < 4; i++) {
        static const DWORD FLAGS[4] = {2, 4, 1, 1};
        HRESULT hr;
        got = (void *)0x5a5a5a5a;
        hr = VIEW(views[2], next_light)(views[2], i < 2 ? NULL : made_lights[i - 2], &got, FLAGS[i]);
        say("next", hr);
        word("got", got == NULL ? 0 : got == made_lights[0] ? 1 : got == made_lights[1] ? 2 : 9);
        word("refs", refs(made_lights[0]));
        word("refs", refs(made_lights[1]));
        put("\r\n");
    }
    say("delete", VIEW(views[2], delete_light)(views[2], made_lights[0]));
    word("refs", refs(made_lights[0]));
    put("\r\n");
}

static void version_of(DWORD version) {
    DWORD i;
    open_version(version, 16);
    put(at->name);
    word("root", refs(root3d));
    word("target", refs(target));
    word("device", refs(device));
    put("\r\n");
    views_of();
    materials();
    lights();
    for (i = 0; i < 3; i++) {
        word("end", release(views[i]));
    }
    close_version();
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d6view: start\r\n");
    open_all(OLD);
    version_of(0);
    version_of(1);
    put("d3d6view: exit\r\n");
    ExitProcess(42);
}
