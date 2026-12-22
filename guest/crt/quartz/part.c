/*
 * 動画の部品のピンとフィルタに共通のこと: 部品の参照の数、名前、出せる型を数え上げるもの (IEnumMediaTypes)、フィルタの面 (IBaseFilter)。
 */

#define VFW_E_NOT_CONNECTED HR(0x80040209u)
#define VFW_E_ALREADY_CONNECTED HR(0x80040204u)
#define VFW_E_TYPE_NOT_ACCEPTED HR(0x8004022Au)

static const GUID IID_IPersist = {0x0000010C, 0, 0, {0xC0, 0, 0, 0, 0, 0, 0, 0x46}};
static const GUID IID_IBaseFilter = STREAM_IID(0x56A86895);
static const GUID IID_IMemInputPin = STREAM_IID(0x56A8689D);
static const GUID IID_IQualityControl = STREAM_IID(0x56A868A5);

static DWORD WINAPI part_add(void *self) { return (DWORD)InterlockedIncrement(&MOVIE_OF(self)->refs); }
/* 部品はグラフと共に消えるので、数だけを数える。 */
static DWORD WINAPI part_release(void *self) { return (DWORD)InterlockedDecrement(&MOVIE_OF(self)->refs); }

/* 名前 `name` を、終わりの 0 まで写す。 */
static void put_name(WCHAR *to, const WCHAR *name) {
    do { *to++ = *name; } while (*name++ != 0);
}
/* 名前 `name` を新しい塊で渡す。 */
static HRESULT give_name(WCHAR **out, const WCHAR *name) {
    DWORD length = 0;
    while (name[length++] != 0) { }
    *out = CoTaskMemAlloc(length * sizeof *name);
    if (*out == NULL) { return E_OUTOFMEMORY; }
    put_name(*out, name);
    return S_OK;
}
/* つないでいないピンの型。 */
static void unconnected_media(MEDIA *type) {
    clear_media(type);
    type->fixed = TRUE;
    type->size = 1;
}

/* ---- IEnumMediaTypes ---- */
/* `at` 番目の型を作るもの。メモリが足りなければ FALSE。 */
typedef BOOL (*MAKER)(const FACTS *facts, DWORD at, MEDIA *type);
typedef struct { void *const *table; LONG refs; void *pin; MAKER make; DWORD count, next; } TYPES;
static HRESULT WINAPI types_absent(void) {
    CrtUnsupported("IEnumMediaTypes", "測っていない方法か使い方");
    return E_NOTIMPL;
}
static DWORD WINAPI types_add(void *self) { return (DWORD)InterlockedIncrement(&((TYPES *)self)->refs); }
static DWORD WINAPI types_release(void *self) {
    TYPES *types = self;
    LONG left = InterlockedDecrement(&types->refs);
    if (left == 0) {
        part_release(types->pin);
        give(types);
    }
    return (DWORD)left;
}
static HRESULT WINAPI types_next(void *self, DWORD count, MEDIA **out, DWORD *got) {
    TYPES *types = self;
    DWORD made = 0;
    if (got == NULL && count != 1) { return types_absent(); }
    for (; made < count && types->next < types->count; made++) {
        MEDIA type;
        if (!types->make(&MOVIE_OF(types->pin)->facts, types->next, &type)) { break; }
        out[made] = new_media(&type);
        free_media(&type);
        if (out[made] == NULL) { break; }
        types->next++;
    }
    if (got != NULL) { *got = made; }
    return made == count ? S_OK : S_FALSE;
}
static HRESULT WINAPI types_skip(void *self, DWORD count) {
    TYPES *types = self;
    BOOL within = count <= types->count - types->next;
    types->next = within ? types->next + count : types->count;
    return within ? S_OK : S_FALSE;
}
static HRESULT WINAPI types_reset(void *self) { ((TYPES *)self)->next = 0; return S_OK; }
static HRESULT WINAPI types_clone(void *self, void **out);
static void *const TYPES_TABLE[] = {(void *)types_absent, (void *)types_add, (void *)types_release, (void *)types_next, (void *)types_skip, (void *)types_reset, (void *)types_clone};
/* ピン `pin` の、`make` の作る `count` 個の型を初めから数え上げるもの。 */
static HRESULT walk_types(void *pin, MAKER make, DWORD count, void **out) {
    TYPES *types = take(sizeof *types);
    *out = types;
    if (types == NULL) { return E_OUTOFMEMORY; }
    types->table = TYPES_TABLE;
    types->refs = 1;
    types->pin = pin;
    types->make = make;
    types->count = count;
    part_add(pin);
    return S_OK;
}
static HRESULT WINAPI types_clone(void *self, void **out) {
    TYPES *types = self;
    HRESULT hr = walk_types(types->pin, types->make, types->count, out);
    if (hr == S_OK) { ((TYPES *)*out)->next = types->next; }
    return hr;
}

/* ---- IBaseFilter ---- */
static HRESULT WINAPI filter_part_absent(void) {
    CrtUnsupported("IBaseFilter", "動画の部品のフィルタへの、測っていない方法か IID");
    return E_NOTIMPL;
}
static HRESULT WINAPI filter_part_query(void *self, const GUID *iid, void **out) {
    *out = NULL;
    if (!same(iid, &IID_IUnknown) && !same(iid, &IID_IPersist) && !same(iid, &IID_IMediaFilter) && !same(iid, &IID_IBaseFilter)) { return filter_part_absent(); }
    part_add(self);
    *out = self;
    return S_OK;
}
/* フィルタの名前とグラフ (FILTER_INFO)。 */
static HRESULT tell_filter(void *self, void *info, const WCHAR *name) {
    void *graph = &MOVIE_OF(self)->graph->face[FACE_BUILDER];
    put_name(info, name);
    *(void **)((BYTE *)info + 256) = graph;
    ADDREF(graph);
    return S_OK;
}
/* ピンの持ち主・向き・名前 (PIN_INFO)。 */
static HRESULT tell_pin(void *self, void *info, PART_KIND filter, DWORD way, const WCHAR *name) {
    *(void **)info = &MOVIE_OF(self)->part[filter];
    part_add(self);
    ((DWORD *)info)[1] = way;
    put_name((WCHAR *)info + 4, name);
    return S_OK;
}
/* 並びは strmif.h の宣言の順。 */
#define FILTER_METHODS(class, info) { \
    (void *)filter_part_query, (void *)part_add, (void *)part_release, (void *)class, (void *)filter_part_absent, (void *)filter_part_absent, \
    (void *)filter_part_absent, (void *)filter_part_absent, (void *)filter_part_absent, (void *)filter_part_absent, (void *)filter_part_absent, \
    (void *)filter_part_absent, (void *)info, (void *)filter_part_absent, (void *)filter_part_absent, \
}
