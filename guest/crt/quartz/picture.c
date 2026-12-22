/*
 * 映像の側: 復号器の出口のピン (IPin・IMediaSeeking・IQualityControl)、復号器のフィルタ (IBaseFilter)、描き手とつなぐこと、復号した絵を
 * 描き手へ渡すスレッド。
 */

#define VFW_E_NO_ALLOCATOR HR(0x8004020Au)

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
    put_name((WCHAR *)info + 4, L"XForm Out");
    return S_OK;
}
static HRESULT WINAPI out_direction(void *self, DWORD *way) { (void)self; *way = 1; return S_OK; }
static HRESULT WINAPI out_absent(void) {
    CrtUnsupported("IPin", "復号器の出口のピンへの、測っていない方法");
    return E_NOTIMPL;
}
/* 並びは strmif.h の宣言の順。 */
static void *const OUT_TABLE[] = {
    (void *)out_query, (void *)part_add, (void *)part_release, (void *)out_absent, (void *)out_absent, (void *)out_disconnect, (void *)out_connected,
    (void *)out_type, (void *)out_info, (void *)out_direction, (void *)out_absent, (void *)out_absent, (void *)out_absent, (void *)out_absent,
    (void *)out_absent, (void *)out_absent, (void *)out_absent, (void *)out_absent,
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
/* 描き手のピン `pin` に、復号器の出せる形を順に試す。 */
static BOOL connect_picture(void *context, void *pin) {
    MOVIE *movie = context;
    DWORD at;
    for (at = 0; at < OFFERS; at++) {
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
/* 次の絵を復号する。続きが要るなら待つ。終わりは FALSE で `*over` を TRUE に、やめるなら FALSE。 */
static BOOL next_picture(MOVIE *movie, TIME *from, BOOL *over) {
    HANDLE ways[2];
    ways[0] = movie->quit;
    ways[1] = movie->picture_fed;
    for (;;) {
        PROGRESS progress = MpegDecode(movie->stream, from);
        SetEvent(movie->drained);
        if (progress == MADE_ONE) { return TRUE; }
        if (progress == AT_END) { *over = TRUE; return FALSE; }
        if (WaitForMultipleObjects(2, ways, FALSE, INFINITE) == 0) { return FALSE; }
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
    BOOL over = FALSE, first = TRUE;
    PIN_NEW_SEGMENT(movie->target, 0, movie->facts.length, 1.0);
    while (next_picture(movie, &from, &over)) {
        if (!deliver(movie, from, first)) { return 0; }
        first = FALSE;
    }
    if (over) { PIN_END_OF_STREAM(movie->target); }
    return 0;
}
