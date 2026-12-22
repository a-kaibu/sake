/*
 * 源を読む側: 分け手の入口のピン (IPin) と、源から読んで互換層へ渡すスレッド。
 *
 * 源は IAsyncReader を持つピンでなければならない。つなぐときに初めと終わりの塊を読んで、映像と音の形と長さを知る。
 */

/* 一度に読む大きさと、読む入れ物。Windows の分け手の頼む値。 */
#define READ_SIZE 0x8000u
static const PROPS READ_PROPS = {3, 0x10000, 0, 0};

#define VFW_E_NOT_CONNECTED HR(0x80040209u)
#define VFW_E_ALREADY_CONNECTED HR(0x80040204u)
#define VFW_E_TYPE_NOT_ACCEPTED HR(0x8004022Au)

static const GUID IID_IPin = STREAM_IID(0x56A86891);
static const GUID IID_IAsyncReader = STREAM_IID(0x56A868AA);
static const GUID MEDIATYPE_Stream = STREAM_ID(0xE436EB83);
static const GUID MEDIASUBTYPE_MPEG1System = STREAM_ID(0xE436EB84);

static DWORD WINAPI part_add(void *self) { return (DWORD)InterlockedIncrement(&MOVIE_OF(self)->refs); }
/* 部品はグラフと共に消えるので、数だけを数える。 */
static DWORD WINAPI part_release(void *self) { return (DWORD)InterlockedDecrement(&MOVIE_OF(self)->refs); }

/* 源の `at` から `size` バイトを `out` へ読む。 */
static BOOL read_at(MOVIE *movie, DWORD at, DWORD size, BYTE *out) { return READER_READ(movie->reader, (TIME)at, (LONG)size, out) == S_OK; }

/* 映像か音の片方だけの源を、頭を調べるために読む長さの、測ってある上限。 */
#define LONGEST_HEAD 0x18800u

static BOOL take_head(MOVIE *movie, const BYTE *data, DWORD size);
/* 源の `at` から終わりまで、`READ_SIZE` ずつ読んで `take_in` へ渡す。FALSE で返るまで続ける。読めなければ FALSE。 */
static BOOL read_chunks(MOVIE *movie, DWORD at, BYTE *chunk, BOOL (*take_in)(MOVIE *movie, const BYTE *data, DWORD size)) {
    DWORD size = (DWORD)movie->size;
    while (at < size) {
        DWORD part = size - at < READ_SIZE ? size - at : READ_SIZE;
        if (!read_at(movie, at, part, chunk)) { return FALSE; }
        if (!take_in(movie, chunk, part)) { return TRUE; }
        at += part;
        if (take_in == take_head && at >= LONGEST_HEAD && at < size) { CrtUnsupported("IGraphBuilder::Render", "映像か音の片方だけの、100 KB より長い動画"); }
    }
    return TRUE;
}
/* 頭の塊。形が分かれば FALSE。 */
static BOOL take_head(MOVIE *movie, const BYTE *data, DWORD size) {
    MpegFeed(movie->stream, data, size);
    MpegFacts(movie->stream, &movie->facts);
    return !movie->facts.ready;
}
static BOOL take_tail(MOVIE *movie, const BYTE *data, DWORD size) {
    MpegTail(movie->stream, data, size);
    return TRUE;
}
/* 初めの塊を、映像と音の形が分かるまで読み、終わりの 1.5 秒の分の塊から長さを知る。 */
static BOOL examine(MOVIE *movie) {
    DWORD size = (DWORD)movie->size;
    BYTE *chunk = take(READ_SIZE);
    BOOL good = chunk != NULL && read_chunks(movie, 0, chunk, take_head);
    if (good && !movie->facts.ready) {
        MpegEnd(movie->stream);
        MpegFacts(movie->stream, &movie->facts);
    }
    good = good && read_chunks(movie, size > movie->facts.tail ? size - movie->facts.tail : 0, chunk, take_tail);
    if (good) {
        MpegFacts(movie->stream, &movie->facts);
        MpegRewind(movie->stream);
    }
    if (chunk != NULL) { give(chunk); }
    return good;
}

