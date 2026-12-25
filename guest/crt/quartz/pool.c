/*
 * 標本の入れ物 (CLSID_MemoryAllocator、IMemAllocator) と標本 (IMediaSample2)。
 *
 * 入れ物は、Commit で決めた数の標本を作り、GetBuffer で空きを貸す。標本の参照が無くなると空きへ戻る。貸した標本がある間に Decommit
 * すると、塊は最後の標本が戻るまで残る。
 */

#define VFW_E_BADALIGN HR(0x8004020Eu)
#define VFW_E_ALREADY_COMMITTED HR(0x8004020Fu)
#define VFW_E_BUFFERS_OUTSTANDING HR(0x80040210u)
#define VFW_E_NOT_COMMITTED HR(0x80040211u)
#define VFW_E_SIZENOTSET HR(0x80040212u)
#define VFW_E_BUFFER_OVERFLOW HR(0x8004020Du)
#define VFW_E_TIMEOUT HR(0x8004022Eu)
#define VFW_E_SAMPLE_TIME_NOT_SET HR(0x80040249u)
#define VFW_E_MEDIA_TIME_NOT_SET HR(0x80040251u)
#define VFW_S_NO_STOP_TIME 0x40270
#define AM_GBF_NOWAIT 4u
#define MEM_COMMIT_RESERVE 0x3000u
#define MEM_RELEASE 0x8000u
#define PAGE_READWRITE 4u

/* AM_SAMPLE2_PROPERTIES の dwSampleFlags。 */
#define SAMPLE_SPLICE 1u
#define SAMPLE_PREROLL 2u
#define SAMPLE_GAP 4u
#define SAMPLE_TYPE_CHANGED 8u
#define SAMPLE_TIME_VALID 0x10u
#define SAMPLE_STOP_VALID 0x100u

/* AM_SAMPLE2_PROPERTIES。標本の持つものを同じ並びで持つ。 */
typedef struct {
    DWORD size, special, flags;
    LONG actual;
    TIME start, stop;
    DWORD stream;
    MEDIA *type;
    BYTE *data;
    LONG room;
} SAMPLE_PROPS;

typedef struct SAMPLE {
    void *const *table;
    struct SAMPLE *next;     /* 空きの並び。 */
    struct POOL *pool;
    LONG refs;
    SAMPLE_PROPS props;
    BOOL media_time;
    TIME media_start, media_stop;
} SAMPLE;

typedef struct POOL {
    void *const *table;
    LONG refs;
    CRITICAL_SECTION lock;
    PROPS props;
    BOOL committed;
    LONG made, lent;         /* 作った標本と、貸している標本の数。 */
    SAMPLE *free, *samples;  /* 空きの並びと、標本の塊。 */
    BYTE *memory;
    HANDLE available;        /* 空きがあるか、Commit されていないとき。 */
} POOL;

static const GUID IID_IMemAllocator = STREAM_IID(0x56A8689C);
static const GUID IID_IMediaSample = STREAM_IID(0x56A8689A);
static const GUID IID_IMediaSample2 = SEEK_IID(0x36B73884);

