/*
 * Direct3D 11 の遅延コンテキストとコマンドリストの答え: 作成、状態の分かれ方、記録した命令が効く時、
 * FinishCommandList と ExecuteCommandList の状態の戻し方、遅延コンテキストの Map。
 */
#include "d3d11paint.h"

typedef DWORD(WINAPI *MAKE_DEFERRED)(void *device, DWORD flags, void **out);
typedef DWORD(WINAPI *FINISH)(void *context, DWORD restore, void **list);
typedef void(WINAPI *EXECUTE)(void *context, void *list, DWORD restore);
typedef DWORD(WINAPI *ASK_NUMBER)(void *object);
typedef void(WINAPI *GET_NUMBER)(void *context, DWORD *out);
typedef void(WINAPI *GET_DEVICE_CALL)(void *object, void **out);
typedef DWORD(WINAPI *DATA_CALL)(void *context, void *query, void *data, DWORD size, DWORD flags);
typedef void(WINAPI *PLAIN)(void *context);

static const IID CONTEXT1_IID = {0xbb2c6faa, 0xb5fb, 0x4082, {0x8e, 0x6b, 0x38, 0x8b, 0x8c, 0xfa, 0x90, 0xe1}};
static const IID MULTITHREAD10 = {0x9b7e4e00, 0x342c, 0x4106, {0xa1, 0x9f, 0x4f, 0x27, 0x04, 0xf6, 0x89, 0xf0}};
static const IID CHILD_IID = {0x1841e5c8, 0x16b0, 0x489b, {0xbc, 0xc8, 0x44, 0xcf, 0xb0, 0xd5, 0xde, 0xae}};

static void *now, *later;

static void report(const char *name, DWORD value) {
    put(name);
    put_value("v", value);
    done();
}

static DWORD topology(void *of) {
    DWORD got = 0xCCCCCCCC;
    SLOT(GET_NUMBER, of, CONTEXT2_IA_GET_PRIMITIVE_TOPOLOGY)(of, &got);
    return got;
}

static void set_topology(void *of, DWORD value) { SLOT(NUMBER_CALL, of, CONTEXT2_IA_SET_PRIMITIVE_TOPOLOGY)(of, value); }

static void *finish(const char *name, void *of, DWORD restore) {
    void *list = (void *)0x11;
    DWORD hr = SLOT(FINISH, of, CONTEXT2_FINISH_COMMAND_LIST)(of, restore, &list);
    put(name);
    put_value("hr", hr);
    put_value("null", list == NULL);
    put_value("same", list == (void *)0x11);
    done();
    return hr == 0 ? list : NULL;
}

static void run(void *on, void *list, DWORD restore) { SLOT(EXECUTE, on, CONTEXT2_EXECUTE_COMMAND_LIST)(on, list, restore); }

static void *deferred(const char *name, DWORD slot, DWORD flags) {
    void *made = (void *)0x11;
    DWORD hr = SLOT(MAKE_DEFERRED, device, slot)(device, flags, &made);
    put(name);
    put_value("hr", hr);
    put_value("null", made == NULL);
    put_value("same", made == (void *)0x11);
    done();
    return hr == 0 ? made : NULL;
}

/* 先の色で塗った描く先を読む (直ちの文脈)。 */
static void look(const char *name, TARGET *from) {
    void *kept = context;
    context = now;
    show(name, from, 0);
    context = kept;
}

static void paint_on(void *on, TARGET *into, float red, float green, float blue) {
    float color[4] = {red, green, blue, 1.0f};
    SLOT(CLEAR_COLOR, on, CONTEXT2_CLEAR_RENDER_TARGET_VIEW)(on, into->view, color);
}

