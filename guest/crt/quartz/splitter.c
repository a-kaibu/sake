/*
 * 分け手: 入口のピン (IPin)、映像の出口のピン、フィルタ (IBaseFilter)。源とつなぐことと、つなぎを外すこと。
 */

/* MPEG-I Stream Splitter。 */
static const GUID CLSID_MPEG1Splitter = {0x336475D0, 0x942A, 0x11CE, {0xA8, 0x70, 0x00, 0xAA, 0x00, 0x2F, 0xEA, 0xB5}};
static const GUID MEDIATYPE_Stream = STREAM_ID(0xE436EB83);
/* 入口のピンが受ける型の、数え上げる順: システムストリーム、ビデオ CD、映像だけ、音だけ。 */
typedef enum { STREAM_SYSTEM, STREAM_VIDEO_CD, STREAM_VIDEO, STREAM_AUDIO, STREAM_KINDS } STREAM_KIND;
static const GUID STREAM_SUBTYPES[STREAM_KINDS] = {STREAM_ID(0xE436EB84), STREAM_ID(0xE436EB85), STREAM_ID(0xE436EB86), STREAM_ID(0xE436EB87)};

static BOOL make_stream_type(const FACTS *facts, DWORD at, MEDIA *type) {
    (void)facts;
    unconnected_media(type);
    type->major = MEDIATYPE_Stream;
    type->sub = STREAM_SUBTYPES[at];
    type->temporal = TRUE;
    return TRUE;
}
/* 受ける型の番号。受けなければ `STREAM_KINDS`。 */
static DWORD accepted_kind(const MEDIA *type) {
    DWORD at = 0;
    if (!same(&type->major, &MEDIATYPE_Stream)) { return STREAM_KINDS; }
    while (at < STREAM_KINDS && !same(&type->sub, &STREAM_SUBTYPES[at])) { at++; }
    return at;
}

