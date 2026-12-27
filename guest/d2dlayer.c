/*
 * Direct2D のレイヤー (CreateLayer・PushLayer・PopLayer) の縦断シナリオ。
 *
 * 24 x 16 画素の描画先へレイヤーを重ね、EndDraw の後の画素を書く (前の行と同じ行は =)。中身の範囲、幾何のマスク、濃さ、
 * 不透明度のブラシ、描画先の変換、入れ子、順の誤りを描く。
 */
#include "d2dpaint.h"

#define CONTEXT_PUSH_LAYER1 86
#define BIG 3.402823466e38f

/* D2D1_LAYER_PARAMETERS の 15 語。 */
struct layer_parameters {
    float bounds[4];
    void *mask;
    DWORD antialias;
    float place[6];
    float opacity;
    void *brush;
    DWORD options;
};

static void parameters(struct layer_parameters *made) {
    int i;
    made->bounds[0] = -BIG;
    made->bounds[1] = -BIG;
    made->bounds[2] = BIG;
    made->bounds[3] = BIG;
    made->mask = NULL;
    made->antialias = PER_PRIMITIVE;
    for (i = 0; i < 6; i++) {
        made->place[i] = i == 0 || i == 3 ? 1.0f : 0.0f;
    }
    made->opacity = 1.0f;
    made->brush = NULL;
    made->options = 0;
}

static void push(const struct layer_parameters *how, void *layer) {
    SLOT(CALL2, target, TARGET_PUSH_LAYER)(target, (DWORD)how, (DWORD)layer);
}

static void pop(void) {
    SLOT(CALL0, target, TARGET_POP_LAYER)(target);
}

static void *layer_new(const float *size) {
    void *made = NULL;
    SLOT(CALL2, target, TARGET_CREATE_LAYER)(target, (DWORD)size, (DWORD)&made);
    return made;
}

static void content(void *brush, void *other) {
    rectangle(target, 1.0f, 2.0f, 14.0f, 14.0f, brush);
    rectangle(target, 8.25f, 4.5f, 22.75f, 12.25f, other);
}

static void sized_line(const char *name, void *layer) {
    DWORD got[4];
    fill(got, 4);
    SLOT(CALL1, layer, LAYER_GET_SIZE)(layer, (DWORD)got);
    words(name, got, 3);
}

