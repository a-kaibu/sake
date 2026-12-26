/*
 * Direct3D 5・6 の材料の QueryInterface、ビューポートの背景の深度面、TransformVertices と LightElements。
 */
#include "d3d6pix.h"

int _fltused = 0;

static const struct known PARTS[] = {
    {"mat1", {0x4417c144u, 0x33ad, 0x11cf, {0x81, 0x6f, 0x00, 0x00, 0xc0, 0x20, 0x15, 0x6e}}},
    {"mat2", {0x93281503u, 0x8cf8, 0x11d0, {0x89, 0xab, 0x00, 0xa0, 0xc9, 0x05, 0x41, 0x29}}},
    {"mat3", {0xca9c46f4u, 0xd3c5, 0x11d1, {0xb7, 0x5a, 0x00, 0x60, 0x08, 0x52, 0xb3, 0x12}}},
    {"view3", {0xb0ab3b61u, 0x33d7, 0x11d1, {0xa9, 0x81, 0x00, 0xc0, 0x4f, 0xd7, 0xb1, 0x74}}},
    {"unk", {0x00000000u, 0x0000, 0x0000, {0xc0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46}}},
};

static void asked(void *object) {
    void *held[5];
    DWORD i;
    DWORD j;
    for (i = 0; i < sizeof PARTS / sizeof PARTS[0]; i++) {
        void *got_one = (void *)0x5a5a5a5a;
        HRESULT hr = ((CALL3)SLOT(object, 0))(object, &PARTS[i].iid, &got_one);
        say("ask", hr);
        put(" ");
        put(PARTS[i].name);
        held[i] = NULL;
        if (hr != 0) {
            word("out", (DWORD)got_one);
        } else {
            held[i] = got_one;
            word("same", got_one == object);
            for (j = 0; j < i; j++) {
                if (held[j] == got_one) {
                    word("as", j);
                }
            }
            word("refs", refs(object));
        }
        put("\r\n");
    }
    for (i = 0; i < sizeof PARTS / sizeof PARTS[0]; i++) {
        if (held[i] != NULL) {
            word("left", release(held[i]));
        }
    }
    put("\r\n");
}

/* 深度面の左上の 4 画素と、右下の 1 画素。 */
static void depths(void *depth) {
    const BYTE *pixels = open_pixels(depth);
    DWORD x;
    put("    z");
    for (x = 0; x < 4; x++) {
        put(" ");
        digits(load(pixels + x * 2 + 1, 1));
        digits(load(pixels + x * 2, 1));
    }
    put(" ");
    digits(load(pixels + (SIDE - 1) * got[4] + (SIDE - 1) * 2 + 1, 1));
    digits(load(pixels + (SIDE - 1) * got[4] + (SIDE - 1) * 2, 1));
    put("\r\n");
    close_pixels(depth);
}

static void given(const char *name, void *object) {
    void *out_one = (void *)0x5a5a5a5a;
    DWORD valid = 9;
    say(name, ((CALL3)SLOT(view, at->number == 3 && name[0] == '2' ? 19 : 11))(view, &out_one, &valid));
    word("same", out_one == object);
    word("null", out_one == NULL);
    word("valid", valid);
    if (object != NULL) {
        word("refs", refs(object));
    }
    put("\r\n");
}

static void backgrounds(const DWORD version, void *depth, void *filled) {
    static const DWORD RECT_ALL[4] = {0, 0, SIDE, SIDE};
    BYTE *pixels;
    DWORD x;
    DWORD y;
    say("bare", VIEW(view, clear)(view, 1, RECT_ALL, 2));
    put("\r\n");
    depths(depth);
    given("1get", NULL);
    say("1set", ((CALL2)SLOT(view, 10))(view, NULL));
    put("\r\n");
    say("1set", ((CALL2)SLOT(view, 10))(view, filled));
    word("refs", refs(filled));
    put("\r\n");
    given("1get", filled);
    pixels = open_pixels(filled);
    for (y = 0; y < SIDE; y++) {
        for (x = 0; x < SIDE; x++) {
            store(pixels + y * got[4] + x * 2, 2, 0x1000 + x + y * 0x100);
        }
    }
    close_pixels(filled);
    say("clear", VIEW(view, clear)(view, 1, RECT_ALL, 2));
    put("\r\n");
    depths(depth);
    if (version != 0) {
        say("clear2", VIEW(view, clear2)(view, 1, RECT_ALL, 2, 0, 0.5f, 0));
        put("\r\n");
        depths(depth);
    }
    if (version != 0) {
        say("2set", ((CALL2)SLOT(view, 18))(view, filled));
        word("refs", refs(filled));
        put("\r\n");
        given("2get", filled);
        given("1get", filled);
        say("clear", VIEW(view, clear)(view, 1, RECT_ALL, 2));
        put("\r\n");
        depths(depth);
        say("clear2", VIEW(view, clear2)(view, 1, RECT_ALL, 2, 0, 0.5f, 0));
        put("\r\n");
        depths(depth);
        say("2set", ((CALL2)SLOT(view, 18))(view, NULL));
        put("\r\n");
        given("2get", NULL);
    }
}

