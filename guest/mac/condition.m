// pthread の条件変数・rwlock・鍵と `pthread_atfork`。
typedef unsigned long word;
typedef struct { void *base; word length; } Vector;
extern int printf(const char *, ...);
extern int fflush(void *);
extern int pthread_cond_init(void *, const void *);
extern int pthread_cond_signal(void *);
extern int pthread_cond_broadcast(void *);
extern int pthread_cond_destroy(void *);
extern int pthread_cond_timedwait(void *, void *, const void *);
extern int pthread_mutex_init(void *, const void *);
extern int pthread_mutex_lock(void *);
extern int pthread_mutex_unlock(void *);
extern int pthread_rwlock_init(void *, const void *);
extern int pthread_rwlock_rdlock(void *);
extern int pthread_rwlock_wrlock(void *);
extern int pthread_rwlock_unlock(void *);
extern int pthread_rwlock_destroy(void *);
extern int pthread_key_create(word *, void (*)(void *));
extern int pthread_key_delete(word);
extern int pthread_setspecific(word, const void *);
extern void *pthread_getspecific(word);
extern int pthread_atfork(void (*)(void), void (*)(void), void (*)(void));
extern int fork(void);
extern int waitpid(int, int *, int);
extern void _exit(int);

static void threads(void) {
    static word condition[8], mutex[8], lock[32];
    printf("cond %d %d %d\n", pthread_cond_init(condition, 0), pthread_cond_signal(condition), pthread_cond_broadcast(condition));
    pthread_mutex_init(mutex, 0);
    pthread_mutex_lock(mutex);
    long past[2] = {1, 0};
    printf("timedwait %d\n", pthread_cond_timedwait(condition, mutex, past));
    long odd[2] = {1, 2000000000};
    printf("timedwaitbad %d\n", pthread_cond_timedwait(condition, mutex, odd));
    pthread_mutex_unlock(mutex);
    printf("conddestroy %d\n", pthread_cond_destroy(condition));
    printf("rwlock %d", pthread_rwlock_init(lock, 0));
    printf(" %d", pthread_rwlock_rdlock(lock));
    printf(" %d", pthread_rwlock_rdlock(lock));
    printf(" %d", pthread_rwlock_unlock(lock));
    printf(" %d", pthread_rwlock_unlock(lock));
    printf(" %d", pthread_rwlock_wrlock(lock));
    printf(" %d", pthread_rwlock_unlock(lock));
    printf(" %d\n", pthread_rwlock_destroy(lock));
    word key = 0;
    int made = pthread_key_create(&key, 0);
    int set = pthread_setspecific(key, &key);
    int gone = pthread_key_delete(key);
    printf("key %d %d %d %d\n", made, set, gone, pthread_key_delete(key));
    printf("keyafter %d %d\n", pthread_setspecific(key, &key), pthread_getspecific(key) != 0);
    word one = 0, two = 0, three = 0;
    pthread_key_create(&one, 0);
    pthread_key_create(&two, 0);
    pthread_setspecific(one, &one);
    pthread_key_delete(one);
    pthread_key_create(&three, 0);
    printf("reuse %d %d %d %d\n", one == key, two == one + 1, three == one, pthread_getspecific(three) != 0);
}

static void first(void) { printf("prepare 1\n"); }
static void second(void) { printf("prepare 2\n"); }
static void parent1(void) { printf("parent 1\n"); }
static void parent2(void) { printf("parent 2\n"); }
static void child1(void) { printf("child 1\n"); }
static void child2(void) { printf("child 2\n"); fflush(0); }

static void forking(void) {
    printf("atfork %d %d\n", pthread_atfork(first, parent1, child1), pthread_atfork(second, parent2, child2));
    fflush(0);
    int child = fork();
    if (child == 0) _exit(0);
    int status = 0;
    waitpid(child, &status, 0);
}

int main(void) {
    threads();
    forking();
    return 0;
}