/* ---- 標本 ---- */
static HRESULT WINAPI sample_query(void *self, const GUID *iid, void **out) {
    *out = NULL;
    if (!same(iid, &IID_IUnknown) && !same(iid, &IID_IMediaSample) && !same(iid, &IID_IMediaSample2)) { return E_NOINTERFACE; }
    InterlockedIncrement(&((SAMPLE *)self)->refs);
    *out = self;
    return S_OK;
}
static DWORD WINAPI sample_add(void *self) { return (DWORD)InterlockedIncrement(&((SAMPLE *)self)->refs); }
static void drop_type(SAMPLE *sample) {
    if (sample->props.type != NULL) { free_media(sample->props.type); CoTaskMemFree(sample->props.type); sample->props.type = NULL; }
}
static DWORD WINAPI sample_release(void *self) {
    SAMPLE *sample = self;
    LONG left = InterlockedDecrement(&sample->refs);
    if (left == 0) {
        drop_type(sample);
        sample->props.flags = 0;
        sample->props.special = 0;
        sample->props.stream = 0;
        sample->media_time = FALSE;
        take_back(sample->pool, sample);
    }
    return (DWORD)left;
}
static HRESULT WINAPI sample_pointer(void *self, BYTE **out) { *out = ((SAMPLE *)self)->props.data; return S_OK; }
static LONG WINAPI sample_size(void *self) { return ((SAMPLE *)self)->props.room; }
static HRESULT WINAPI sample_time(void *self, TIME *from, TIME *to) {
    const SAMPLE_PROPS *props = &((SAMPLE *)self)->props;
    if ((props->flags & SAMPLE_STOP_VALID) == 0) {
        if ((props->flags & SAMPLE_TIME_VALID) == 0) { return VFW_E_SAMPLE_TIME_NOT_SET; }
        *from = props->start;
        *to = props->start + 1;
        return VFW_S_NO_STOP_TIME;
    }
    *from = props->start;
    *to = props->stop;
    return S_OK;
}
static HRESULT WINAPI sample_set_time(void *self, const TIME *from, const TIME *to) {
    SAMPLE_PROPS *props = &((SAMPLE *)self)->props;
    props->flags &= ~(SAMPLE_TIME_VALID | SAMPLE_STOP_VALID);
    if (from == NULL) { return S_OK; }
    props->start = *from;
    props->flags |= SAMPLE_TIME_VALID;
    if (to != NULL) { props->stop = *to; props->flags |= SAMPLE_STOP_VALID; }
    return S_OK;
}
static HRESULT get_flag(void *self, DWORD flag) { return ((SAMPLE *)self)->props.flags & flag ? S_OK : S_FALSE; }
static HRESULT set_flag(void *self, DWORD flag, BOOL on) {
    if (on) { ((SAMPLE *)self)->props.flags |= flag; } else { ((SAMPLE *)self)->props.flags &= ~flag; }
    return S_OK;
}
static HRESULT WINAPI sample_sync(void *self) { return get_flag(self, SAMPLE_SPLICE); }
static HRESULT WINAPI sample_set_sync(void *self, BOOL on) { return set_flag(self, SAMPLE_SPLICE, on); }
static HRESULT WINAPI sample_preroll(void *self) { return get_flag(self, SAMPLE_PREROLL); }
static HRESULT WINAPI sample_set_preroll(void *self, BOOL on) { return set_flag(self, SAMPLE_PREROLL, on); }
static HRESULT WINAPI sample_gap(void *self) { return get_flag(self, SAMPLE_GAP); }
static HRESULT WINAPI sample_set_gap(void *self, BOOL on) { return set_flag(self, SAMPLE_GAP, on); }
static LONG WINAPI sample_length(void *self) { return ((SAMPLE *)self)->props.actual; }
static HRESULT WINAPI sample_set_length(void *self, LONG length) {
    SAMPLE_PROPS *props = &((SAMPLE *)self)->props;
    if (length < 0 || length > props->room) { return VFW_E_BUFFER_OVERFLOW; }
    props->actual = length;
    return S_OK;
}
static HRESULT WINAPI sample_type(void *self, MEDIA **out) {
    const SAMPLE_PROPS *props = &((SAMPLE *)self)->props;
    *out = NULL;
    if ((props->flags & SAMPLE_TYPE_CHANGED) == 0) { return S_FALSE; }
    *out = new_media(props->type);
    return *out == NULL ? E_OUTOFMEMORY : S_OK;
}
static HRESULT WINAPI sample_set_type(void *self, const MEDIA *type) {
    SAMPLE *sample = self;
    drop_type(sample);
    sample->props.flags &= ~SAMPLE_TYPE_CHANGED;
    if (type == NULL) { return S_OK; }
    sample->props.type = new_media(type);
    if (sample->props.type == NULL) { return E_OUTOFMEMORY; }
    sample->props.flags |= SAMPLE_TYPE_CHANGED;
    return S_OK;
}
static HRESULT WINAPI sample_media_time(void *self, TIME *from, TIME *to) {
    const SAMPLE *sample = self;
    if (!sample->media_time) { return VFW_E_MEDIA_TIME_NOT_SET; }
    *from = sample->media_start;
    *to = sample->media_stop;
    return S_OK;
}
static HRESULT WINAPI sample_set_media_time(void *self, const TIME *from, const TIME *to) {
    SAMPLE *sample = self;
    sample->media_time = from != NULL;
    if (from == NULL) { return S_OK; }
    if (to == NULL) { CrtUnsupported("IMediaSample", "終わりの無い媒体の時刻"); }
    sample->media_start = *from;
    sample->media_stop = *to;
    return S_OK;
}
static HRESULT WINAPI sample_props(void *self, DWORD size, void *out) {
    SAMPLE_PROPS props = ((SAMPLE *)self)->props;
    props.size = size < sizeof props ? size : sizeof props;
    copy_bytes(out, &props, props.size);
    return S_OK;
}
#define PART_FLAGS (3 * sizeof(DWORD))   /* 印まで。 */
#define SETTABLE_FLAGS (SAMPLE_SPLICE | SAMPLE_PREROLL | SAMPLE_GAP | SAMPLE_TIME_VALID | SAMPLE_STOP_VALID)
#define SAMPLE_MEDIA_TIME 0x20u
#define SAMPLE_UNKNOWN 0x4000u
/* 塊と大きさは替えられない。断るときは何も変えない。 */
static HRESULT WINAPI sample_set_props(void *self, DWORD size, const void *given) {
    const SAMPLE_PROPS *want = given;
    SAMPLE_PROPS *props = &((SAMPLE *)self)->props;
    DWORD flags;
    if (want == NULL) { return E_POINTER; }
    if (size > sizeof *want || want->size > sizeof *want) { return E_INVALIDARG; }
    if (want->size < size) { size = want->size; }
    if (size == sizeof size) { return S_OK; }
    if (size < PART_FLAGS) { CrtUnsupported("IMediaSample", "IMediaSample2::SetProperties の測っていない大きさか印"); }
    flags = want->flags;
    if ((flags & (SAMPLE_MEDIA_TIME | SAMPLE_UNKNOWN)) != 0) { return E_INVALIDARG; }
    if (size == 24 && (flags & SAMPLE_TIME_VALID) != 0) { return E_INVALIDARG; }
    if ((flags & ~SETTABLE_FLAGS) != 0 || (size != PART_FLAGS && size != sizeof *want)) { CrtUnsupported("IMediaSample", "IMediaSample2::SetProperties の測っていない大きさか印"); }
    if (size == sizeof *want) {
        if ((want->data != NULL && want->data != props->data) || want->room != props->room) { return E_INVALIDARG; }
        if (want->data == NULL || want->type != NULL || want->actual < 0 || want->actual > want->room) { CrtUnsupported("IMediaSample", "IMediaSample2::SetProperties の測っていない大きさか印"); }
        props->actual = want->actual;
        props->start = want->start;
        props->stop = want->stop;
        props->stream = want->stream;
    }
    props->special = want->special;
    props->flags = flags;
    return S_OK;
}
static void *const SAMPLE_TABLE[] = {
    (void *)sample_query, (void *)sample_add, (void *)sample_release, (void *)sample_pointer, (void *)sample_size, (void *)sample_time, (void *)sample_set_time,
    (void *)sample_sync, (void *)sample_set_sync, (void *)sample_preroll, (void *)sample_set_preroll, (void *)sample_length, (void *)sample_set_length,
    (void *)sample_type, (void *)sample_set_type, (void *)sample_gap, (void *)sample_set_gap, (void *)sample_media_time, (void *)sample_set_media_time,
    (void *)sample_props, (void *)sample_set_props,
};