static void bind_paint(void *on, TARGET *into, void *pixel) {
    static const DWORD STRIDE = sizeof(VERTEX), START = 0;
    float view[6] = {0, 0, 8, 8, 0, 1};
    void *kept = context;
    context = on;
    CTX(ONE_CALL, CONTEXT2_IA_SET_INPUT_LAYOUT)(context, layout);
    CTX(VERTICES_CALL, CONTEXT2_IA_SET_VERTEX_BUFFERS)(context, 0, 1, &vertices, &STRIDE, &START);
    CTX(NUMBER_CALL, CONTEXT2_IA_SET_PRIMITIVE_TOPOLOGY)(context, 4);
    CTX(SHADER_CALL, CONTEXT2_VS_SET_SHADER)(context, pass, NULL, 0);
    CTX(SHADER_CALL, CONTEXT2_PS_SET_SHADER)(context, pixel, NULL, 0);
    CTX(TARGETS_CALL, CONTEXT2_OM_SET_RENDER_TARGETS)(context, 1, &into->view, NULL);
    CTX(RECTS_CALL, CONTEXT2_RS_SET_VIEWPORTS)(context, 1, view);
    context = kept;
}

static void creation(void) {
    void *single = device, *got, *other;
    DWORD level = 0, answer, made, before;
    static const DWORD levels[] = {0xB000};
    /* 一つのスレッドの装置では作れない。 */
    deferred("single", DEVICE3_CREATE_DEFERRED_CONTEXT, 0);
    deferred("single1", DEVICE3_CREATE_DEFERRED_CONTEXT1, 0);
    answer = D3D11CreateDevice(NULL, 5, NULL, 0, levels, 1, 7, &device, &level, &now);
    report("device", answer);
    if (answer != 0) {
        ExitProcess(1);
    }
    context = now;
    before = count(device);
    later = deferred("zero", DEVICE3_CREATE_DEFERRED_CONTEXT, 0);
    report("device.added", count(device) - before);
    report("context.count", count(later));
    deferred("flag1", DEVICE3_CREATE_DEFERRED_CONTEXT, 1);
    made = SLOT(MAKE_DEFERRED, device, DEVICE3_CREATE_DEFERRED_CONTEXT)(device, 0, NULL);
    report("nullout", made);
    for (answer = 0; answer < 3; answer++) {
        static const DWORD slots[] = {DEVICE3_CREATE_DEFERRED_CONTEXT1, DEVICE3_CREATE_DEFERRED_CONTEXT2, DEVICE3_CREATE_DEFERRED_CONTEXT3};
        got = deferred("later.version", slots[answer], 0);
        if (got) {
            report("same.as.first", got == later);
            release(got);
        }
    }
    report("type", SLOT(ASK_NUMBER, later, CONTEXT2_GET_TYPE)(later));
    report("flags", SLOT(ASK_NUMBER, later, CONTEXT2_GET_CONTEXT_FLAGS)(later));
    report("type.immediate", SLOT(ASK_NUMBER, now, CONTEXT2_GET_TYPE)(now));
    other = NULL;
    SLOT(GET_DEVICE_CALL, later, CHILD_DEVICE)(later, &other);
    report("device.same", other == device);
    if (other) {
        release(other);
    }
    ask("context1", later, &CONTEXT1_IID);
    ask("child", later, &CHILD_IID);
    ask("multithread10", later, &MULTITHREAD10);
    ask("immediate.multithread10", now, &MULTITHREAD10);
    release(single);
}

static void states(TARGET *into) {
    void *list;
    report("start.deferred", topology(later));
    set_topology(later, 2);
    set_topology(now, 4);
    report("set.deferred", topology(later));
    report("set.immediate", topology(now));
    list = finish("finish.drop", later, 0);
    report("after.drop", topology(later));
    if (!list) {
        return;
    }
    report("list.count", count(list));
    report("list.flags", SLOT(ASK_NUMBER, list, 7)(list));
    set_topology(now, 4);
    run(now, list, 0);
    report("immediate.after.clear", topology(now));
    set_topology(now, 4);
    run(now, list, 1);
    report("immediate.after.restore", topology(now));
    release(list);
    set_topology(later, 3);
    list = finish("finish.keep", later, 1);
    report("after.keep", topology(later));
    if (list) {
        release(list);
    }
    SLOT(PLAIN, later, CONTEXT2_CLEAR_STATE)(later);
    report("after.clearstate", topology(later));
    /* 直ちの文脈では作れない。 */
    finish("finish.immediate", now, 0);
    (void)into;
}

