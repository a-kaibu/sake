// 通知センターが観察者に配る順と相手の絞り込み。動きは macOS の記録 (kikizake
// `mac/objc/golden/appkit-notify.stdout`)。SDK のヘッダは使わず、使う形を自分で宣言する。
typedef struct {
    double x, y, width, height;
} NSRect;
typedef long NSInteger;
typedef unsigned long NSUInteger;
typedef signed char BOOL;
@class NSString, NSView;
__attribute__((objc_root_class))
@interface NSObject {
    Class isa;
}
+ (instancetype)alloc;
- (instancetype)init;
- (NSUInteger)retainCount;
- (void)release;
@end
@interface NSString : NSObject
- (const char *)UTF8String;
@end
@interface NSNotification : NSObject
- (NSString *)name;
- (id)object;
- (id)userInfo;
@end
@interface NSNotificationCenter : NSObject
+ (NSNotificationCenter *)defaultCenter;
- (void)addObserver:(id)observer selector:(SEL)selector name:(NSString *)name object:(id)object;
- (void)postNotificationName:(NSString *)name object:(id)object;
- (void)removeObserver:(id)observer;
@end
extern NSString *const NSWindowDidMoveNotification;
extern NSString *const NSWindowDidResizeNotification;
extern NSString *const NSWindowDidDeminiaturizeNotification;

int printf(const char *, ...);
int fflush(void *);
#define say(...) (printf(__VA_ARGS__), fflush(0))

static id window;

@interface Observer : NSObject {
  @public
    const char *tag;
}
@end
@implementation Observer
- (void)heard:(NSNotification *)note {
    say("%s heard %s: window %d other %d info %d\n", tag, [[note name] UTF8String], [note object] == window,
        [note object] != window && [note object] != 0, [note userInfo] != 0);
}
@end

static Observer *observer(const char *tag) {
    Observer *made = [[Observer alloc] init];
    made->tag = tag;
    return made;
}

int main(void) {
    NSNotificationCenter *center = [NSNotificationCenter defaultCenter];
    Observer *first = observer("first");
    Observer *second = observer("second");
    NSString *name = NSWindowDidMoveNotification;
    say("same center %d\n", center == [NSNotificationCenter defaultCenter]);
    say("name: %s\n", [NSWindowDidDeminiaturizeNotification UTF8String]);
    NSUInteger before = [first retainCount];
    [center addObserver:second selector:@selector(heard:) name:name object:0];
    [center addObserver:first selector:@selector(heard:) name:name object:0];
    [center addObserver:second selector:@selector(heard:) name:name object:0];
    say("observer held %lu then %lu\n", before, [first retainCount]);
    [center addObserver:first selector:@selector(heard:) name:NSWindowDidResizeNotification object:center];
    say("post to all\n");
    [center postNotificationName:name object:0];
    say("post with an object\n");
    [center postNotificationName:name object:first];
    say("post filtered, wrong object\n");
    [center postNotificationName:NSWindowDidResizeNotification object:first];
    say("post filtered, right object\n");
    [center postNotificationName:NSWindowDidResizeNotification object:center];
    [center removeObserver:second];
    say("post after removing second\n");
    [center postNotificationName:name object:0];
    [center removeObserver:first];
    say("post after removing both\n");
    [center postNotificationName:name object:0];
    return 0;
}
