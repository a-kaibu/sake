// What the runtime's functions answer about classes, methods and instance variables, what adding and
// replacing a method does to later messages, and how weak references and the property accessors behave.
// Declares what it uses; needs no SDK header.
typedef unsigned long NSUInteger;
typedef long ptrdiff_t;
typedef unsigned long size_t;
typedef signed char BOOL;
typedef struct objc_class *Class;
typedef struct objc_selector *SEL;
typedef struct objc_method *Method;
typedef struct objc_ivar *Ivar;
typedef void (*IMP)(void);
__attribute__((objc_root_class))
@interface NSObject {
    Class isa;
}
+ (instancetype)alloc;
+ (Class)class;
- (instancetype)init;
- (instancetype)retain;
- (void)release;
- (void)dealloc;
@end
@interface NSString : NSObject
- (const char *)UTF8String;
@end

const char *class_getName(Class cls);
Class class_getSuperclass(Class cls);
BOOL class_isMetaClass(Class cls);
size_t class_getInstanceSize(Class cls);
BOOL class_respondsToSelector(Class cls, SEL name);
Method class_getInstanceMethod(Class cls, SEL name);
BOOL class_addMethod(Class cls, SEL name, IMP imp, const char *types);
IMP class_replaceMethod(Class cls, SEL name, IMP imp, const char *types);
IMP method_setImplementation(Method method, IMP imp);
Ivar class_getInstanceVariable(Class cls, const char *name);
const char *ivar_getName(Ivar ivar);
ptrdiff_t ivar_getOffset(Ivar ivar);
id object_getIvar(id object, Ivar ivar);
void object_setIvar(id object, Ivar ivar, id value);
Class object_getClass(id object);
id objc_getClass(const char *name);
id objc_lookUpClass(const char *name);
id objc_getRequiredClass(const char *name);
id objc_getMetaClass(const char *name);
SEL sel_getUid(const char *name);
SEL sel_registerName(const char *name);
const char *sel_getName(SEL name);
NSString *NSStringFromSelector(SEL name);
id objc_storeWeak(id *location, id value);
id objc_loadWeak(id *location);
void objc_destroyWeak(id *location);
id objc_getProperty(id self, SEL name, ptrdiff_t offset, BOOL atomic);
void objc_setProperty(id self, SEL name, ptrdiff_t offset, id value, BOOL atomic, signed char copy);
id objc_msgSend(id self, SEL name, ...);
int printf(const char *, ...);
void *objc_autoreleasePoolPush(void);
void objc_autoreleasePoolPop(void *pool);

@interface Base : NSObject {
@public
    id kept;
    int number;
    char letter;
}
- (int)answer;
@end
@implementation Base
- (int)answer {
    return 1;
}
- (void)dealloc {
    printf("dealloc %d\n", number);
    [super dealloc];
}
@end
@interface Derived : Base {
@public
    id more;
}
@end
@implementation Derived
@end

static int two(id self, SEL name) {
    return 2;
}
static int three(id self, SEL name) {
    return 3;
}
static int four(id self, SEL name) {
    return 4;
}

static const char *named(Class cls) {
    return cls ? class_getName(cls) : "(nil)";
}

static int asked(id object, const char *name) {
    return ((int (*)(id, SEL))objc_msgSend)(object, sel_registerName(name));
}

