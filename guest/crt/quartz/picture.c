/*
 * 映像の側: 復号器の出口のピン (IPin・IMediaSeeking・IQualityControl)、復号器のフィルタ (IBaseFilter)、描き手とつなぐこと、復号した絵を
 * 描き手へ渡すスレッド。
 */

#define VFW_E_NO_ALLOCATOR HR(0x8004020Au)
/* 終わりの後に残る絵を復号器が渡せない。 */
#define VFW_E_LEFT_PICTURES HR(0x80040264u)

static const GUID IID_IPersist = {0x0000010C, 0, 0, {0xC0, 0, 0, 0, 0, 0, 0, 0x46}};
static const GUID IID_IBaseFilter = STREAM_IID(0x56A86895);
static const GUID IID_IMemInputPin = STREAM_IID(0x56A8689D);
static const GUID IID_IQualityControl = STREAM_IID(0x56A868A5);
/* MPEG Video Decoder。 */
static const GUID CLSID_CMpegVideoCodec = {0xFEB50740, 0x7BEF, 0x11CE, {0x9B, 0xD9, 0x00, 0x00, 0xE2, 0x02, 0x59, 0x9C}};

static PART_KIND out_face(const GUID *iid) {
    if (same(iid, &IID_IUnknown) || same(iid, &IID_IPin)) { return PART_OUT; }
    if (same(iid, &IID_IMediaSeeking)) { return PART_OUT_SEEKING; }
    if (same(iid, &IID_IQualityControl)) { return PART_OUT_QUALITY; }
    if (same(iid, &IID_IMemInputPin)) { return PARTS; }
    CrtUnsupported("IPin", "復号器の出口のピンが答えるか測っていない IID");
    return PARTS;
}
static HRESULT WINAPI out_query(void *self, const GUID *iid, void **out) {
    PART_KIND face = out_face(iid);
    *out = NULL;
    if (face == PARTS) { return E_NOINTERFACE; }
    part_add(self);
    *out = &MOVIE_OF(self)->part[face];
    return S_OK;
}
static HRESULT WINAPI out_disconnect(void *self) {
    MOVIE *movie = MOVIE_OF(self);
    if (movie->target == NULL) { return S_FALSE; }
    if (movie->pool != NULL) { POOL_DECOMMIT(movie->pool); RELEASE(movie->pool); movie->pool = NULL; }
    if (movie->input != NULL) { RELEASE(movie->input); movie->input = NULL; }
    RELEASE(movie->target);
    movie->target = NULL;
    free_media(&movie->type);
    return S_OK;
}
static HRESULT WINAPI out_connected(void *self, void **to) {
    *to = MOVIE_OF(self)->target;
    if (*to == NULL) { return VFW_E_NOT_CONNECTED; }
    ADDREF(*to);
    return S_OK;
}
static HRESULT WINAPI out_type(void *self, MEDIA *type) {
    if (MOVIE_OF(self)->target == NULL) { clear_media(type); return VFW_E_NOT_CONNECTED; }
    return copy_media(type, &MOVIE_OF(self)->type) ? S_OK : E_OUTOFMEMORY;
}
/* 名前 `name` を `size` 字の所へ写す。 */
static void put_name(WCHAR *to, const WCHAR *name) {
    do { *to++ = *name; } while (*name++ != 0);
}
static HRESULT WINAPI out_info(void *self, void *info) {
    *(void **)info = &MOVIE_OF(self)->part[PART_DECODER];
    part_add(self);
    ((DWORD *)info)[1] = 1;
    put_name((WCHAR *)info + 4, L"Output");
    return S_OK;
}
static HRESULT WINAPI out_direction(void *self, DWORD *way) { (void)self; *way = 1; return S_OK; }
static HRESULT WINAPI out_id(void *self, WCHAR **id) {
    static const WCHAR NAME[] = L"Out";
    (void)self;
    *id = CoTaskMemAlloc(sizeof NAME);
    if (*id == NULL) { return E_OUTOFMEMORY; }
    copy_bytes(*id, NAME, sizeof NAME);
    return S_OK;
}
/* つないだ形だけを測ってある。 */
static HRESULT WINAPI out_accepts(void *self, const MEDIA *type) {
    const MEDIA *mine = &MOVIE_OF(self)->type;
    BOOL equal = MOVIE_OF(self)->target != NULL && same(&type->major, &mine->major) && same(&type->sub, &mine->sub) && same(&type->format, &mine->format) && type->length == mine->length;
    DWORD i;
    for (i = 0; equal && i < mine->length; i++) { equal = type->data[i] == mine->data[i]; }
    if (!equal) { CrtUnsupported("IPin", "復号器の出口のピンへの、測っていない方法"); }
    return S_OK;
}
/* 復号器の出せる形を数え上げるもの (IEnumMediaTypes)。 */
typedef struct { void *const *table; LONG refs; MOVIE *movie; DWORD next; } TYPES;
static HRESULT WINAPI types_absent(void) {
    CrtUnsupported("IEnumMediaTypes", "測っていない方法か使い方");
    return E_NOTIMPL;
}
static DWORD WINAPI types_add(void *self) { return (DWORD)InterlockedIncrement(&((TYPES *)self)->refs); }
static DWORD WINAPI types_release(void *self) {
    TYPES *types = self;
    LONG left = InterlockedDecrement(&types->refs);
    if (left == 0) {
        part_release(&types->movie->part[PART_OUT]);
        give(types);
    }
    return (DWORD)left;
}
static HRESULT WINAPI types_next(void *self, DWORD count, MEDIA **out, DWORD *got) {
    TYPES *types = self;
    MEDIA type;
    if (count != 1) { return types_absent(); }
    if (got != NULL) { *got = 0; }
    if (types->next == OFFERS) { return S_FALSE; }
    if (!make_offer(&types->movie->facts, types->next, &type)) { return E_OUTOFMEMORY; }
    *out = new_media(&type);
    free_media(&type);
    if (*out == NULL) { return E_OUTOFMEMORY; }
    types->next++;
    if (got != NULL) { *got = 1; }
    return S_OK;
}
static HRESULT WINAPI out_types(void *self, void **out) {
    static void *const TABLE[] = {(void *)types_absent, (void *)types_add, (void *)types_release, (void *)types_next, (void *)types_absent, (void *)types_absent, (void *)types_absent};
    TYPES *types = take(sizeof *types);
    *out = types;
    if (types == NULL) { return E_OUTOFMEMORY; }
    types->table = TABLE;
    types->refs = 1;
    types->movie = MOVIE_OF(self);
    part_add(self);
    return S_OK;
}
static HRESULT WINAPI out_absent(void) {
    CrtUnsupported("IPin", "復号器の出口のピンへの、測っていない方法");
    return E_NOTIMPL;
}
/* 並びは strmif.h の宣言の順。 */
static void *const OUT_TABLE[] = {
    (void *)out_query, (void *)part_add, (void *)part_release, (void *)out_absent, (void *)out_absent, (void *)out_disconnect, (void *)out_connected,
    (void *)out_type, (void *)out_info, (void *)out_direction, (void *)out_id, (void *)out_accepts, (void *)out_types, (void *)out_absent,
    (void *)out_absent, (void *)out_absent, (void *)out_absent, (void *)out_absent,
};