/* 二つの面の参照の数。 */
static void both(void *first, void *second) {
    word("first", refs(first));
    word("second", refs(second));
    put("\r\n");
}

/* 背景の深度面を置き換え、外したときの、面の参照の数と Clear。 */
static void swaps(void *depth, void *first, void *second) {
    static const DWORD RECT_ALL[4] = {0, 0, SIDE, SIDE};
    static const struct known OLDEST = {"surface1", {0x6c14db81u, 0xa733, 0x11ce, {0xa5, 0x21, 0x00, 0x20, 0xaf, 0x0b, 0xe5, 0x60}}};
    void *older = NULL;
    void *seen = NULL;
    DWORD valid = 9;
    DWORD i;
    /* 外すときに手放すので、壊れないように参照を足しておく。 */
    for (i = 0; i < 4; i++) {
        ((CALL1)SLOT(first, 1))(first);
        ((CALL1)SLOT(second, 1))(second);
    }
    put("    swaps");
    both(first, second);
    if (at->number == 3) {
        for (i = 0; i < 2; i++) {
            say("2set", ((CALL2)SLOT(view, 18))(view, first));
            both(first, second);
        }
        say("2set", ((CALL2)SLOT(view, 18))(view, second));
        both(first, second);
        say("2get", ((CALL3)SLOT(view, 19))(view, &seen, &valid));
        both(first, second);
        if (seen != NULL) {
            word("left", release(seen));
        }
        say("2set", ((CALL2)SLOT(view, 18))(view, NULL));
        both(first, second);
    }
    for (i = 0; i < 2; i++) {
        say("1set", ((CALL2)SLOT(view, 10))(view, first));
        both(first, second);
    }
    say("1set", ((CALL2)SLOT(view, 10))(view, second));
    both(first, second);
    say("1set", ((CALL2)SLOT(view, 10))(view, NULL));
    both(first, second);
    say("qi", ((CALL3)SLOT(first, 0))(first, &OLDEST.iid, &older));
    word("same", older == first);
    both(first, second);
    say("1set", ((CALL2)SLOT(view, 10))(view, older));
    both(older, first);
    say("clear", VIEW(view, clear)(view, 1, RECT_ALL, 2));
    put("\r\n");
    depths(depth);
    if (at->number == 3) {
        say("2get", ((CALL3)SLOT(view, 19))(view, &seen, &valid));
        word("same", seen == older);
        word("first", seen == first);
        word("valid", valid);
        both(older, first);
    }
    seen = NULL;
    say("1get", ((CALL3)SLOT(view, 11))(view, &seen, &valid));
    word("same", seen == older);
    word("valid", valid);
    both(older, first);
    say("1set", ((CALL2)SLOT(view, 10))(view, NULL));
    both(older, first);
    word("left", release(older));
    put("\r\n");
}

static void transforms(void) {
    static const struct colored FROM[4] = {
        {{-0.75f, -0.75f, 0.0f}, 0, 0xff204080u, 0xff000000u, {0.0f, 0.0f}},
        {{-0.75f, 0.875f, 0.5f}, 0, 0xffe01040u, 0xff000000u, {1.0f, 0.0f}},
        {{2.0f, 0.5f, 1.0f}, 0, 0xff10c0f0u, 0xff000000u, {0.0f, 1.0f}},
        {{0.75f, -0.75f, -0.25f}, 0, 0xfff0f020u, 0xff000000u, {1.0f, 1.0f}},
    };
    DWORD to[32];
    DWORD high[16];
    DWORD data[13];
    DWORD flags;
    DWORD off;
    DWORD i;
    for (flags = 1; flags <= 2; flags++) {
        for (i = 0; i < 32; i++) {
            to[i] = 0x5a5a5a5au;
        }
        for (i = 0; i < 16; i++) {
            high[i] = 0x5a5a5a5au;
        }
        for (i = 0; i < 13; i++) {
            data[i] = 0;
        }
        data[0] = 52;
        data[1] = (DWORD)FROM;
        data[2] = sizeof(struct colored);
        data[3] = (DWORD)to;
        data[4] = 32;
        data[5] = (DWORD)high;
        data[7] = 0xffffffffu;
        off = 9;
        say("transform", VIEW(view, transform_vertices)(view, 4, data, flags, &off));
        word("off", off);
        words(data + 6, 7);
        put("\r\n    to");
        words(to, 32);
        put("\r\n    high");
        words(high, 16);
        put("\r\n");
    }
    for (i = 0; i < 13; i++) {
        data[i] = 0;
    }
    say("light", VIEW(view, light_elements)(view, 0, data));
    put("\r\n");
}