static void commands(TARGET *into) {
    void *list, *second, *third;
    DWORD view_count;
    paint_on(now, into, 1, 0, 0);
    look("red", into);
    view_count = count(into->view);
    paint_on(later, into, 0, 1, 0);
    report("view.count.recorded", count(into->view) - view_count);
    look("still.red", into);
    list = finish("green", later, 0);
    report("view.count.finished", count(into->view) - view_count);
    look("still.red.finished", into);
    run(now, list, 0);
    look("executed", into);
    paint_on(now, into, 1, 0, 0);
    run(now, list, 0);
    look("executed.again", into);
    /* 遅延コンテキストで実行すると記録される。 */
    third = deferred("other", DEVICE3_CREATE_DEFERRED_CONTEXT, 0);
    set_topology(third, 2);
    run(third, list, 0);
    report("nested.cleared", topology(third));
    set_topology(third, 2);
    run(third, list, 1);
    report("nested.restored", topology(third));
    second = finish("nested", third, 0);
    release(list);
    report("view.count.released", count(into->view) - view_count);
    paint_on(now, into, 1, 0, 0);
    run(now, second, 0);
    look("nested.executed", into);
    release(second);
    release(third);
    /* 何も記録しない列。 */
    list = finish("empty", later, 0);
    paint_on(now, into, 1, 0, 0);
    run(now, list, 0);
    look("empty.executed", into);
    release(list);
}

static void draws(TARGET *into, void *pixel) {
    void *list;
    whole(0, 0, 0, 1, 1, 0, 0);
    paint_on(now, into, 0, 0, 0);
    bind_paint(now, into, pixel);
    /* 結び付けの無い遅延コンテキストの描画は、直ちの文脈の結び付けを使わない。 */
    SLOT(DRAW_CALL, later, CONTEXT2_DRAW)(later, 6, 0);
    list = finish("draw.unbound", later, 0);
    paint_on(now, into, 0, 0, 0);
    run(now, list, 1);
    look("draw.unbound.executed", into);
    release(list);
    SLOT(PLAIN, now, CONTEXT2_CLEAR_STATE)(now);
    bind_paint(later, into, pixel);
    SLOT(DRAW_CALL, later, CONTEXT2_DRAW)(later, 6, 0);
    list = finish("draw.bound", later, 1);
    paint_on(now, into, 0, 0, 0);
    run(now, list, 0);
    look("draw.bound.executed", into);
    release(list);
    /* 残した状態から始まる次の列。 */
    SLOT(DRAW_CALL, later, CONTEXT2_DRAW)(later, 3, 0);
    list = finish("draw.kept", later, 0);
    paint_on(now, into, 0, 0, 0);
    run(now, list, 0);
    look("draw.kept.executed", into);
    release(list);
}

static DWORD read_word(void *source) {
    DWORD desc[6] = {64, USAGE_STAGING, 0, CPU_READ, 0, 0};
    void *staging = NULL;
    MAPPED mapped;
    DWORD value = 0xCCCCCCCC;
    DEV(MAKE_DATA, DEVICE3_CREATE_BUFFER)(device, desc, NULL, &staging);
    SLOT(PAIR_CALL, now, CONTEXT2_COPY_RESOURCE)(now, staging, source);
    if (SLOT(MAP_CALL, now, CONTEXT2_MAP)(now, staging, 0, 1, 0, &mapped) == 0) {
        value = *(DWORD *)mapped.data;
        SLOT(UNMAP_CALL, now, CONTEXT2_UNMAP)(now, staging, 0);
    }
    release(staging);
    return value;
}

