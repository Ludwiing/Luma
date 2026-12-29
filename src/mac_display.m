// Puente local y opcional para macOS. Las cuatro clases CGVirtualDisplay*
// no forman parte del SDK público. No se enlazan sus símbolos de clase.
#import <CoreGraphics/CoreGraphics.h>
#import <Foundation/Foundation.h>
#import <dispatch/dispatch.h>
#include <stdint.h>
#include <unistd.h>

@protocol LumaDescriptor <NSObject>
@property(copy) NSString *name;
@property uint32_t vendorID, productID, serialNum, serialNumber;
@property uint32_t maxPixelsWide, maxPixelsHigh;
@property CGSize sizeInMillimeters;
@property CGPoint whitePoint, redPrimary, greenPrimary, bluePrimary;
@property(strong) dispatch_queue_t queue;
@end

@protocol LumaMode
- (instancetype)initWithWidth:(uint32_t)width height:(uint32_t)height refreshRate:(double)rate;
@end

@protocol LumaSettings
@property uint32_t hiDPI;
@property(strong) NSArray *modes;
@end

@protocol LumaMonitor
- (instancetype)initWithDescriptor:(id)descriptor;
- (BOOL)applySettings:(id)settings;
- (CGDirectDisplayID)displayID;
@end

// Detectar capacidades antes de activar la opción en el menú. No se modifica
// la topología de pantallas durante la detección.
int luma_mac_available(void) {
    @autoreleasepool {
        Class monitor = NSClassFromString(@"CGVirtualDisplay");
        Class descriptor = NSClassFromString(@"CGVirtualDisplayDescriptor");
        Class settings = NSClassFromString(@"CGVirtualDisplaySettings");
        Class mode = NSClassFromString(@"CGVirtualDisplayMode");
        return [monitor instancesRespondToSelector:@selector(initWithDescriptor:)] &&
               [monitor instancesRespondToSelector:@selector(applySettings:)] &&
               [monitor instancesRespondToSelector:@selector(displayID)] &&
               [mode instancesRespondToSelector:@selector(initWithWidth:height:refreshRate:)] &&
               [settings instancesRespondToSelector:@selector(setModes:)] &&
               [settings instancesRespondToSelector:@selector(setHiDPI:)] &&
               [descriptor instancesRespondToSelector:@selector(setQueue:)] &&
               [descriptor instancesRespondToSelector:@selector(setMaxPixelsWide:)] &&
               [descriptor instancesRespondToSelector:@selector(setMaxPixelsHigh:)] &&
               [descriptor instancesRespondToSelector:@selector(setSerialNum:)] &&
               CGMainDisplayID() != kCGNullDirectDisplay;
    }
}

// El llamante de Rust recibe la única referencia retenida. Los errores se
// notifican sin dejar una excepción Objective-C cruzar el límite de FFI.
void *luma_mac_create(uint32_t width, uint32_t height, uint32_t fps, uint32_t *displayID) {
    @autoreleasepool {
        @try {
            if (!luma_mac_available()) return NULL;
            CGDirectDisplayID previous[64];
            uint32_t count = 0;
            if (CGGetOnlineDisplayList(64, previous, &count) != kCGErrorSuccess || count >= 64) {
                return NULL;
            }
            Class descriptorType = NSClassFromString(@"CGVirtualDisplayDescriptor");
            id<LumaDescriptor> descriptor = [[descriptorType alloc] init];
            descriptor.name = @"Luma";
            descriptor.vendorID = 0x32AD;
            descriptor.productID = 1;
            descriptor.serialNum = (uint32_t)getpid();
            if ([descriptor respondsToSelector:@selector(setSerialNumber:)]) {
                descriptor.serialNumber = (uint32_t)getpid();
            }
            descriptor.queue = dispatch_get_global_queue(QOS_CLASS_USER_INITIATED, 0);
            descriptor.maxPixelsWide = width;
            descriptor.maxPixelsHigh = height;
            // 110 ppp lógicos y cromaticidades sRGB con blanco D65.
            descriptor.sizeInMillimeters = CGSizeMake(width * 25.4 / 110, height * 25.4 / 110);
            descriptor.whitePoint = CGPointMake(0.3127, 0.3290);
            descriptor.redPrimary = CGPointMake(0.64, 0.33);
            descriptor.greenPrimary = CGPointMake(0.30, 0.60);
            descriptor.bluePrimary = CGPointMake(0.15, 0.06);

            Class modeType = NSClassFromString(@"CGVirtualDisplayMode");
            id<LumaMode> mode = [(id<LumaMode>)[modeType alloc] initWithWidth:width
                                                                     height:height
                                                                refreshRate:(double)fps];
            if (!mode) return NULL;
            Class settingsType = NSClassFromString(@"CGVirtualDisplaySettings");
            id<LumaSettings> settings = [[settingsType alloc] init];
            settings.hiDPI = 0;
            settings.modes = @[mode];

            Class monitorType = NSClassFromString(@"CGVirtualDisplay");
            id<LumaMonitor> monitor = [(id<LumaMonitor>)[monitorType alloc] initWithDescriptor:descriptor];
            if (!monitor || ![monitor applySettings:settings]) return NULL;
            CGDirectDisplayID newID = [monitor displayID];
            if (newID == kCGNullDirectDisplay) return NULL;
            for (uint32_t i = 0; i < count; i++) {
                if (previous[i] == newID) return NULL;
            }
            *displayID = newID;
            return (__bridge_retained void *)monitor;
        } @catch (NSException *exception) {
            return NULL;
        }
    }
}

int luma_mac_ready(uint32_t displayID, uint32_t width, uint32_t height) {
    return CGDisplayIsActive(displayID) && !CGDisplayIsMain(displayID) &&
           !CGDisplayIsInMirrorSet(displayID) &&
           CGDisplayPixelsWide(displayID) == width && CGDisplayPixelsHigh(displayID) == height;
}

void luma_mac_release(void *handle) {
    @autoreleasepool {
        // ARC retira la pantalla al soltar la última referencia a CGVirtualDisplay.
        id monitor = (__bridge_transfer id)handle;
        (void)monitor;
    }
}