/* 描画先と同じ DirectDraw の深度面。 */
static void *z_surface(void) {
    struct wanted wanted = {HAS_CAPS | HAS_SIZE | HAS_FORMAT, 0, 0, 0, {ZBUFFER | SYSTEM, 0, 0, 0}, {0x400, 0, 16, 0, 0xffff, 0, 0}};
    void *surface = NULL;
    wanted.width = wanted.height = SIDE;
    say("z", make(at->root, &wanted, &surface));
    return surface;
}

/* 範囲の初めの値と、頂点の数と位置を変えて、TransformVertices の範囲と符号を測る。 */
static void extents(void) {
    static const float PLACES[6][3] = {{0.0f, 0.0f, 0.5f}, {0.3f, -0.2f, 0.5f}, {0.95f, 0.95f, 0.5f}, {3.0f, 0.0f, 0.5f}, {0.0f, 3.0f, -1.0f}, {-1.0f, 1.0f, 0.0f}};
    static const DWORD STARTS[2][4] = {{100, 100, (DWORD)-100, (DWORD)-100}, {5, 5, 6, 6}};
    struct colored from[2];
    DWORD to[16];
    DWORD high[8];
    DWORD data[13];
    DWORD flags;
    DWORD off;
    DWORD i;
    DWORD j;
    DWORD k;
    for (i = 0; i < 6; i++) {
        for (j = 0; j < 2; j++) {
            for (flags = 1; flags <= 2; flags++) {
                for (k = 0; k < 2; k++) {
                    from[k].at[0] = PLACES[i][0];
                    from[k].at[1] = PLACES[i][1];
                    from[k].at[2] = PLACES[i][2];
                    from[k].zero = 0;
                    from[k].color = 0xff204080u;
                    from[k].specular = 0xff000000u;
                    from[k].uv[0] = from[k].uv[1] = 0.0f;
                }
                for (k = 0; k < 13; k++) {
                    data[k] = 0;
                }
                data[0] = 52;
                data[1] = (DWORD)from;
                data[2] = sizeof(struct colored);
                data[3] = (DWORD)to;
                data[4] = 32;
                data[5] = (DWORD)high;
                data[6] = 7;
                data[7] = 0xffffffffu;
                data[8] = 0x100;
                for (k = 0; k < 4; k++) {
                    data[9 + k] = STARTS[j][k];
                }
                off = 9;
                say("extent", VIEW(view, transform_vertices)(view, 1, data, flags, &off));
                word("off", off);
                words(data + 6, 7);
                put("\r\n");
            }
        }
    }
}