/* 範囲ごとに重ねた後の、描き終えたレイヤーの大きさと、Flush と二度の重ねでの参照の数。 */
static void sizes(void *brush, void *circle) {
    static const float places[][4] = {
        {2.0f, 3.0f, 12.0f, 9.0f}, {0.5f, 0.5f, 5.5f, 3.5f}, {1.0f, 1.0f, 2.0f, 2.0f}, {0.0f, 0.0f, 13.0f, 5.0f},
        {-5.0f, -5.0f, 40.0f, 30.0f}, {4.0f, 4.0f, 4.0f, 9.0f}, {30.0f, 2.0f, 40.0f, 9.0f}, {0.0f, 0.0f, 24.0f, 16.0f},
    };
    static const float wide[2] = {7.5f, 3.0f};
    struct layer_parameters how;
    void *fresh;
    DWORD i, k;
    for (k = 0; k < 2; k++) {
        for (i = 0; i < sizeof places / sizeof places[0]; i++) {
            parameters(&how);
            how.antialias = k;
            how.bounds[0] = places[i][0];
            how.bounds[1] = places[i][1];
            how.bounds[2] = places[i][2];
            how.bounds[3] = places[i][3];
            fresh = layer_new(NULL);
            start();
            push(&how, fresh);
            content(brush, brush);
            pop();
            line("size.end", end(target));
            sized_line("size.got", fresh);
            release_line("size.release", fresh);
        }
    }
    parameters(&how);
    fresh = layer_new(wide);
    start();
    push(&how, fresh);
    pop();
    line("size.open.end", end(target));
    sized_line("size.open", fresh);
    how.bounds[0] = 1.0f;
    how.bounds[1] = 1.0f;
    how.bounds[2] = 3.0f;
    how.bounds[3] = 2.0f;
    start();
    push(&how, fresh);
    pop();
    line("size.shrunk.end", end(target));
    sized_line("size.shrunk", fresh);
    start();
    push(&how, fresh);
    line("twice.pushed", references(fresh));
    pop();
    line("twice.popped", references(fresh));
    push(&how, fresh);
    line("twice.again", references(fresh));
    pop();
    line("twice.flush", SLOT(CALL2, target, TARGET_FLUSH)(target, 0, 0));
    line("twice.flushed", references(fresh));
    line("twice.end", end(target));
    line("twice.ended", references(fresh));
    release_line("twice.release", fresh);
    parameters(&how);
    for (i = 0; i < 7; i++) {
        fresh = layer_new(wide);
        how.bounds[0] = i == 1 ? 0.0f : 1.0f;
        how.bounds[1] = 1.0f;
        how.bounds[2] = i == 1 ? 13.0f : 3.0f;
        how.bounds[3] = i == 2 ? 11.0f : 2.0f;
        how.mask = NULL;
        if (i >= 3) {
            parameters(&how);
            how.mask = circle;
        }
        if (i == 6) SLOT(CALL2, target, TARGET_SET_DPI)(target, 0x43400000, 0x43400000);
        start();
        if (i == 4) clip(5.0f, 5.0f, 9.0f, 9.0f, PER_PRIMITIVE);
        if (i == 5) transform(target, 0.5f, 0.0f, 0.0f, 0.5f, 2.0f, 1.0f);
        push(&how, fresh);
        pop();
        transform(target, 1.0f, 0.0f, 0.0f, 1.0f, 0.0f, 0.0f);
        if (i == 4) unclip();
        line("size.mixed.end", end(target));
        sized_line("size.mixed", fresh);
        release_line("size.mixed.release", fresh);
        if (i == 6) SLOT(CALL2, target, TARGET_SET_DPI)(target, 0x42c00000, 0x42c00000);
    }
    parameters(&how);
    fresh = layer_new(NULL);
    start();
    push(&how, fresh);
    line("open.flush", SLOT(CALL2, target, TARGET_FLUSH)(target, 0, 0));
    line("open.flushed", references(fresh));
    sized_line("open.flushed.size", fresh);
    pop();
    line("open.popped", references(fresh));
    line("open.end", end(target));
    line("open.ended", references(fresh));
    start();
    push(&how, fresh);
    line("open.unbalanced", end(target));
    line("open.unbalanced.refs", references(fresh));
    start();
    push(&how, fresh);
    push(&how, fresh);
    line("open.twice.refs", references(fresh));
    line("open.twice.end", end(target));
    line("open.twice.ended", references(fresh));
    /* 積んだまま終えたレイヤーを放すと、後の呼び出しで落ちるので放さない。 */
}

/* 一つのレイヤーを重ね、中身を描いて外す。 */
static void layered(const char *name, const struct layer_parameters *how, void *layer, void *brush, void *other) {
    start();
    push(how, layer);
    content(brush, other);
    pop();
    show(name, end(target));
}

/* 参照と大きさが、重ねる、外す、描き終える、次の一枚で、どう変わるか。 */
static void lifetime(void *brush) {
    static const DWORD context_iid[4] = {0xe8f7fe7a, 0x466d191c, 0x569795ad, 0x98a9bd78};
    struct layer_parameters how;
    void *fresh, *context = NULL;
    parameters(&how);
    how.bounds[0] = 2.0f;
    how.bounds[1] = 3.0f;
    how.bounds[2] = 12.0f;
    how.bounds[3] = 9.0f;
    fresh = layer_new(NULL);
    line("life.created", references(fresh));
    start();
    line("life.drawing", references(fresh));
    push(&how, fresh);
    line("life.pushed", references(fresh));
    sized_line("life.pushed.size", fresh);
    pop();
    line("life.popped", references(fresh));
    sized_line("life.popped.size", fresh);
    line("life.end", end(target));
    line("life.ended", references(fresh));
    sized_line("life.ended.size", fresh);
    start();
    line("life.next", references(fresh));
    line("life.next.end", end(target));
    line("life.idle", references(fresh));
    how.options = 2;
    start();
    push(&how, fresh);
    pop();
    line("life.options", end(target));
    how.options = 1;
    start();
    push(&how, fresh);
    content(brush, brush);
    pop();
    show("life.cleartype", end(target));
    how.options = 0;
    how.antialias = 2;
    start();
    push(&how, fresh);
    pop();
    line("life.antialias", end(target));
    how.antialias = 0;
    line("life.context", SLOT(CALL2, target, D3D9_QUERY_INTERFACE)(target, (DWORD)context_iid, (DWORD)&context));
    start();
    SLOT(CALL2, context, CONTEXT_PUSH_LAYER1)(context, (DWORD)&how, (DWORD)fresh);
    content(brush, brush);
    pop();
    show("life.context1", end(target));
    release(context);
    release_line("life.release", fresh);
}

