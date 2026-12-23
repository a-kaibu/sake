/*
 * フィルタグラフの時計 (IReferenceClock)。時刻は QueryPerformanceCounter の 100 ナノ秒で、頼まれた時刻に合図を立てるスレッドが
 * 一つある。描き手のフィルタは、標本の時刻まで待つのにこの合図を使う。
 */

/* 頼まれた合図の一つ。 */
typedef struct ADVICE {
    struct ADVICE *next;
    DWORD cookie;
    TIME due;
    TIME period;  /* 0 なら一度だけで、`handle` はイベント。他は繰り返しで、セマフォ。 */
    HANDLE handle;
} ADVICE;

typedef struct {
    void *const *table;
    LONG refs;
    CRITICAL_SECTION lock;
    ADVICE *advices;
    DWORD cookies;   /* 作った合図の数。 */
    TIME told;       /* 最後に答えた時刻。 */
    HANDLE changed;  /* 合図が増えたか、終わるとき。 */
    HANDLE thread;
    BOOL leaving;
} CLOCK;

/* 一秒の 100 ナノ秒の数。 */
#define SECOND 10000000
/* 一ミリ秒の 100 ナノ秒の数。 */
#define MILLISECOND 10000

static const GUID IID_IReferenceClock = STREAM_IID(0x56A86897);

static TIME ticks_now(void) {
    TIME now = 0;
    QueryPerformanceCounter(&now);
    return now;
}

/* `span` (100 ナノ秒) 以上待つミリ秒。長い待ちは一秒ずつに分ける。 */
static DWORD wait_for(TIME span) {
    if (span <= 0) { return 0; }
    if (span >= SECOND) { return 1000; }
    return ((DWORD)span + MILLISECOND - 1) / MILLISECOND;
}

/* 期限の来た合図を立て、次の期限までのミリ秒を返す。錠の中で呼ぶ。 */
static DWORD fire(CLOCK *clock, TIME now) {
    ADVICE **at = &clock->advices;
    DWORD wait = INFINITE;
    while (*at != NULL) {
        ADVICE *advice = *at;
        DWORD left;
        if (advice->due <= now && advice->period == 0) {
            SetEvent(advice->handle);
            *at = advice->next;
            give(advice);
            continue;
        }
        while (advice->due <= now) {
            ReleaseSemaphore(advice->handle, 1, NULL);
            advice->due += advice->period;
        }
        left = wait_for(advice->due - now);
        if (left < wait) { wait = left; }
        at = &advice->next;
    }
    return wait;
}

static DWORD WINAPI clock_thread(void *parameter) {
    CLOCK *clock = parameter;
    for (;;) {
        DWORD wait;
        BOOL leaving;
        EnterCriticalSection(&clock->lock);
        wait = fire(clock, ticks_now());
        leaving = clock->leaving;
        LeaveCriticalSection(&clock->lock);
        if (leaving) { return 0; }
        WaitForSingleObject(clock->changed, wait);
    }
}

static HRESULT WINAPI clock_query(void *self, const GUID *iid, void **out) {
    if (!same(iid, &IID_IReferenceClock) && !same(iid, &IID_IUnknown)) { CrtUnsupported("IReferenceClock", "時計が答えるか測っていない IID"); }
    InterlockedIncrement(&((CLOCK *)self)->refs);
    *out = self;
    return S_OK;
}
static DWORD WINAPI clock_add(void *self) { return (DWORD)InterlockedIncrement(&((CLOCK *)self)->refs); }
static DWORD WINAPI clock_release(void *self) {
    CLOCK *clock = self;
    LONG left = InterlockedDecrement(&clock->refs);
    if (left != 0) { return (DWORD)left; }
    if (clock->thread != NULL) {
        EnterCriticalSection(&clock->lock);
        clock->leaving = TRUE;
        LeaveCriticalSection(&clock->lock);
        SetEvent(clock->changed);
        WaitForSingleObject(clock->thread, INFINITE);
        CloseHandle(clock->thread);
    }
    while (clock->advices != NULL) {
        ADVICE *advice = clock->advices;
        clock->advices = advice->next;
        give(advice);
    }
    CloseHandle(clock->changed);
    DeleteCriticalSection(&clock->lock);
    give(clock);
    return 0;
}
/* 時刻。前に答えた時刻から進んでいなければ S_FALSE。 */
static HRESULT WINAPI clock_time(void *self, TIME *out) {
    CLOCK *clock = self;
    HRESULT hr;
    if (out == NULL) { return E_POINTER; }
    EnterCriticalSection(&clock->lock);
    *out = ticks_now();
    hr = *out > clock->told ? S_OK : S_FALSE;
    clock->told = *out;
    LeaveCriticalSection(&clock->lock);
    return hr;
}
/* 合図を足し、番号を `*cookie` に書く。 */
static HRESULT add_advice(CLOCK *clock, TIME due, TIME period, HANDLE handle, DWORD *cookie) {
    ADVICE *advice = take(sizeof *advice);
    if (advice == NULL) { return E_OUTOFMEMORY; }
    advice->due = due;
    advice->period = period;
    advice->handle = handle;
    EnterCriticalSection(&clock->lock);
    clock->cookies++;
    *cookie = advice->cookie = clock->cookies;
    advice->next = clock->advices;
    clock->advices = advice;
    if (clock->thread == NULL) { clock->thread = CreateThread(NULL, 0, clock_thread, clock, 0, NULL); }
    LeaveCriticalSection(&clock->lock);
    SetEvent(clock->changed);
    return S_OK;
}
static HRESULT WINAPI clock_advise(void *self, TIME base, TIME stream, HANDLE event, DWORD *cookie) {
    TIME due = (TIME)((unsigned long long)base + (unsigned long long)stream);
    if (cookie == NULL) { return E_POINTER; }
    *cookie = 0;
    if (due <= 0 || due == 0x7FFFFFFFFFFFFFFFll) { return E_INVALIDARG; }
    return add_advice(self, due, 0, event, cookie);
}
static HRESULT WINAPI clock_periodic(void *self, TIME start, TIME period, HANDLE semaphore, DWORD *cookie) {
    if (cookie == NULL) { return E_POINTER; }
    *cookie = 0;
    if (start <= 0 || period <= 0 || start == 0x7FFFFFFFFFFFFFFFll) { return E_INVALIDARG; }
    return add_advice(self, start, period, semaphore, cookie);
}
static HRESULT WINAPI clock_unadvise(void *self, DWORD cookie) {
    CLOCK *clock = self;
    ADVICE **at;
    HRESULT hr = S_FALSE;
    EnterCriticalSection(&clock->lock);
    for (at = &clock->advices; *at != NULL; at = &(*at)->next) {
        if ((*at)->cookie == cookie) {
            ADVICE *advice = *at;
            *at = advice->next;
            give(advice);
            hr = S_OK;
            break;
        }
    }
    LeaveCriticalSection(&clock->lock);
    return hr;
}

static void *const CLOCK_TABLE[] = {(void *)clock_query, (void *)clock_add, (void *)clock_release, (void *)clock_time, (void *)clock_advise, (void *)clock_periodic, (void *)clock_unadvise};

/* 参照 1 の新しい時計。 */
static CLOCK *make_clock(void) {
    CLOCK *clock = take(sizeof *clock);
    if (clock == NULL) { return NULL; }
    clock->table = CLOCK_TABLE;
    clock->refs = 1;
    clock->changed = CreateEventA(NULL, FALSE, FALSE, NULL);
    InitializeCriticalSection(&clock->lock);
    return clock;
}
