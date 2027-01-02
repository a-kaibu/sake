// The text of the constant strings an app imports from Foundation and AppKit, and what the geometry functions
// of Foundation answer. Declares what it uses; needs no SDK header.
typedef unsigned long NSUInteger;
typedef signed char BOOL;
typedef struct CGPoint {
    double x;
    double y;
} NSPoint;
typedef struct CGSize {
    double width;
    double height;
} NSSize;
typedef struct CGRect {
    NSPoint origin;
    NSSize size;
} NSRect;
__attribute__((objc_root_class))
@interface NSObject {
    Class isa;
}
@end
@interface NSString : NSObject
- (const char *)UTF8String;
@end
extern NSString *const NSApplicationDidUpdateNotification;
extern NSString *const NSControlTextDidBeginEditingNotification;
extern NSString *const NSControlTextDidEndEditingNotification;
extern NSString *const NSDeviceRGBColorSpace;
extern NSString *const NSEventTrackingRunLoopMode;
extern NSString *const NSFileSystemFileNumber;
extern NSString *const NSFilenamesPboardType;
extern NSString *const NSFontAttributeName;
extern NSString *const NSLocalizedDescriptionKey;
extern NSString *const NSModalPanelRunLoopMode;
extern NSString *const NSStringPboardType;
extern NSString *const NSTextDidBeginEditingNotification;
extern NSString *const NSTextDidEndEditingNotification;
extern NSString *const NSToolbarFlexibleSpaceItemIdentifier;
extern NSString *const NSToolbarSeparatorItemIdentifier;
extern NSString *const NSToolbarSpaceItemIdentifier;
extern NSString *const NSURLContentAccessDateKey;
extern NSString *const NSURLContentModificationDateKey;
extern NSString *const NSURLCreationDateKey;
extern NSString *const NSURLIsDirectoryKey;
extern NSString *const NSURLIsPackageKey;
extern NSString *const NSURLLinkCountKey;
extern NSString *const NSURLNameKey;
extern NSString *const NSURLParentDirectoryURLKey;
extern NSString *const NSURLTotalFileAllocatedSizeKey;
extern NSString *const NSURLTotalFileSizeKey;
extern NSString *const NSURLVolumeAvailableCapacityKey;
extern NSString *const NSURLVolumeTotalCapacityKey;
extern NSString *const NSURLVolumeURLKey;
extern NSString *const NSWindowDidBecomeKeyNotification;
extern NSString *const NSWindowDidBecomeMainNotification;
extern NSString *const NSWindowDidResignKeyNotification;
extern NSString *const NSWindowDidResignMainNotification;
extern NSString *const NSWindowWillCloseNotification;
extern NSString *const NSWorkspaceRecycleOperation;
extern const NSPoint NSZeroPoint;
extern const NSRect NSZeroRect;
BOOL NSEqualRects(NSRect a, NSRect b);
BOOL NSEqualSizes(NSSize a, NSSize b);
BOOL NSIntersectsRect(NSRect a, NSRect b);
BOOL NSPointInRect(NSPoint point, NSRect rect);
void NSDivideRect(NSRect rect, NSRect *slice, NSRect *remainder, double amount, NSUInteger edge);

int printf(const char *, ...);

static void show(NSRect rect) {
    printf(" {%g %g %g %g}", rect.origin.x, rect.origin.y, rect.size.width, rect.size.height);
}

static const NSRect rects[] = {
    {{0, 0}, {10, 10}}, {{5, 5}, {10, 10}}, {{10, 0}, {5, 5}}, {{2, 2}, {3, 3}}, {{0, 0}, {0, 10}},
    {{0, 0}, {-4, 10}}, {{-5, -5}, {5, 5}}, {{0, 0}, {0, 0}}, {{1, 1}, {0, 0}}, {{9.5, 9.5}, {1, 1}},
    {{10, 10}, {-5, -5}},
};
static const NSPoint points[] = {{0, 0}, {10, 10}, {10, 5}, {5, 10}, {9.999, 9.999}, {-1, 5}, {5, 5}, {0, 5}, {-2, 5}};
static const double amounts[] = {0, 3, 10, 12, -1};