/* ---- 入れ物 ---- */
static HRESULT WINAPI pool_query(void *self, const GUID *iid, void **out) {
    *out = NULL;
    if (!same(iid, &IID_IUnknown) && !same(iid, &IID_IMemAllocator)) { return E_NOINTERFACE; }
    InterlockedIncrement(&((POOL *)self)->refs);
    *out = self;
    return S_OK;
}
static DWORD WINAPI pool_add(void *self) { return (DWORD)InterlockedIncrement(&((POOL *)self)->refs); }
/* 標本と塊を捨てる。貸している標本の無い間に、錠の中で呼ぶ。 */
static void drop_samples(POOL *pool) {
    if (pool->samples != NULL) { give(pool->samples); VirtualFree(pool->memory, 0, MEM_RELEASE); }
    pool->samples = NULL;
    pool->memory = NULL;
    pool->free = NULL;
    pool->made = 0;
}
static DWORD WINAPI pool_release(void *self) {
    POOL *pool = self;
    LONG left = InterlockedDecrement(&pool->refs);
    if (left == 0) {
        drop_samples(pool);
        CloseHandle(pool->available);
        DeleteCriticalSection(&pool->lock);
        give(pool);
    }
    return (DWORD)left;
}
/* `size` を `align` の倍数へ切り上げる。 */
static DWORD round_up(DWORD size, DWORD align) { return (size + align - 1) / align * align; }