static DWORD map_on(const char *name, void *on, void *resource, DWORD type, MAPPED *mapped) {
    DWORD hr;
    mapped->data = (void *)0x11;
    mapped->row = 0x22;
    mapped->depth = 0x33;
    hr = SLOT(MAP_CALL, on, CONTEXT2_MAP)(on, resource, 0, type, 0, mapped);
    put(name);
    put_value("hr", hr);
    put_value("null", mapped->data == NULL);
    put_value("untouched", mapped->data == (void *)0x11);
    put_value("row", mapped->row);
    put_value("depth", mapped->depth);
    done();
    return hr;
}

static void updates(void) {
    DWORD words[16] = {0xAAAA}, plain[6] = {64, USAGE_DEFAULT, BIND_VB, 0, 0, 0}, dynamic[6] = {64, USAGE_DYNAMIC, BIND_VB, CPU_WRITE, 0, 0};
    void *fixed = NULL, *moving = NULL, *list, *copied = NULL;
    INITIAL first = {words, 0, 0};
    MAPPED mapped;
    DEV(MAKE_DATA, DEVICE3_CREATE_BUFFER)(device, plain, &first, &fixed);
    DEV(MAKE_DATA, DEVICE3_CREATE_BUFFER)(device, dynamic, &first, &moving);
    DEV(MAKE_DATA, DEVICE3_CREATE_BUFFER)(device, plain, &first, &copied);
    words[0] = 0x1111;
    SLOT(UPDATE_CALL, later, CONTEXT2_UPDATE_SUBRESOURCE)(later, fixed, 0, NULL, words, 0, 0);
    words[0] = 0x2222;
    SLOT(PAIR_CALL, later, CONTEXT2_COPY_RESOURCE)(later, copied, fixed);
    report("update.before", read_word(fixed));
    list = finish("update", later, 0);
    run(now, list, 0);
    report("update.after", read_word(fixed));
    report("copy.after", read_word(copied));
    release(list);
    map_on("map.read", later, moving, 1, &mapped);
    map_on("map.write", later, moving, 2, &mapped);
    map_on("map.readwrite", later, moving, 3, &mapped);
    map_on("map.nooverwrite.first", later, moving, 5, &mapped);
    map_on("map.default.discard", later, fixed, 4, &mapped);
    if (map_on("map.discard", later, moving, 4, &mapped) == 0) {
        *(DWORD *)mapped.data = 0x3333;
        SLOT(UNMAP_CALL, later, CONTEXT2_UNMAP)(later, moving, 0);
    }
    report("discard.before.execute", read_word(moving));
    if (map_on("map.nooverwrite.after", later, moving, 5, &mapped) == 0) {
        report("nooverwrite.sees", *(DWORD *)mapped.data);
        ((DWORD *)mapped.data)[1] = 0x4444;
        SLOT(UNMAP_CALL, later, CONTEXT2_UNMAP)(later, moving, 0);
    }
    /* 閉じずにもう一度捨てて写す。後で渡した番地が残る。 */
    if (map_on("map.twice.first", later, moving, 4, &mapped) == 0) {
        MAPPED again;
        *(DWORD *)mapped.data = 0x6666;
        if (map_on("map.twice.second", later, moving, 4, &again) == 0) {
            report("twice.same", again.data == mapped.data);
            *(DWORD *)again.data = 0x7777;
        }
        SLOT(UNMAP_CALL, later, CONTEXT2_UNMAP)(later, moving, 0);
    }
    /* 写していないのに閉じる。 */
    SLOT(UNMAP_CALL, later, CONTEXT2_UNMAP)(later, moving, 0);
    list = finish("discard", later, 0);
    map_on("map.nooverwrite.nextlist", later, moving, 5, &mapped);
    run(now, list, 0);
    report("discard.after.execute", read_word(moving));
    release(list);
    /* Unmap しないまま閉じる。 */
    if (map_on("map.open", later, moving, 4, &mapped) == 0) {
        *(DWORD *)mapped.data = 0x5555;
        list = finish("finish.mapped", later, 0);
        if (list) {
            run(now, list, 0);
            report("mapped.after.execute", read_word(moving));
            release(list);
        }
        SLOT(UNMAP_CALL, later, CONTEXT2_UNMAP)(later, moving, 0);
    }
    release(fixed);
    release(moving);
    release(copied);
}