/* ---- 分け手の映像の出口のピン ---- */
static HRESULT WINAPI split_query(void *self, const GUID *iid, void **out) {
    *out = NULL;
    if (!same(iid, &IID_IUnknown) && !same(iid, &IID_IPin)) { CrtUnsupported("IPin", "分け手の出口のピンへの、測っていない方法か IID"); }
    part_add(self);
    *out = self;
    return S_OK;
}
static HRESULT WINAPI split_absent(void) {
    CrtUnsupported("IPin", "分け手の出口のピンへの、測っていない方法か IID");
    return E_NOTIMPL;
}
static void *const SPLIT_TABLE[] = {
    (void *)split_query, (void *)part_add, (void *)part_release, (void *)split_absent, (void *)split_absent, (void *)split_absent, (void *)split_absent,
    (void *)split_absent, (void *)split_absent, (void *)out_direction, (void *)split_absent, (void *)split_absent, (void *)split_absent, (void *)split_absent,
    (void *)split_absent, (void *)split_absent, (void *)split_absent, (void *)split_absent,
};

/* ---- IQualityControl ---- */
static HRESULT WINAPI quality_notify(void *self, void *from, DWORD type, LONG proportion, TIME late, TIME stamp) {
    (void)self; (void)from; (void)type; (void)proportion; (void)late; (void)stamp;
    return S_OK;
}
static HRESULT WINAPI quality_absent(void) {
    CrtUnsupported("IPin", "復号器の出口のピンへの、測っていない方法");
    return E_NOTIMPL;
}
static void *const QUALITY_TABLE[] = {(void *)out_query, (void *)part_add, (void *)part_release, (void *)quality_notify, (void *)quality_absent};