/* 半端な画面の座標の範囲の丸めと、二つの据え方を混ぜた背景の深度面。 */
static void mixed(void *depth) {
    static const DWORD RECT_ALL[4] = {0, 0, SIDE, SIDE};
    static const float PLACES[4][2] = {{0.3125f, -0.3125f}, {-0.3125f, 0.3125f}, {0.1875f, -0.1875f}, {-0.56640625f, 0.56640625f}};
    static const struct known OLDEST = {"surface1", {0x6c14db81u, 0xa733, 0x11ce, {0xa5, 0x21, 0x00, 0x20, 0xaf, 0x0b, 0xe5, 0x60}}};
    struct colored from;
    DWORD to[8];
    DWORD high[4];
    DWORD data[13];
    DWORD off;
    DWORD flags;
    DWORD i;
    DWORD k;
    void *first;
    void *second;
    void *older = NULL;
    for (i = 0; i < 4; i++) {
        for (flags = 1; flags <= 2; flags++) {
            from.at[0] = PLACES[i][0];
            from.at[1] = PLACES[i][1];
            from.at[2] = 0.5f;
            from.zero = 0;
            from.color = 0xff204080u;
            from.specular = 0xff000000u;
            from.uv[0] = from.uv[1] = 0.0f;
            for (k = 0; k < 13; k++) {
                data[k] = 0;
            }
            data[0] = 52;
            data[1] = (DWORD)&from;
            data[2] = sizeof(struct colored);
            data[3] = (DWORD)to;
            data[4] = 32;
            data[5] = (DWORD)high;
            data[9] = data[10] = 100;
            data[11] = data[12] = (DWORD)-100;
            say("round", VIEW(view, transform_vertices)(view, 1, data, flags, &off));
            words(data + 9, 4);
            put("\r\n");
        }
    }
    first = z_surface();
    second = z_surface();
    /* 外すときに手放すので、壊れないように参照を足しておく。 */
    for (i = 0; i < 4; i++) {
        ((CALL1)SLOT(first, 1))(first);
        ((CALL1)SLOT(second, 1))(second);
    }
    put("    mixed");
    both(first, second);
    say("1set", ((CALL2)SLOT(view, 10))(view, first));
    both(first, second);
    say("clear1", VIEW(view, clear)(view, 1, RECT_ALL, 1));
    say("clear3", VIEW(view, clear)(view, 1, RECT_ALL, 3));
    put("\r\n");
    if (at->number == 3) {
        say("clear21", VIEW(view, clear2)(view, 1, RECT_ALL, 1, 0, 0.5f, 0));
        put("\r\n");
        ((CALL3)SLOT(first, 0))(first, &OLDEST.iid, &older);
        say("1set", ((CALL2)SLOT(view, 10))(view, older));
        both(first, second);
        say("clear2", VIEW(view, clear2)(view, 1, RECT_ALL, 2, 0, 0.5f, 0));
        put("\r\n");
        depths(depth);
        say("2set", ((CALL2)SLOT(view, 18))(view, second));
        word("older", refs(older));
        both(first, second);
        say("1set", ((CALL2)SLOT(view, 10))(view, first));
        both(first, second);
        say("1set", ((CALL2)SLOT(view, 10))(view, NULL));
        both(first, second);
        word("left", release(older));
        put("\r\n");
    }
    say("1set", ((CALL2)SLOT(view, 10))(view, NULL));
    both(first, second);
    for (i = 0; i < 4; i++) {
        release(first);
        release(second);
    }
}

/* 箱を変えたビューポートでの TransformVertices と、受け付けない引数。 */
static void boxes(void) {
    static const DWORD WIDE[11] = {44, 2, 3, 12, 8, 0xc0000000u, 0x3fc00000u, 0x40800000u, 0x40400000u, 0, 0x40000000u};
    static const DWORD USUAL[11] = {44, 0, 0, SIDE, SIDE, 0xbf800000u, 0x3f800000u, 0x40000000u, 0x40000000u, 0, 0x3f800000u};
    static const float PLACES[3][3] = {{-0.75f, 0.5f, 0.5f}, {1.5f, -2.0f, 1.5f}, {3.0f, 0.0f, 0.5f}};
    struct colored from;
    DWORD to[8];
    DWORD high[4];
    DWORD data[13];
    DWORD off;
    DWORD i;
    DWORD k;
    say("box", VIEW(view, set_viewport2)(view, (void *)WIDE));
    put("\r\n");
    for (i = 0; i < 9; i++) {
        DWORD flags = i < 3 ? 1 : i == 3 ? 2 : i == 4 ? 0 : i == 5 ? 3 : i == 6 ? 5 : 1;
        DWORD place = i < 3 ? i : i == 3 ? 1 : 0;
        from.at[0] = PLACES[place][0];
        from.at[1] = PLACES[place][1];
        from.at[2] = PLACES[place][2];
        from.zero = 0;
        from.color = 0xff204080u;
        from.specular = 0xff000000u;
        from.uv[0] = from.uv[1] = 0.0f;
        for (k = 0; k < 13; k++) {
            data[k] = 0;
        }
        for (k = 0; k < 8; k++) {
            to[k] = 0x5a5a5a5au;
        }
        data[0] = i == 7 ? 48 : 52;
        data[1] = (DWORD)&from;
        data[2] = sizeof(struct colored);
        data[3] = (DWORD)to;
        data[4] = 32;
        data[5] = (DWORD)high;
        data[9] = data[10] = 100;
        data[11] = data[12] = (DWORD)-100;
        off = 9;
        say("boxed", VIEW(view, transform_vertices)(view, i == 8 ? 0 : 1, data, flags, &off));
        word("off", off);
        words(data + 6, 7);
        put("\r\n    to");
        words(to, 4);
        put("\r\n    high");
        words(high, 4);
        put("\r\n");
    }
    say("box", VIEW(view, set_viewport2)(view, (void *)USUAL));
    put("\r\n");
}