int main(void) {
    void *pool = objc_autoreleasePoolPush();
    Class base = [Base class];
    Class derived = [Derived class];
    printf("names %s %s %s\n", named(base), named(class_getSuperclass(derived)), named(class_getSuperclass(class_getSuperclass(base))));
    printf("nil %s [%s]\n", named(class_getSuperclass(0)), class_getName(0));
    Class meta = object_getClass((id)base);
    printf("meta %d %d %s %d\n", class_isMetaClass(meta), class_isMetaClass(base), named(meta), meta == (Class)objc_getMetaClass("Base"));
    printf("meta above %s %s\n", named(class_getSuperclass(meta)), named(object_getClass((id)meta)));
    printf("get %d %d %d %d\n", objc_getClass("Derived") == (id)derived, objc_lookUpClass("Nothing") == 0, objc_getRequiredClass("Base") == (id)base, objc_getClass("Nothing") == 0);
    printf("size %lu %lu %lu\n", class_getInstanceSize(base), class_getInstanceSize(derived), class_getInstanceSize(0));
    SEL answer = sel_getUid("answer");
    printf("selector %d %s %s %d\n", answer == sel_registerName("answer"), sel_getName(answer), [NSStringFromSelector(answer) UTF8String], NSStringFromSelector(0) == 0);
    printf("responds %d %d %d %d\n", class_respondsToSelector(derived, answer), class_respondsToSelector(derived, sel_getUid("none")), class_respondsToSelector(meta, sel_getUid("alloc")), class_respondsToSelector(0, answer));
    Derived *object = [[Derived alloc] init];
    object->number = 7;
    printf("class of %s %d\n", named(object_getClass((id)object)), object_getClass(0) == 0);
    printf("before %d\n", asked((id)object, "answer"));
    printf("method %d %d\n", class_getInstanceMethod(derived, answer) == class_getInstanceMethod(base, answer), class_getInstanceMethod(derived, sel_getUid("none")) == 0);
    printf("add %d\n", class_addMethod(derived, answer, (IMP)two, "i@:"));
    printf("added %d %d\n", asked((id)object, "answer"), class_getInstanceMethod(derived, answer) == class_getInstanceMethod(base, answer));
    printf("add again %d\n", class_addMethod(derived, answer, (IMP)three, "i@:"));
    printf("kept %d\n", asked((id)object, "answer"));
    IMP old = class_replaceMethod(derived, answer, (IMP)three, "i@:");
    printf("replaced %d %d\n", old == (IMP)two, asked((id)object, "answer"));
    printf("replace new %d\n", class_replaceMethod(derived, sel_getUid("extra"), (IMP)four, "i@:") == 0);
    printf("extra %d\n", asked((id)object, "extra"));
    old = method_setImplementation(class_getInstanceMethod(derived, answer), (IMP)four);
    printf("set %d %d\n", old == (IMP)three, asked((id)object, "answer"));
    Base *plain = [[Base alloc] init];
    printf("base %d\n", asked((id)plain, "answer"));

    Ivar kept = class_getInstanceVariable(derived, "kept");
    Ivar more = class_getInstanceVariable(derived, "more");
    printf("ivar %s %s %ld %ld %ld %d\n", ivar_getName(kept), ivar_getName(more), ivar_getOffset(kept), ivar_getOffset(more), ivar_getOffset(class_getInstanceVariable(base, "letter")), class_getInstanceVariable(base, "more") == 0);
    object_setIvar((id)object, more, (id)plain);
    printf("ivar value %d %d\n", object_getIvar((id)object, more) == (id)plain, object->more == (id)plain);

    Base *value = [[Base alloc] init];
    value->number = 8;
    objc_setProperty((id)object, answer, ivar_getOffset(kept), (id)value, 0, 0);
    [value release];
    printf("property %d\n", objc_getProperty((id)object, answer, ivar_getOffset(kept), 0) == (id)value);
    objc_setProperty((id)object, answer, ivar_getOffset(kept), 0, 1, 0);
    printf("property cleared %d\n", object->kept == 0);

    id weak = 0;
    id other = 0;
    Base *watched = [[Base alloc] init];
    watched->number = 9;
    printf("store %d\n", objc_storeWeak(&weak, (id)watched) == (id)watched);
    objc_storeWeak(&other, (id)watched);
    void *inner = objc_autoreleasePoolPush();
    printf("load %d %d\n", objc_loadWeak(&weak) == (id)watched, weak == (id)watched);
    objc_autoreleasePoolPop(inner);
    objc_destroyWeak(&other);
    [watched release];
    printf("after %d %d\n", weak == 0, other == (id)watched);
    printf("load after %d\n", objc_loadWeak(&weak) == 0);
    objc_destroyWeak(&weak);
    printf("store nil %d\n", objc_storeWeak(&weak, 0) == 0);

    [object release];
    [plain release];
    objc_autoreleasePoolPop(pool);
    return 0;
}