static HRESULT WINAPI pool_set(void *self, const PROPS *want, PROPS *got) {
    POOL *pool = self;
    HRESULT hr = S_OK;
    PROPS none = {0, 0, 0, 0};
    if (want == NULL || got == NULL) { return E_POINTER; }
    EnterCriticalSection(&pool->lock);
    if (want->align <= 0) { hr = VFW_E_BADALIGN; }
    else if (pool->committed) { hr = VFW_E_ALREADY_COMMITTED; }
    else if (pool->lent != 0) { hr = VFW_E_BUFFERS_OUTSTANDING; }
    else {
        pool->props = *want;
        pool->props.bytes = (LONG)round_up((DWORD)(want->bytes + want->prefix), (DWORD)want->align) - want->prefix;
    }
    *got = hr == S_OK ? pool->props : none;
    LeaveCriticalSection(&pool->lock);
    return hr;
}
static HRESULT WINAPI pool_get(void *self, PROPS *got) {
    POOL *pool = self;
    EnterCriticalSection(&pool->lock);
    *got = pool->props;
    LeaveCriticalSection(&pool->lock);
    return S_OK;
}
/* 決めた数の標本を作り、空きに並べる。最後に作ったものから貸す。 */
static BOOL make_samples(POOL *pool) {
    DWORD step = (DWORD)(pool->props.bytes + pool->props.prefix), align = (DWORD)pool->props.align, i;
    BYTE *at;
    pool->samples = take((DWORD)pool->props.buffers * sizeof(SAMPLE));
    if (pool->samples == NULL) { return FALSE; }
    pool->memory = VirtualAlloc(NULL, (DWORD)pool->props.buffers * step + align, MEM_COMMIT_RESERVE, PAGE_READWRITE);
    if (pool->memory == NULL) { give(pool->samples); pool->samples = NULL; return FALSE; }
    at = pool->memory + (round_up((DWORD)pool->memory, align) - (DWORD)pool->memory) + pool->props.prefix;
    for (i = 0; i < (DWORD)pool->props.buffers; i++) {
        SAMPLE *sample = &pool->samples[i];
        sample->table = SAMPLE_TABLE;
        sample->pool = pool;
        sample->props.data = at + i * step;
        sample->props.room = sample->props.actual = pool->props.bytes;
        sample->next = pool->free;
        pool->free = sample;
    }
    pool->made = pool->props.buffers;
    return TRUE;
}
static HRESULT WINAPI pool_commit(void *self) {
    POOL *pool = self;
    HRESULT hr = S_OK;
    EnterCriticalSection(&pool->lock);
    if (!pool->committed) {
        if (pool->props.buffers <= 0 || pool->props.bytes <= 0) { hr = VFW_E_SIZENOTSET; }
        else if (pool->made == 0 && !make_samples(pool)) { hr = E_OUTOFMEMORY; }
        else {
            pool->committed = TRUE;
            if (pool->free == NULL) { ResetEvent(pool->available); }
        }
    }
    LeaveCriticalSection(&pool->lock);
    return hr;
}
static HRESULT WINAPI pool_decommit(void *self) {
    POOL *pool = self;
    EnterCriticalSection(&pool->lock);
    if (pool->committed) {
        pool->committed = FALSE;
        if (pool->lent == 0) { drop_samples(pool); }
        SetEvent(pool->available);
    }
    LeaveCriticalSection(&pool->lock);
    return S_OK;
}
static HRESULT WINAPI pool_buffer(void *self, void **out, const TIME *from, const TIME *to, DWORD flags) {
    POOL *pool = self;
    (void)from; (void)to;
    *out = NULL;
    for (;;) {
        SAMPLE *sample = NULL;
        BOOL committed;
        EnterCriticalSection(&pool->lock);
        committed = pool->committed;
        if (committed) {
            sample = pool->free;
            if (sample != NULL) {
                pool->free = sample->next;
                pool->lent++;
                sample->refs = 1;
                InterlockedIncrement(&pool->refs);
            }
            if (pool->free == NULL) { ResetEvent(pool->available); }
        }
        LeaveCriticalSection(&pool->lock);
        if (!committed) { return VFW_E_NOT_COMMITTED; }
        if (sample != NULL) { *out = sample; return S_OK; }
        if ((flags & AM_GBF_NOWAIT) != 0) { return VFW_E_TIMEOUT; }
        WaitForSingleObject(pool->available, INFINITE);
    }
}
/* 参照の無くなった標本を空きへ戻す。貸している間は標本が入れ物の参照を一つ持つ。 */
static void take_back(POOL *pool, SAMPLE *sample) {
    EnterCriticalSection(&pool->lock);
    sample->next = pool->free;
    pool->free = sample;
    pool->lent--;
    if (!pool->committed && pool->lent == 0) { drop_samples(pool); }
    SetEvent(pool->available);
    LeaveCriticalSection(&pool->lock);
    pool_release(pool);
}
static HRESULT WINAPI pool_give_back(void *self, void *sample) { take_back(self, sample); return S_OK; }
/* 並びは strmif.h の宣言の順。 */
static void *const POOL_TABLE[] = {
    (void *)pool_query, (void *)pool_add, (void *)pool_release, (void *)pool_set, (void *)pool_get, (void *)pool_commit, (void *)pool_decommit,
    (void *)pool_buffer, (void *)pool_give_back,
};

/* 参照 1 の新しい入れ物。 */
static POOL *make_pool(void) {
    POOL *pool = take(sizeof *pool);
    if (pool == NULL) { return NULL; }
    pool->table = POOL_TABLE;
    pool->refs = 1;
    pool->available = CreateEventA(NULL, TRUE, TRUE, NULL);
    InitializeCriticalSection(&pool->lock);
    return pool;
}