static HRESULT WINAPI in_query(void *self, const GUID *iid, void **out) {
    *out = NULL;
    if (!same(iid, &IID_IUnknown) && !same(iid, &IID_IPin)) { return E_NOINTERFACE; }
    part_add(self);
    *out = self;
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
    if (!same(&type->major, &MEDIATYPE_Stream) || !same(&type->sub, &MEDIASUBTYPE_MPEG1System)) { return VFW_E_TYPE_NOT_ACCEPTED; }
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
    movie->source = from;
    ADDREF(from);
    return S_OK;
}
/* 源の面を放す。 */
static void leave_source(MOVIE *movie) {
    if (movie->reading != NULL) { RELEASE(movie->reading); movie->reading = NULL; }
    if (movie->reader != NULL) { RELEASE(movie->reader); movie->reader = NULL; }
    if (movie->source != NULL) { RELEASE(movie->source); movie->source = NULL; }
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
static HRESULT WINAPI in_absent(void) {
    CrtUnsupported("IPin", "分け手の入口のピンへの、測っていない方法");
    return E_NOTIMPL;
}
/* 並びは strmif.h の宣言の順。 */
static void *const IN_TABLE[] = {
    (void *)in_query, (void *)part_add, (void *)part_release, (void *)in_absent, (void *)in_receive_connection, (void *)in_disconnect, (void *)in_connected,
    (void *)in_absent, (void *)in_absent, (void *)in_direction, (void *)in_absent, (void *)in_absent, (void *)in_absent, (void *)in_absent,
    (void *)in_absent, (void *)in_absent, (void *)in_absent, (void *)in_absent,
};

/* `at` から `size` バイトを、読む入れ物の標本で読んで互換層へ渡す。やめるなら FALSE。 */
static BOOL read_sample(MOVIE *movie, DWORD at, DWORD size) {
    TIME from = (TIME)at * SECOND, to = (TIME)(at + size) * SECOND;
    void *sample = NULL;
    BYTE *data = NULL;
    BOOL good;
    if (POOL_BUFFER(movie->reading, &sample) < 0) { return FALSE; }
    SAMPLE_SET_TIME(sample, &from, &to);
    good = READER_ALIGNED(movie->reader, sample) >= 0;
    if (good) {
        SAMPLE_POINTER(sample, &data);
        MpegFeed(movie->stream, data, (DWORD)SAMPLE_LENGTH(sample));
    }
    RELEASE(sample);
    return good;
}
/* 復号する二つのスレッドへ、続きが来たことを伝える。 */
static void fed(MOVIE *movie) {
    SetEvent(movie->picture_fed);
    SetEvent(movie->sound.fed);
}
static DWORD WINAPI read_thread(void *parameter) {
    MOVIE *movie = parameter;
    DWORD size = (DWORD)movie->size, at = 0;
    HANDLE ways[2];
    void *left = NULL;
    DWORD user = 0;
    ways[0] = movie->quit;
    ways[1] = movie->drained;
    while (at < size) {
        DWORD part = size - at < READ_SIZE ? size - at : READ_SIZE;
        if (WaitForSingleObject(movie->quit, 0) == 0 || !read_sample(movie, at, part)) { return 0; }
        at += part;
        fed(movie);
        while (at < size && MpegFull(movie->stream)) {
            if (WaitForMultipleObjects(2, ways, FALSE, INFINITE) == 0) { return 0; }
        }
    }
    READER_BEGIN_FLUSH(movie->reader);
    READER_NEXT(movie->reader, 0, &left, &user);
    READER_END_FLUSH(movie->reader);
    MpegEnd(movie->stream);
    fed(movie);
    return 0;
}