/* 視野が描画先の一部のビューポートの背景の深度面と、装置に付けていないビューポート。 */
static void partial(void *depth) {
    static const DWORD PART[11] = {44, 4, 6, 8, 8, 0xbf800000u, 0x3f800000u, 0x40000000u, 0x40000000u, 0, 0x3f800000u};
    static const DWORD USUAL[11] = {44, 0, 0, SIDE, SIDE, 0xbf800000u, 0x3f800000u, 0x40000000u, 0x40000000u, 0, 0x3f800000u};
    static const DWORD RECT_ALL[4] = {0, 0, SIDE, SIDE};
    static const struct known OLDEST = {"surface1", {0x6c14db81u, 0xa733, 0x11ce, {0xa5, 0x21, 0x00, 0x20, 0xaf, 0x0b, 0xe5, 0x60}}};
    void *source = z_surface();
    void *older = NULL;
    void *lone = NULL;
    BYTE *pixels;
    DWORD data[13];
    DWORD off = 9;
    DWORD x;
    DWORD y;
    DWORD i;
    pixels = open_pixels(source);
    for (y = 0; y < SIDE; y++) {
        for (x = 0; x < SIDE; x++) {
            store(pixels + y * got[4] + x * 2, 2, 0x2000 + x + y * 0x100);
        }
    }
    close_pixels(source);
    for (i = 0; i < 4; i++) {
        ((CALL1)SLOT(source, 1))(source);
    }
    ((CALL3)SLOT(source, 0))(source, &OLDEST.iid, &older);
    say("part", VIEW(view, set_viewport2)(view, (void *)PART));
    say("bare", VIEW(view, clear)(view, 1, RECT_ALL, 2));
    say("1set", ((CALL2)SLOT(view, 10))(view, older));
    say("clear", VIEW(view, clear)(view, 1, RECT_ALL, 2));
    put("\r\n");
    pixels = open_pixels(depth);
    for (y = 0; y < SIDE; y++) {
        put("   ");
        for (x = 0; x < SIDE; x++) {
            put(" ");
            digits(load(pixels + y * got[4] + x * 2 + 1, 1));
            digits(load(pixels + y * got[4] + x * 2, 1));
        }
        put("\r\n");
    }
    close_pixels(depth);
    say("1set", ((CALL2)SLOT(view, 10))(view, NULL));
    say("part", VIEW(view, set_viewport2)(view, (void *)USUAL));
    release(older);
    for (i = 0; i < 4; i++) {
        release(source);
    }
    ROOT(create_viewport)(root3d, &lone, NULL);
    for (i = 0; i < 13; i++) {
        data[i] = 0;
    }
    data[0] = 52;
    say("lone", VIEW(lone, transform_vertices)(lone, 0, data, 1, &off));
    say("set", VIEW(lone, set_viewport2)(lone, (void *)USUAL));
    say("lone", VIEW(lone, transform_vertices)(lone, 0, data, 1, &off));
    release(lone);
    put("\r\n");
}

static void version_of(DWORD version) {
    void *depth;
    void *filled;
    open_version(version, SIDE);
    put(at->name);
    put("\r\n");
    depth = z_surface();
    filled = z_surface();
    say("attach", ((CALL2)SLOT(target, 3))(target, depth));
    release(device);
    say("device", version == 0 ? ROOT(create_device)(root3d, &SOFT_RGB, target, &device) : (*(const DIRECT3D3VTBL *const *)root3d)->create_device(root3d, &SOFT_RGB, target, &device, NULL));
    put("\r\n");
    open_view();
    ROOT(create_material)(root3d, &material, NULL);
    asked(material);
    backgrounds(version, depth, filled);
    {
        void *other = z_surface();
        void *third = z_surface();
        /* はじめの置き換えは、backgrounds で据えた filled を手放す。 */
        ((CALL1)SLOT(filled, 1))(filled);
        word("filled", refs(filled));
        swaps(depth, third, other);
        word("filled", refs(filled));
        word("end", release(third));
        word("end", release(other));
        put("\r\n");
    }
    transforms();
    extents();
    mixed(depth);
    boxes();
    partial(depth);
    word("end", release(material));
    word("end", release(view));
    close_version();
    word("end", release(filled));
    word("end", release(depth));
    put("\r\n");
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d6part: start\r\n");
    open_all(OLD);
    version_of(0);
    version_of(1);
    end_all();
    put("d3d6part: exit\r\n");
    ExitProcess(42);
}
