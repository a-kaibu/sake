/*
 * Direct3D 5・6 のビューポート・材料・光のオブジェクト: 参照の数、記述の往復、付け外しの答え。
 */
#include "d3d6.h"

typedef HRESULT(WINAPI *HANDLE_OF)(void *self, DWORD handle);
typedef HRESULT(WINAPI *BACKGROUND)(void *self, DWORD *handle, DWORD *valid);

int _fltused = 0;

static void *views[3];

static void make_views(void) {
    DWORD i;
    for (i = 0; i < 3; i++) {
        say("viewport", ((CALL4)SLOT(root3d, 6))(root3d, &views[i], NULL, NULL));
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

static void read_view(const char *name, void *view, DWORD slot) {
    DWORD got[11];
    DWORD i;
    for (i = 0; i < 11; i++) {
        got[i] = 0x5a5a5a5au;
    }
    got[0] = 44;
    say(name, ((ONE)SLOT(view, slot))(view, got));
    words(got, 11);
    put("\r\n");
}

static void write_views(void *view) {
    DWORD old[11] = {44, 1, 2, 8, 6, 0, 0, 0, 0, 0, 0};
    DWORD new[11] = {44, 2, 1, 6, 8, 0, 0, 0, 0, 0, 0};
    old[5] = bits_of(4.0f);
    old[6] = bits_of(-3.0f);
    old[7] = bits_of(1.5f);
    old[8] = bits_of(2.5f);
    old[9] = bits_of(0.25f);
    old[10] = bits_of(0.75f);
    new[5] = bits_of(-1.5f);
    new[6] = bits_of(0.5f);
    new[7] = bits_of(3.0f);
    new[8] = bits_of(1.25f);
    new[9] = bits_of(-0.5f);
    new[10] = bits_of(2.0f);
    say("set1", ((ONE)SLOT(view, 5))(view, old));
    put("\r\n");
    read_view("get1", view, 4);
    read_view("get2", view, 16);
    say("set2", ((ONE)SLOT(view, 17))(view, new));
    put("\r\n");
    read_view("get1", view, 4);
    read_view("get2", view, 16);
    new[0] = 40;
    say("short", ((ONE)SLOT(view, 17))(view, new));
    new[0] = 44;
    new[3] = 100;
    say("wide", ((ONE)SLOT(view, 17))(view, new));
    put("\r\n");
    read_view("get2", view, 16);
}

static void next_of(void *of, DWORD slot, void *from, DWORD flag) {
    void *got = (void *)0x5a5a5a5a;
    HRESULT hr = ((THREE)SLOT(of, slot))(of, from, &got, flag);
    say("next", hr);
    word("flag", flag);
    word("got", got == NULL ? 0 : got == (void *)0x5a5a5a5a ? 9 : got == views[0] ? 1 : got == views[1] ? 2 : got == views[2] ? 3 : 8);
    if (hr == 0 && got != NULL && got != (void *)0x5a5a5a5a) {
        word("refs", refs(got) - 1);
    }
    put("\r\n");
}

static void views_of(void) {
    void *got = (void *)0x5a5a5a5a;
    make_views();
    read_view("alone1", views[0], 4);
    read_view("alone2", views[0], 16);
    say("none", ((ONE)SLOT(device, at->get_current))(device, &got));
    word("got", got == (void *)0x5a5a5a5a ? 9 : got != NULL);
    say("early", ((ONE)SLOT(device, at->set_current))(device, views[0]));
    held();
    say("delete", ((ONE)SLOT(device, at->delete))(device, views[0]));
    say("add0", ((ONE)SLOT(device, at->add))(device, views[0]));
    say("add1", ((ONE)SLOT(device, at->add))(device, views[1]));
    say("again", ((ONE)SLOT(device, at->add))(device, views[0]));
    held();
    read_view("added2", views[0], 16);
    next_of(device, at->next, NULL, 2);
    next_of(device, at->next, NULL, 4);
    next_of(device, at->next, views[0], 1);
    next_of(device, at->next, views[1], 1);
    held();
    say("current", ((ONE)SLOT(device, at->set_current))(device, views[0]));
    held();
    say("current", ((ONE)SLOT(device, at->set_current))(device, views[0]));
    held();
    say("get", ((ONE)SLOT(device, at->get_current))(device, &got));
    word("got", got == views[0]);
    held();
    release(got);
    write_views(views[0]);
    say("other", ((ONE)SLOT(device, at->set_current))(device, views[1]));
    held();
    say("delete", ((ONE)SLOT(device, at->delete))(device, views[0]));
    held();
    say("delete", ((ONE)SLOT(device, at->delete))(device, views[1]));
    held();
    got = (void *)0x5a5a5a5a;
    say("after", ((ONE)SLOT(device, at->get_current))(device, &got));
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
    say("material", ((CALL4)SLOT(root3d, 5))(root3d, &material, NULL, NULL));
    ((CALL4)SLOT(root3d, 5))(root3d, &lone, NULL, NULL);
    word("refs", refs(material));
    word("root", refs(root3d));
    put("\r\n");
    say("empty", ((ONE)SLOT(material, 4))(material, got));
    words(got, 20);
    put("\r\n");
    say("set", ((ONE)SLOT(material, 3))(material, given));
    say("get", ((ONE)SLOT(material, 4))(material, got));
    words(got, 20);
    put("\r\n");
    given[0] = 76;
    say("short", ((ONE)SLOT(material, 3))(material, given));
    say("handle", ((CALL3)SLOT(material, 5))(material, device, &handle));
    word("some", handle != 0);
    say("handle", ((CALL3)SLOT(material, 5))(material, device, &other));
    word("same", handle == other);
    word("refs", refs(material));
    word("dev", refs(device));
    put("\r\n");
    say("background", ((BACKGROUND)SLOT(views[2], 9))(views[2], &other, &valid));
    word("got", other);
    word("valid", valid);
    say("add", ((ONE)SLOT(device, at->add))(device, views[2]));
    say("set", ((HANDLE_OF)SLOT(views[2], 8))(views[2], handle));
    say("get", ((BACKGROUND)SLOT(views[2], 9))(views[2], &other, &valid));
    word("same", handle == other);
    word("valid", valid);
    word("refs", refs(material));
    say("bad", ((HANDLE_OF)SLOT(views[2], 8))(views[2], 0x7777));
    say("zero", ((HANDLE_OF)SLOT(views[2], 8))(views[2], 0));
    ((ONE)SLOT(device, at->delete))(device, views[2]);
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
    say(name, ((ONE)SLOT(light, 5))(light, got));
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
    say("light", ((CALL4)SLOT(root3d, 4))(root3d, &made_lights[0], NULL, NULL));
    ((CALL4)SLOT(root3d, 4))(root3d, &made_lights[1], NULL, NULL);
    word("refs", refs(made_lights[0]));
    word("root", refs(root3d));
    put("\r\n");
    light_row(made_lights[0], "empty76", 76);
    light_row(made_lights[0], "empty80", 80);
    say("set76", ((ONE)SLOT(made_lights[0], 4))(made_lights[0], given));
    put("\r\n");
    light_row(made_lights[0], "get76", 76);
    light_row(made_lights[0], "get80", 80);
    given[0] = 80;
    given[19] = 3;
    say("set80", ((ONE)SLOT(made_lights[0], 4))(made_lights[0], given));
    put("\r\n");
    light_row(made_lights[0], "get80", 80);
    given[0] = 72;
    say("set72", ((ONE)SLOT(made_lights[0], 4))(made_lights[0], given));
    given[0] = 80;
    given[1] = 0;
    say("kind0", ((ONE)SLOT(made_lights[0], 4))(made_lights[0], given));
    given[1] = 5;
    say("kind5", ((ONE)SLOT(made_lights[0], 4))(made_lights[0], given));
    put("\r\n");
    say("delete", ((ONE)SLOT(views[2], 14))(views[2], made_lights[0]));
    say("add", ((ONE)SLOT(views[2], 13))(views[2], made_lights[0]));
    word("refs", refs(made_lights[0]));
    say("again", ((ONE)SLOT(views[2], 13))(views[2], made_lights[0]));
    say("elsewhere", ((ONE)SLOT(views[1], 13))(views[1], made_lights[0]));
    say("second", ((ONE)SLOT(views[2], 13))(views[2], made_lights[1]));
    put("\r\n");
    for (i = 0; i < 4; i++) {
        static const DWORD FLAGS[4] = {2, 4, 1, 1};
        HRESULT hr;
        got = (void *)0x5a5a5a5a;
        hr = ((THREE)SLOT(views[2], 15))(views[2], i < 2 ? NULL : made_lights[i - 2], &got, FLAGS[i]);
        say("next", hr);
        word("got", got == NULL ? 0 : got == made_lights[0] ? 1 : got == made_lights[1] ? 2 : 9);
        word("refs", refs(made_lights[0]));
        word("refs", refs(made_lights[1]));
        put("\r\n");
    }
    say("delete", ((ONE)SLOT(views[2], 14))(views[2], made_lights[0]));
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