static void textures(void) {
    TEXTURE2 desc = {5, 3, 2, 2, BYTES, 1, 0, USAGE_DYNAMIC, BIND_SRV, CPU_WRITE, 0}, one = {5, 3, 1, 1, BYTES, 1, 0, USAGE_DYNAMIC, BIND_SRV, CPU_WRITE, 0};
    TEXTURE2 staged = {5, 3, 1, 1, BYTES, 1, 0, USAGE_STAGING, 0, CPU_WRITE, 0};
    DWORD words[64] = {0}, constant[6] = {32, USAGE_DYNAMIC, BIND_CB, CPU_WRITE, 0, 0}, held;
    void *moving, *many = NULL, *staging, *blocks = NULL, *list, *copy = NULL, *got = NULL;
    MAPPED mapped;
    DWORD y;
    (void)words;
    DEV(MAKE_DATA, DEVICE3_CREATE_TEXTURE_2D)(device, &desc, NULL, &many);
    report("dynamic.array", many != NULL);
    moving = texture(&one, NULL);
    staging = texture(&staged, NULL);
    DEV(MAKE_DATA, DEVICE3_CREATE_BUFFER)(device, constant, NULL, &blocks);
    map_on("map.staging", later, staging, 4, &mapped);
    map_on("map.constant", later, blocks, 4, &mapped);
    SLOT(UNMAP_CALL, later, CONTEXT2_UNMAP)(later, blocks, 0);
    map_on("map.constant.nooverwrite", later, blocks, 5, &mapped);
    held = count(moving);
    if (map_on("map.texture", later, moving, 4, &mapped) == 0) {
        for (y = 0; y < 5; y++) {
            static const DWORD AT[] = {0, 20, 32, 40, 64};
            *(DWORD *)((unsigned char *)mapped.data + AT[y]) = 0x11111111 * (y + 1);
        }
        SLOT(UNMAP_CALL, later, CONTEXT2_UNMAP)(later, moving, 0);
    }
    report("texture.count.mapped", count(moving) - held);
    list = finish("texture", later, 0);
    report("texture.count.finished", count(moving) - held);
    SLOT(GET_DEVICE_CALL, list, CHILD_DEVICE)(list, &got);
    report("list.device.same", got == device);
    if (got) {
        release(got);
    }
    ask("list.child", list, &CHILD_IID);
    run(now, list, 0);
    staged.cpu = CPU_READ;
    DEV(MAKE_DATA, DEVICE3_CREATE_TEXTURE_2D)(device, &staged, NULL, &copy);
    SLOT(PAIR_CALL, now, CONTEXT2_COPY_RESOURCE)(now, copy, moving);
    if (SLOT(MAP_CALL, now, CONTEXT2_MAP)(now, copy, 0, 1, 0, &mapped) == 0) {
        report("texture.pitch", mapped.row);
        for (y = 0; y < 3; y++) {
            report("texture.row", *(DWORD *)((unsigned char *)mapped.data + y * mapped.row));
        }
        SLOT(UNMAP_CALL, now, CONTEXT2_UNMAP)(now, copy, 0);
    }
    release(list);
    release(moving);
    release(staging);
    release(blocks);
    release(copy);
    if (many) {
        release(many);
    }
}

