// An application that takes its events itself instead of calling run: when finishLaunching tells its
// delegate, how long nextEventMatchingMask waits, and that its timers ring while it does. Events the
// window server makes on its own (types other than the two of the left button) are passed on unsaid.
// Declares what it uses; needs no SDK header.
typedef struct {
    double x, y, width, height;
} NSRect;
typedef long NSInteger;
typedef unsigned long NSUInteger;
typedef signed char BOOL;
@class NSString;
__attribute__((objc_root_class))
@interface NSObject {
    Class isa;
}
+ (instancetype)alloc;
- (instancetype)init;
@end
@interface NSAutoreleasePool : NSObject
- (void)release;
@end
@interface NSDate : NSObject
+ (NSDate *)distantPast;
+ (NSDate *)distantFuture;
+ (NSDate *)dateWithTimeIntervalSinceNow:(double)seconds;
@end
@interface NSEvent : NSObject
- (NSUInteger)type;
@end
@interface NSWindow : NSObject
- (instancetype)initWithContentRect:(NSRect)rect styleMask:(NSUInteger)style backing:(NSUInteger)backing defer:(BOOL)defer;
- (void)setIsVisible:(BOOL)flag;
@end
@interface NSTimer : NSObject
+ (NSTimer *)scheduledTimerWithTimeInterval:(double)interval target:(id)target selector:(SEL)selector userInfo:(id)info repeats:(BOOL)repeats;
@end
extern NSString *const NSDefaultRunLoopMode;
@interface NSApplication : NSObject
+ (NSApplication *)sharedApplication;
- (void)setDelegate:(id)delegate;
- (void)finishLaunching;
- (BOOL)isRunning;
- (NSEvent *)nextEventMatchingMask:(unsigned long long)mask untilDate:(NSDate *)date inMode:(NSString *)mode dequeue:(BOOL)dequeue;
- (void)sendEvent:(NSEvent *)event;
- (void)updateWindows;
- (void)terminate:(id)sender;
@end
extern NSApplication *NSApp;
typedef struct {
    unsigned numer, denom;
} mach_timebase_info_data_t;
int mach_timebase_info(mach_timebase_info_data_t *);
unsigned long long mach_absolute_time(void);

int printf(const char *, ...);
int fflush(void *);
#define say(...) (printf(__VA_ARGS__), fflush(0))

static int fired;
static int closing;

@interface App : NSObject
@end
@implementation App
- (void)applicationWillFinishLaunching:(id)note { say("willFinishLaunching\n"); }
- (void)applicationDidFinishLaunching:(id)note { say("didFinishLaunching\n"); }
- (void)applicationWillTerminate:(id)note { say("willTerminate\n"); }
- (void)tick:(id)timer {
    fired++;
    if (closing) {
        say("quit\n");
        [NSApp terminate:self];
        say("after terminate\n");
    }
}
@end

static NSEvent *next(NSDate *until) {
    return [NSApp nextEventMatchingMask:~0ULL untilDate:until inMode:NSDefaultRunLoopMode dequeue:1];
}

static void show(const char *name, NSEvent *event) {
    while (event && [event type] != 1 && [event type] != 2) {
        [NSApp sendEvent:event];
        event = next([NSDate dateWithTimeIntervalSinceNow:0.2]);
    }
    if (event)
        say("%s type %d\n", name, (int)[event type]);
    else
        say("%s nil\n", name);
}

int main(void) {
    [NSApplication sharedApplication];
    NSWindow *window = [[NSWindow alloc] initWithContentRect:(NSRect){100, 100, 300, 300} styleMask:15 backing:2 defer:0];
    [window setIsVisible:1];
    App *app = [[App alloc] init];
    [NSApp setDelegate:app];
    [NSApp finishLaunching];
    say("launched running %d\n", [NSApp isRunning]);
    NSAutoreleasePool *pool = [[NSAutoreleasePool alloc] init];
    show("past", next([NSDate distantPast]));
    show("wait", next([NSDate dateWithTimeIntervalSinceNow:0.2]));
    [NSApp updateWindows];
    [pool release];

    mach_timebase_info_data_t base;
    mach_timebase_info(&base);
    say("timebase %u/%u\n", base.numer, base.denom);
    unsigned long long start = mach_absolute_time();
    show("empty", next([NSDate distantPast]));
    say("past returns within 50ms %d\n", (mach_absolute_time() - start) * base.numer / base.denom < 50000000ULL);
    start = mach_absolute_time();
    show("timeout", next([NSDate dateWithTimeIntervalSinceNow:0.2]));
    say("timeout waited 200ms %d\n", (mach_absolute_time() - start) * base.numer / base.denom >= 199000000ULL);

    [NSTimer scheduledTimerWithTimeInterval:0.05 target:app selector:@selector(tick:) userInfo:0 repeats:1];
    show("past-with-timer", next([NSDate distantPast]));
    say("fired %d\n", fired > 0);
    show("timer-wait", next([NSDate dateWithTimeIntervalSinceNow:0.3]));
    say("fired while waiting %d\n", fired >= 3);

    for (int count = 0; count < 3; count++)
        show("idle", next([NSDate distantPast]));
    say("polled\n");
    closing = 1;
    show("forever", next([NSDate distantFuture]));
    say("end of main\n");
    return 3;
}