/* ---- 復号器のフィルタ (IBaseFilter) ---- */
static HRESULT WINAPI decoder_query(void *self, const GUID *iid, void **out) {
    *out = NULL;
    if (!same(iid, &IID_IUnknown) && !same(iid, &IID_IPersist) && !same(iid, &IID_IMediaFilter) && !same(iid, &IID_IBaseFilter)) {
        CrtUnsupported("IBaseFilter", "復号器のフィルタへの、測っていない方法か IID");
    }
    part_add(self);
    *out = self;
    return S_OK;
}
static HRESULT WINAPI decoder_class(void *self, GUID *id) { (void)self; *id = CLSID_CMpegVideoCodec; return S_OK; }
static HRESULT WINAPI decoder_info(void *self, void *info) {
    void *graph = &MOVIE_OF(self)->graph->face[FACE_BUILDER];
    put_name(info, L"MPEG Video Decoder");
    *(void **)((BYTE *)info + 256) = graph;
    ADDREF(graph);
    return S_OK;
}
static HRESULT WINAPI decoder_absent(void) {
    CrtUnsupported("IBaseFilter", "復号器のフィルタへの、測っていない方法か IID");
    return E_NOTIMPL;
}
static void *const DECODER_TABLE[] = {
    (void *)decoder_query, (void *)part_add, (void *)part_release, (void *)decoder_class, (void *)decoder_absent, (void *)decoder_absent, (void *)decoder_absent,
    (void *)decoder_absent, (void *)decoder_absent, (void *)decoder_absent, (void *)decoder_absent, (void *)decoder_absent, (void *)decoder_info,
    (void *)decoder_absent, (void *)decoder_absent,
};