int main(void) {
    printf("NSApplicationDidUpdateNotification [%s]\n", [NSApplicationDidUpdateNotification UTF8String]);
    printf("NSControlTextDidBeginEditingNotification [%s]\n", [NSControlTextDidBeginEditingNotification UTF8String]);
    printf("NSControlTextDidEndEditingNotification [%s]\n", [NSControlTextDidEndEditingNotification UTF8String]);
    printf("NSDeviceRGBColorSpace [%s]\n", [NSDeviceRGBColorSpace UTF8String]);
    printf("NSEventTrackingRunLoopMode [%s]\n", [NSEventTrackingRunLoopMode UTF8String]);
    printf("NSFileSystemFileNumber [%s]\n", [NSFileSystemFileNumber UTF8String]);
    printf("NSFilenamesPboardType [%s]\n", [NSFilenamesPboardType UTF8String]);
    printf("NSFontAttributeName [%s]\n", [NSFontAttributeName UTF8String]);
    printf("NSLocalizedDescriptionKey [%s]\n", [NSLocalizedDescriptionKey UTF8String]);
    printf("NSModalPanelRunLoopMode [%s]\n", [NSModalPanelRunLoopMode UTF8String]);
    printf("NSStringPboardType [%s]\n", [NSStringPboardType UTF8String]);
    printf("NSTextDidBeginEditingNotification [%s]\n", [NSTextDidBeginEditingNotification UTF8String]);
    printf("NSTextDidEndEditingNotification [%s]\n", [NSTextDidEndEditingNotification UTF8String]);
    printf("NSToolbarFlexibleSpaceItemIdentifier [%s]\n", [NSToolbarFlexibleSpaceItemIdentifier UTF8String]);
    printf("NSToolbarSeparatorItemIdentifier [%s]\n", [NSToolbarSeparatorItemIdentifier UTF8String]);
    printf("NSToolbarSpaceItemIdentifier [%s]\n", [NSToolbarSpaceItemIdentifier UTF8String]);
    printf("NSURLContentAccessDateKey [%s]\n", [NSURLContentAccessDateKey UTF8String]);
    printf("NSURLContentModificationDateKey [%s]\n", [NSURLContentModificationDateKey UTF8String]);
    printf("NSURLCreationDateKey [%s]\n", [NSURLCreationDateKey UTF8String]);
    printf("NSURLIsDirectoryKey [%s]\n", [NSURLIsDirectoryKey UTF8String]);
    printf("NSURLIsPackageKey [%s]\n", [NSURLIsPackageKey UTF8String]);
    printf("NSURLLinkCountKey [%s]\n", [NSURLLinkCountKey UTF8String]);
    printf("NSURLNameKey [%s]\n", [NSURLNameKey UTF8String]);
    printf("NSURLParentDirectoryURLKey [%s]\n", [NSURLParentDirectoryURLKey UTF8String]);
    printf("NSURLTotalFileAllocatedSizeKey [%s]\n", [NSURLTotalFileAllocatedSizeKey UTF8String]);
    printf("NSURLTotalFileSizeKey [%s]\n", [NSURLTotalFileSizeKey UTF8String]);
    printf("NSURLVolumeAvailableCapacityKey [%s]\n", [NSURLVolumeAvailableCapacityKey UTF8String]);
    printf("NSURLVolumeTotalCapacityKey [%s]\n", [NSURLVolumeTotalCapacityKey UTF8String]);
    printf("NSURLVolumeURLKey [%s]\n", [NSURLVolumeURLKey UTF8String]);
    printf("NSWindowDidBecomeKeyNotification [%s]\n", [NSWindowDidBecomeKeyNotification UTF8String]);
    printf("NSWindowDidBecomeMainNotification [%s]\n", [NSWindowDidBecomeMainNotification UTF8String]);
    printf("NSWindowDidResignKeyNotification [%s]\n", [NSWindowDidResignKeyNotification UTF8String]);
    printf("NSWindowDidResignMainNotification [%s]\n", [NSWindowDidResignMainNotification UTF8String]);
    printf("NSWindowWillCloseNotification [%s]\n", [NSWindowWillCloseNotification UTF8String]);
    printf("NSWorkspaceRecycleOperation [%s]\n", [NSWorkspaceRecycleOperation UTF8String]);
    printf("zero %g %g", NSZeroPoint.x, NSZeroPoint.y);
    show(NSZeroRect);
    printf("\n");
    for (int a = 0; a < 11; a++) {
        for (int b = 0; b < 11; b++) {
            printf("pair %d %d %d %d %d\n", a, b, NSEqualRects(rects[a], rects[b]), NSIntersectsRect(rects[a], rects[b]), NSEqualSizes(rects[a].size, rects[b].size));
        }
        for (int p = 0; p < 9; p++) {
            printf("inside %d %d %d\n", a, p, NSPointInRect(points[p], rects[a]));
        }
        for (int amount = 0; amount < 5; amount++) {
            for (NSUInteger edge = 0; edge < 4; edge++) {
                NSRect slice = NSZeroRect;
                NSRect remainder = NSZeroRect;
                NSDivideRect(rects[a], &slice, &remainder, amounts[amount], edge);
                printf("divide %d %d %lu", a, amount, edge);
                show(slice);
                show(remainder);
                printf("\n");
            }
        }
    }
    return 0;
}