/* 捨てた装置の参照の数と、列の持つ物の扱い。 */
static void lifetime(void) {
    DWORD desc[6] = {64, USAGE_DEFAULT, BIND_VB, 0, 0, 0}, before, words[16] = {7};
    void *held = NULL, *list;
    before = count(device);
    DEV(MAKE_DATA, DEVICE3_CREATE_BUFFER)(device, desc, NULL, &held);
    SLOT(UPDATE_CALL, later, CONTEXT2_UPDATE_SUBRESOURCE)(later, held, 0, NULL, words, 0, 0);
    report("life.buffer.count", count(held));
    list = finish("life", later, 0);
    report("life.device.added", count(device) - before);
    report("life.release", SLOT(COUNT, held, RELEASE)(held));
    report("life.device.after", count(device) - before);
    run(now, list, 0);
    release(list);
    report("life.device.gone", count(device) - before);
    report("life.context.release", SLOT(COUNT, later, RELEASE)(later));
    report("life.device.last", count(device) - before);
}

static void occlusion(TARGET *into, void *pixel) {
    DWORD desc[2] = {1, 0}, value[2] = {0xCCCCCCCC, 0xCCCCCCCC};
    void *query = NULL, *list;
    DEV(MAKE, DEVICE3_CREATE_QUERY)(device, desc, &query);
    whole(0, 0, 0, 1, 1, 0, 0);
    bind_paint(later, into, pixel);
    SLOT(ONE_CALL, later, CONTEXT2_BEGIN)(later, query);
    SLOT(DRAW_CALL, later, CONTEXT2_DRAW)(later, 6, 0);
    SLOT(ONE_CALL, later, CONTEXT2_END)(later, query);
    list = finish("occlusion", later, 0);
    run(now, list, 0);
    while (SLOT(DATA_CALL, now, CONTEXT2_GET_DATA)(now, query, value, 8, 0) == 1) {
    }
    report("occlusion.samples", value[0]);
    release(list);
    release(query);
}

static void queries(void) {
    DWORD desc[2] = {0, 0}, value = 0xCCCCCCCC;
    void *event = NULL, *list;
    DEV(MAKE, DEVICE3_CREATE_QUERY)(device, desc, &event);
    SLOT(ONE_CALL, later, CONTEXT2_END)(later, event);
    report("data.deferred", SLOT(DATA_CALL, later, CONTEXT2_GET_DATA)(later, event, &value, 4, 0));
    report("data.deferred.value", value);
    SLOT(PLAIN, later, CONTEXT2_FLUSH)(later);
    list = finish("query", later, 0);
    value = 0xCCCCCCCC;
    run(now, list, 0);
    while (SLOT(DATA_CALL, now, CONTEXT2_GET_DATA)(now, event, &value, 4, 0) == 1) {
    }
    report("data.executed", value);
    release(list);
    release(event);
}

void entry(void) {
    TARGET into;
    void *pixel;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d11deferred: start\r\n");
    open_device();
    now = context;
    creation();
    if (!later) {
        ExitProcess(1);
    }
    must("vertex", DEV(MAKE_SHADER, DEVICE3_CREATE_VERTEX_SHADER)(device, VS_PASS, sizeof VS_PASS, NULL, &pass));
    {
        static const ELEMENT ELEMENTS[] = {{"POSITION", 0, FLOATS, 0, 0, 0, 0}, {"TEXCOORD", 0, FLOATS, 0, 16, 0, 0}, {"TEXCOORD", 1, FLOATS, 0, 32, 0, 0}};
        must("layout", DEV(MAKE_LAYOUT, DEVICE3_CREATE_INPUT_LAYOUT)(device, ELEMENTS, 3, VS_PASS, sizeof VS_PASS, &layout));
    }
    vertices = buffer(sizeof corners, BIND_VB);
    pixel = shader(PS_PASS, sizeof PS_PASS);
    into = target(8, 8, BYTES);
    states(&into);
    commands(&into);
    draws(&into, pixel);
    updates();
    textures();
    queries();
    occlusion(&into, pixel);
    lifetime();
    release(into.view);
    release(into.deep_view);
    release(into.memory);
    release(into.deep);
    put("d3d11deferred: end\r\n");
    ExitProcess(42);
}