void entry(void) {
    static const float bounds[][4] = {
        {3.0f, 2.0f, 18.0f, 13.0f}, {2.5f, 1.25f, 17.75f, 12.5f}, {10.0f, 8.0f, 4.0f, 3.0f}, {0.0f, 0.0f, 0.0f, 0.0f}, {-5.0f, -5.0f, 40.0f, 30.0f},
    };
    static const float opacities[] = {0.0f, 0.25f, 0.3f, 0.5f, 1.0f, 2.0f, -1.0f};
    static const float ellipse[4] = {12.0f, 8.0f, 9.0f, 6.5f};
    static const float rounded[6] = {3.0f, 2.0f, 20.0f, 14.0f, 5.0f, 4.0f};
    static const float square[4] = {2.5f, 1.25f, 13.0f, 9.5f};
    struct layer_parameters how;
    void *brush, *half, *ink, *layer, *sized, *other_target, *foreign, *circle, *round, *block;
    float size[2];
    DWORD got[4];
    DWORD i, k;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    paint_start("d2dlayer");
    brush = solid(target, 1.0f, 0.0f, 0.0f, 1.0f);
    half = solid(target, 0.0f, 1.0f, 0.0f, 0.5f);
    ink = solid(target, 0.0f, 0.0f, 0.0f, 0.5f);
    line("layer.create", (DWORD)((layer = layer_new(NULL)) != NULL));
    line("layer.refs", references(layer));
    fill(got, 4);
    SLOT(CALL1, layer, LAYER_GET_SIZE)(layer, (DWORD)got);
    words("layer.size", got, 3);
    faces("layer", layer);
    owned("layer", layer);
    size[0] = 7.5f;
    size[1] = 3.0f;
    sized = layer_new(size);
    fill(got, 4);
    SLOT(CALL1, sized, LAYER_GET_SIZE)(sized, (DWORD)got);
    words("layer.sized", got, 3);
    line("circle", SLOT(CALL2, factory, FACTORY_CREATE_ELLIPSE_GEOMETRY)(factory, (DWORD)ellipse, (DWORD)&circle));
    line("round", SLOT(CALL2, factory, FACTORY_CREATE_ROUNDED_RECTANGLE_GEOMETRY)(factory, (DWORD)rounded, (DWORD)&round));
    line("block", SLOT(CALL2, factory, FACTORY_CREATE_RECTANGLE_GEOMETRY)(factory, (DWORD)square, (DWORD)&block));
    for (i = 0; i < sizeof opacities / sizeof opacities[0]; i++) {
        parameters(&how);
        how.opacity = opacities[i];
        layered("layer.opacity", &how, layer, brush, half);
    }
    for (k = 0; k < 2; k++) {
        for (i = 0; i < sizeof bounds / sizeof bounds[0]; i++) {
            parameters(&how);
            how.antialias = k;
            how.bounds[0] = bounds[i][0];
            how.bounds[1] = bounds[i][1];
            how.bounds[2] = bounds[i][2];
            how.bounds[3] = bounds[i][3];
            how.opacity = 0.75f;
            layered("layer.bounds", &how, layer, brush, half);
        }
        parameters(&how);
        how.antialias = k;
        how.mask = circle;
        layered("layer.ellipse", &how, layer, brush, half);
        how.opacity = 0.5f;
        how.mask = round;
        layered("layer.rounded", &how, layer, brush, half);
        how.place[0] = 0.75f;
        how.place[3] = 0.5f;
        how.place[4] = 4.5f;
        how.place[5] = 3.25f;
        layered("layer.moved", &how, layer, brush, half);
        parameters(&how);
        how.antialias = k;
        how.bounds[0] = 4.0f;
        how.bounds[1] = 3.5f;
        how.bounds[2] = 15.25f;
        how.bounds[3] = 11.0f;
        how.mask = circle;
        layered("layer.both", &how, layer, brush, half);
    }
    parameters(&how);
    how.brush = ink;
    layered("layer.brush", &how, layer, brush, half);
    how.opacity = 0.5f;
    how.mask = circle;
    layered("layer.brush.mask", &how, layer, brush, half);
    parameters(&how);
    how.bounds[0] = 1.0f;
    how.bounds[1] = 1.0f;
    how.bounds[2] = 9.5f;
    how.bounds[3] = 6.0f;
    start();
    transform(target, 2.0f, 0.0f, 0.0f, 2.0f, 1.25f, 0.5f);
    push(&how, layer);
    transform(target, 1.0f, 0.0f, 0.0f, 1.0f, 0.0f, 0.0f);
    content(brush, half);
    pop();
    show("layer.transformed", end(target));
    how.mask = circle;
    start();
    transform(target, 0.5f, 0.0f, 0.0f, 0.5f, 2.0f, 1.0f);
    push(&how, layer);
    content(brush, half);
    pop();
    transform(target, 1.0f, 0.0f, 0.0f, 1.0f, 0.0f, 0.0f);
    show("layer.scaled.mask", end(target));
    parameters(&how);
    how.bounds[0] = 2.0f;
    how.bounds[1] = 3.0f;
    how.bounds[2] = 13.0f;
    how.bounds[3] = 10.5f;
    for (i = 0; i < 3; i++) {
        how.mask = i == 0 ? circle : i == 1 ? round : block;
        start();
        transform(target, 0.875f, 0.25f, -0.25f, 0.875f, 3.0f, 0.5f);
        push(&how, layer);
        transform(target, 1.0f, 0.0f, 0.0f, 1.0f, 0.0f, 0.0f);
        content(brush, half);
        pop();
        show("layer.rotated", end(target));
    }
    parameters(&how);
    how.opacity = 0.5f;
    layered("layer.null", &how, NULL, brush, half);
    start();
    push(&how, layer);
    rectangle(target, 1.0f, 2.0f, 14.0f, 14.0f, brush);
    how.mask = circle;
    push(&how, sized);
    rectangle(target, 8.0f, 1.0f, 22.0f, 15.0f, half);
    pop();
    clip(2.0f, 3.0f, 12.0f, 9.0f, PER_PRIMITIVE);
    clear(target, 0.0f, 0.0f, 1.0f, 0.5f);
    unclip();
    pop();
    show("layer.nested", end(target));
    parameters(&how);
    how.opacity = 0.5f;
    start();
    rectangle(target, 1.0f, 2.0f, 14.0f, 14.0f, brush);
    push(&how, layer);
    clear(target, 0.0f, 1.0f, 0.0f, 0.5f);
    pop();
    show("layer.clear", end(target));
    start();
    pop();
    content(brush, half);
    show("layer.pop.nothing", end(target));
    start();
    push(&how, layer);
    content(brush, half);
    show("layer.unbalanced", end(target));
    start();
    content(brush, half);
    push(&how, layer);
    push(&how, layer);
    show("layer.twice", end(target));
    start();
    content(brush, half);
    push(&how, layer);
    rectangle(target, 0.0f, 0.0f, 6.0f, 6.0f, half);
    unclip();
    show("layer.wrong.unclip", end(target));
    start();
    content(brush, half);
    clip(2.0f, 2.0f, 10.0f, 10.0f, ALIASED);
    rectangle(target, 0.0f, 0.0f, 24.0f, 16.0f, half);
    pop();
    show("layer.wrong.pop", end(target));
    start();
    push(&how, layer);
    content(brush, half);
    line("layer.flush", SLOT(CALL2, target, TARGET_FLUSH)(target, 0, 0));
    pop();
    show("layer.flushed", end(target));
    other_target = target_new();
    foreign = NULL;
    SLOT(CALL2, other_target, TARGET_CREATE_LAYER)(other_target, 0, (DWORD)&foreign);
    start();
    push(&how, foreign);
    content(brush, half);
    pop();
    show("layer.foreign", end(target));
    start();
    push(&how, layer);
    release_line("layer.held", layer);
    content(brush, half);
    pop();
    show("layer.released", end(target));
    lifetime(brush);
    sizes(brush, circle);
    release_line("sized.release", sized);
    release_line("foreign.release", foreign);
    release_line("other.release", other_target);
    release(circle);
    release(round);
    release(block);
    release(brush);
    release(half);
    release(ink);
    release_line("target.release", target);
    target_end("d2dlayer");
    ExitProcess(42);
}