/* ---- 描き手とつなぐこと ---- */
/* 描き手の入れ物 (無ければ自分の入れ物) を、一枚の絵の大きさで決めて伝える。 */
static HRESULT agree_pool(MOVIE *movie) {
    PROPS want = {1, 0, 1, 0}, got = {0, 0, 0, 0};
    HRESULT hr;
    INPUT_NEEDS(movie->input, &want);
    want.buffers = 1;
    want.bytes = (LONG)movie->type.size;
    if (want.align == 0) { want.align = 1; }
    if (INPUT_ALLOCATOR(movie->input, &movie->pool) < 0) { movie->pool = make_pool(); }
    if (movie->pool == NULL) { return VFW_E_NO_ALLOCATOR; }
    hr = POOL_SET(movie->pool, &want, &got);
    return hr < 0 ? hr : INPUT_NOTIFY(movie->input, movie->pool, FALSE);
}
/* 描き手のピン `pin` に、分け手の出す形のままで受けるかを試す。 */
static BOOL connect_mpeg(void *context, void *pin) {
    MOVIE *movie = context;
    DWORD at;
    BOOL taken = FALSE;
    for (at = 0; at < MPEG_OFFERS && !taken; at++) {
        MEDIA type;
        if (!make_mpeg_offer(&movie->facts, at, &type)) { return FALSE; }
        taken = PIN_RECEIVE_CONNECTION(pin, &movie->part[PART_SPLIT], &type) >= 0;
        free_media(&type);
    }
    return taken;
}
/* 描き手のピン `pin` に、復号器の出せる形を順に試す。 */
static BOOL connect_picture(void *context, void *pin) {
    MOVIE *movie = context;
    DWORD at;
    for (at = FIRST_TRIED; at < TRIED_END; at++) {
        MEDIA type;
        if (!make_offer(&movie->facts, at, &type)) { return FALSE; }
        movie->type = type;
        if (PIN_RECEIVE_CONNECTION(pin, &movie->part[PART_OUT], &type) >= 0) {
            if (!drawable(at)) { CrtUnsupported("IGraphBuilder::Render", "RGB24・RGB32・YUY2 の他の形で絵を受ける描き手"); }
            movie->target = pin;
            movie->offer = at;
            ADDREF(pin);
            if (QUERY(pin, &IID_IMemInputPin, &movie->input) >= 0 && agree_pool(movie) >= 0) { return TRUE; }
            CrtUnsupported("IGraphBuilder::Render", "入れ物を決められない描き手");
        }
        free_media(&movie->type);
    }
    return FALSE;
}

/* ---- 絵を渡すスレッド ---- */
/* 次の絵を復号する。続きが要るなら待つ。やめるなら WANTS_MORE。 */
static PROGRESS next_picture(MOVIE *movie, TIME *from) {
    HANDLE ways[2];
    ways[0] = movie->quit;
    ways[1] = movie->picture_fed;
    for (;;) {
        PROGRESS progress = MpegDecode(movie->stream, from);
        SetEvent(movie->drained);
        if (progress != WANTS_MORE || WaitForMultipleObjects(2, ways, FALSE, INFINITE) == 0) { return progress; }
    }
}
/* 復号した絵を描き手の標本へ描いて渡す。描き手が続きを受けるなら TRUE。 */
static BOOL deliver(MOVIE *movie, TIME from, BOOL first) {
    TIME to = from + movie->facts.period;
    void *sample = NULL;
    BYTE *data = NULL;
    HRESULT hr;
    if (POOL_BUFFER(movie->pool, &sample) < 0) { return FALSE; }
    SAMPLE_POINTER(sample, &data);
    MpegDraw(movie->stream, picture_bits(movie->offer), data);
    SAMPLE_SET_LENGTH(sample, (LONG)movie->type.size);
    SAMPLE_SET_TIME(sample, &from, &to);
    SAMPLE_SET_SYNC(sample, TRUE);
    SAMPLE_SET_GAP(sample, first);
    hr = INPUT_RECEIVE(movie->input, sample);
    RELEASE(sample);
    return hr == S_OK;
}
static DWORD WINAPI picture_thread(void *parameter) {
    MOVIE *movie = parameter;
    TIME from = 0;
    BOOL first = TRUE;
    PROGRESS progress;
    PIN_NEW_SEGMENT(movie->target, 0, end_of(movie), 1.0);
    while ((progress = next_picture(movie, &from)) == MADE_ONE) {
        if (!deliver(movie, from, first)) { return 0; }
        first = FALSE;
    }
    if (progress == AT_CUT) { announce(movie->graph, EC_STREAM_ERROR_STILLPLAYING, VFW_E_LEFT_PICTURES, 0); }
    if (progress != WANTS_MORE) { PIN_END_OF_STREAM(movie->target); }
    return 0;
}
