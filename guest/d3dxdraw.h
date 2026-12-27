/* ID3DXFont の DrawText を呼ぶ共通の道具 (`d3dxdraw.c`・`d3dxjoin.c`)。`d3dxfont.c` の後に取り込む。 */
typedef INT(WINAPI *DRAW_TEXT_A)(void *, void *, const char *, INT, DWORD *, DWORD, DWORD);
typedef INT(WINAPI *DRAW_TEXT_W)(void *, void *, const WCHAR *, INT, DWORD *, DWORD, DWORD);

static void floats(const char *what, const DWORD *values, DWORD count) {
    DWORD i;
    put(what);
    if (values == NULL) {
        put(" null");
    } else {
        for (i = 0; i < count; i++) {
            put(" ");
            put_hex(values[i]);
        }
    }
}

static HRESULT WINAPI sprite_query(void *self, const DWORD *id, void **object) {
    (void)self;
    words("sprite QueryInterface", id, 4);
    *object = NULL;
    return (HRESULT)0x80004002u;
}

static DWORD WINAPI sprite_add_ref(void *self) {
    (void)self;
    put("sprite AddRef\r\n");
    return 2;
}

static DWORD WINAPI sprite_release(void *self) {
    (void)self;
    put("sprite Release\r\n");
    return 1;
}

static HRESULT WINAPI sprite_device(void *self, void **held) {
    (void)self;
    put("sprite GetDevice\r\n");
    *held = &device;
    return 0;
}

static HRESULT WINAPI sprite_get_transform(void *self, DWORD *matrix) {
    DWORD i;
    (void)self;
    put("sprite GetTransform\r\n");
    for (i = 0; i < 16; i++) {
        matrix[i] = i % 5 == 0 ? 0x3F800000u : 0;
    }
    return 0;
}

static HRESULT WINAPI sprite_set_transform(void *self, const DWORD *matrix) {
    (void)self;
    words("sprite SetTransform", matrix, 16);
    return 0;
}

static HRESULT WINAPI sprite_world_view(void *self, const DWORD *world, const DWORD *view) {
    (void)self;
    (void)world;
    (void)view;
    put("sprite SetWorldView\r\n");
    return 0;
}

static HRESULT WINAPI sprite_begin(void *self, DWORD flags) {
    (void)self;
    put("sprite Begin ");
    put_hex(flags);
    put("\r\n");
    return 0;
}

static HRESULT WINAPI sprite_draw(void *self, const Made *texture, const DWORD *source, const DWORD *center,
                                  const DWORD *position, DWORD color) {
    (void)self;
    put("sprite Draw ");
    put_hex(texture != NULL ? texture->number : 0);
    floats(" from", source, 4);
    floats(" center", center, 3);
    floats(" at", position, 3);
    put(" color ");
    put_hex(color);
    put("\r\n");
    return 0;
}

static HRESULT WINAPI sprite_flush(void *self) {
    (void)self;
    put("sprite Flush\r\n");
    return 0;
}

static HRESULT WINAPI sprite_end(void *self) {
    (void)self;
    put("sprite End\r\n");
    return 0;
}

static HRESULT WINAPI sprite_lost(void *self) {
    (void)self;
    put("sprite OnLostDevice\r\n");
    return 0;
}

static HRESULT WINAPI sprite_reset(void *self) {
    (void)self;
    put("sprite OnResetDevice\r\n");
    return 0;
}

static void *const sprite_table[14] = {(void *)sprite_query,         (void *)sprite_add_ref,
                                       (void *)sprite_release,       (void *)sprite_device,
                                       (void *)sprite_get_transform, (void *)sprite_set_transform,
                                       (void *)sprite_world_view,    (void *)sprite_world_view,
                                       (void *)sprite_begin,         (void *)sprite_draw,
                                       (void *)sprite_flush,         (void *)sprite_end,
                                       (void *)sprite_lost,          (void *)sprite_reset};
static void *const *const sprite_object = sprite_table;
#define FAKE ((void *)&sprite_object)

/* 描く矩形。幅と高さを 0 にすると矩形の端を調べる場面になる。 */
typedef struct {
    INT left, top, right, bottom;
} Box;

static const Box WIDE = {10, 20, 300, 200};
static const Box NARROW __attribute__((unused)) = {10, 20, 80, 200};
static const Box SMALL __attribute__((unused)) = {10, 20, 30, 30};

static inline void answered(const char *what, INT height, const DWORD *rect) {
    put(what);
    put(" = ");
    put_hex((DWORD)height);
    put("\r\n");
    if (rect != NULL) {
        words("rect", rect, 4);
    }
}

static inline void drawn(const char *what, void *sprite, const WCHAR *text, INT count, Box box, DWORD flags) {
    DWORD rect[4];
    rect[0] = (DWORD)box.left;
    rect[1] = (DWORD)box.top;
    rect[2] = (DWORD)box.right;
    rect[3] = (DWORD)box.bottom;
    answered(what, METHOD(font, 15, DRAW_TEXT_W)(font, sprite, text, count, rect, flags, 0x80FF4020u), rect);
}

static inline int created_font(INT height, const WCHAR *face) {
    made_count = 0;
    vertex_made = 0;
    block_made = 0;
    index_made = 0;
    font = NULL;
    said("Create", D3DXCreateFontW(&device, height, 0, 400, 1, 0, 1, 0, 0, 0, face, &font));
    return font != NULL;
}