/* ---- 入口のピン ---- */
static HRESULT WINAPI in_query(void *self, const GUID *iid, void **out) {
    PART_KIND face = PARTS;
    *out = NULL;
    if (same(iid, &IID_IUnknown) || same(iid, &IID_IPin)) { face = PART_IN; }
    if (same(iid, &IID_IQualityControl)) { face = PART_IN_QUALITY; }
    if (same(iid, &IID_IMemInputPin)) { face = PART_IN_SAMPLES; }
    if (face == PARTS) { CrtUnsupported("IPin", "分け手のピンへの、測っていない方法か IID"); }
    part_add(self);
    *out = &MOVIE_OF(self)->part[face];
    return S_OK;
}
static HRESULT WINAPI in_receive_connection(void *self, void *from, const MEDIA *type) {
    MOVIE *movie = MOVIE_OF(self);
    PROPS props = READ_PROPS;
    TIME ready = 0;
    POOL *pool;
    HRESULT hr;
    if (from == NULL || type == NULL) { return E_POINTER; }
    if (movie->source != NULL) { return VFW_E_ALREADY_CONNECTED; }
    if (accepted_kind(type) == STREAM_KINDS) { return VFW_E_TYPE_NOT_ACCEPTED; }
    if (accepted_kind(type) != STREAM_SYSTEM) { CrtUnsupported("IGraphBuilder::Render", "MPEG-1 のシステムストリームでない源"); }
    hr = QUERY(from, &IID_IAsyncReader, &movie->reader);
    if (hr < 0) { return hr; }
    pool = make_pool();
    if (pool == NULL) { hr = E_OUTOFMEMORY; } else {
        hr = READER_ALLOCATOR(movie->reader, pool, &props, &movie->reading);
        /* 流すときの標本は、頼んだ大きさでなく一度に読む大きさ。 */
        if (hr >= 0 && movie->reading == pool && pool->props.bytes > (LONG)READ_SIZE) { pool->props.bytes = READ_SIZE; }
        RELEASE(pool);
    }
    if (hr >= 0) { hr = READER_LENGTH(movie->reader, &movie->size, &ready); }
    if (hr >= 0 && (movie->size <= 0 || movie->size > 0x7FFFFFFF || ready != movie->size)) { CrtUnsupported("IGraphBuilder::Render", "2 GiB 以上か、全てが揃っていない源"); }
    if (hr >= 0 && !examine(movie)) { hr = VFW_E_TYPE_NOT_ACCEPTED; }
    if (hr < 0) {
        leave_source(movie);
        return hr;
    }
    if (!copy_media(&movie->given, type)) {
        leave_source(movie);
        return E_OUTOFMEMORY;
    }
    movie->source = from;
    ADDREF(from);
    return S_OK;
}
/* 源の面を放す。 */
static void leave_source(MOVIE *movie) {
    if (movie->reading != NULL) { RELEASE(movie->reading); movie->reading = NULL; }
    if (movie->reader != NULL) { RELEASE(movie->reader); movie->reader = NULL; }
    if (movie->source != NULL) { RELEASE(movie->source); movie->source = NULL; }
    free_media(&movie->given);
}
static HRESULT WINAPI in_disconnect(void *self) {
    MOVIE *movie = MOVIE_OF(self);
    if (movie->source == NULL) { return S_FALSE; }
    leave_source(movie);
    return S_OK;
}
static HRESULT WINAPI in_connected(void *self, void **to) {
    *to = MOVIE_OF(self)->source;
    if (*to == NULL) { return VFW_E_NOT_CONNECTED; }
    ADDREF(*to);
    return S_OK;
}
static HRESULT WINAPI in_direction(void *self, DWORD *way) { (void)self; *way = 0; return S_OK; }
static HRESULT WINAPI in_type(void *self, MEDIA *type) {
    if (MOVIE_OF(self)->source == NULL) { unconnected_media(type); return VFW_E_NOT_CONNECTED; }
    return copy_media(type, &MOVIE_OF(self)->given) ? S_OK : E_OUTOFMEMORY;
}
static HRESULT WINAPI in_info(void *self, void *info) { return tell_pin(self, info, PART_SPLITTER, 0, L"Input"); }
static HRESULT WINAPI in_id(void *self, WCHAR **id) { (void)self; return give_name(id, L"Input"); }
static HRESULT WINAPI in_accepts(void *self, const MEDIA *type) { (void)self; return accepted_kind(type) == STREAM_KINDS ? S_FALSE : S_OK; }
static HRESULT WINAPI in_types(void *self, void **out) { return walk_types(self, make_stream_type, STREAM_KINDS, out); }
static HRESULT WINAPI in_absent(void) {
    CrtUnsupported("IPin", "分け手のピンへの、測っていない方法か IID");
    return E_NOTIMPL;
}
/* 並びは strmif.h の宣言の順。 */
static void *const IN_TABLE[] = {
    (void *)in_query, (void *)part_add, (void *)part_release, (void *)in_absent, (void *)in_receive_connection, (void *)in_disconnect, (void *)in_connected,
    (void *)in_type, (void *)in_info, (void *)in_direction, (void *)in_id, (void *)in_accepts, (void *)in_types, (void *)in_absent,
    (void *)in_absent, (void *)in_absent, (void *)in_absent, (void *)in_absent,
};
/* 入口のピンが答える IQualityControl (5 つ) と IMemInputPin (9 つ) の面。方法は測っていない。 */
static void *const IN_ABSENT_TABLE[] = {
    (void *)in_query, (void *)part_add, (void *)part_release, (void *)in_absent, (void *)in_absent, (void *)in_absent, (void *)in_absent, (void *)in_absent, (void *)in_absent,
};

/* ---- 分け手の映像の出口のピン ---- */
static HRESULT WINAPI split_query(void *self, const GUID *iid, void **out) {
    *out = NULL;
    if (!same(iid, &IID_IUnknown) && !same(iid, &IID_IPin)) { CrtUnsupported("IPin", "分け手のピンへの、測っていない方法か IID"); }
    part_add(self);
    *out = self;
    return S_OK;
}
static HRESULT WINAPI split_direction(void *self, DWORD *way) { (void)self; *way = 1; return S_OK; }
static void *const SPLIT_TABLE[] = {
    (void *)split_query, (void *)part_add, (void *)part_release, (void *)in_absent, (void *)in_absent, (void *)in_absent, (void *)in_absent,
    (void *)in_absent, (void *)in_absent, (void *)split_direction, (void *)in_absent, (void *)in_absent, (void *)in_absent, (void *)in_absent,
    (void *)in_absent, (void *)in_absent, (void *)in_absent, (void *)in_absent,
};

/* ---- 分け手のフィルタ (IBaseFilter) ---- */
static HRESULT WINAPI splitter_class(void *self, GUID *id) { (void)self; *id = CLSID_MPEG1Splitter; return S_OK; }
static HRESULT WINAPI splitter_info(void *self, void *info) { return tell_filter(self, info, L"MPEG-I Stream Splitter"); }
static void *const SPLITTER_TABLE[] = FILTER_METHODS(splitter_class, splitter_info);
