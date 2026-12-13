//! A headless OpenGL ES 3 context on one of the computer's GPUs, through
//! EGL's device platform (`EGL_EXT_device_enumeration`,
//! `EGL_EXT_platform_device`): no window, no display server.
//!
//! The dozen EGL calls are declared here by hand, linked against glvnd's
//! `libEGL`, rather than adding a crate for them: `glutin_egl_sys` is in the
//! lock file but only for Slint's desktop backends, which this crate never
//! builds. The extension calls come from `eglGetProcAddress`.

use std::ffi::{CStr, c_char, c_void};

type Display = *mut c_void;
type Config = *mut c_void;
type Context = *mut c_void;
type Surface = *mut c_void;
type Device = *mut c_void;

const NONE: i32 = 0x3038;
const EXTENSIONS: i32 = 0x3055;
const OPENGL_ES_API: u32 = 0x30A0;
const RENDERABLE_TYPE: i32 = 0x3040;
const OPENGL_ES3_BIT: i32 = 0x40;
const SURFACE_TYPE: i32 = 0x3033;
const PBUFFER_BIT: i32 = 0x1;
const RED_SIZE: i32 = 0x3024;
const GREEN_SIZE: i32 = 0x3023;
const BLUE_SIZE: i32 = 0x3022;
const ALPHA_SIZE: i32 = 0x3021;
const WIDTH: i32 = 0x3057;
const HEIGHT: i32 = 0x3056;
const CONTEXT_MAJOR_VERSION: i32 = 0x3098;
const CONTEXT_MINOR_VERSION: i32 = 0x30FB;
const PLATFORM_DEVICE_EXT: u32 = 0x313F;
const DRM_DEVICE_FILE_EXT: i32 = 0x3233;

#[link(name = "EGL")]
unsafe extern "C" {
    fn eglGetProcAddress(name: *const c_char) -> *mut c_void;
    fn eglGetError() -> i32;
    fn eglInitialize(display: Display, major: *mut i32, minor: *mut i32) -> u32;
    fn eglTerminate(display: Display) -> u32;
    fn eglBindAPI(api: u32) -> u32;
    fn eglChooseConfig(
        display: Display,
        attributes: *const i32,
        configs: *mut Config,
        size: i32,
        count: *mut i32,
    ) -> u32;
    fn eglCreateContext(
        display: Display,
        config: Config,
        share: Context,
        attributes: *const i32,
    ) -> Context;
    fn eglDestroyContext(display: Display, context: Context) -> u32;
    fn eglCreatePbufferSurface(display: Display, config: Config, attributes: *const i32)
    -> Surface;
    fn eglDestroySurface(display: Display, surface: Surface) -> u32;
    fn eglMakeCurrent(display: Display, draw: Surface, read: Surface, context: Context) -> u32;
}

type QueryDevices = unsafe extern "C" fn(i32, *mut Device, *mut i32) -> u32;
type QueryDeviceString = unsafe extern "C" fn(Device, i32) -> *const c_char;
type GetPlatformDisplay = unsafe extern "C" fn(u32, *mut c_void, *const i32) -> Display;

/// One GPU EGL can render on.
pub struct GpuDevice {
    pub index: usize,
    handle: Device,
    /// `/dev/dri/cardN`, when the driver says.
    pub drm: Option<String>,
    pub extensions: String,
}

impl GpuDevice {
    /// Mesa's software renderer, the last resort.
    pub fn software(&self) -> bool {
        self.extensions.contains("EGL_MESA_device_software")
    }

    /// One of NVIDIA's GPUs, through its own driver.
    pub fn nvidia(&self) -> bool {
        self.extensions.contains("EGL_NV_device_cuda")
    }
}

fn proc<T>(name: &CStr) -> Result<T, String> {
    let address = unsafe { eglGetProcAddress(name.as_ptr()) };
    if address.is_null() {
        return Err(format!("EGL has no {}", name.to_string_lossy()));
    }
    // SAFETY: the caller names a function pointer type matching `name`.
    Ok(unsafe { std::mem::transmute_copy::<*mut c_void, T>(&address) })
}

fn string(pointer: *const c_char) -> String {
    if pointer.is_null() {
        return String::new();
    }
    unsafe { CStr::from_ptr(pointer) }
        .to_string_lossy()
        .into_owned()
}

/// Every EGL device, in EGL's order.
pub fn devices() -> Result<Vec<GpuDevice>, String> {
    let query: QueryDevices = proc(c"eglQueryDevicesEXT")?;
    let query_string: QueryDeviceString = proc(c"eglQueryDeviceStringEXT")?;
    let mut count = 0;
    if unsafe { query(0, std::ptr::null_mut(), &mut count) } == 0 {
        return Err(format!("eglQueryDevicesEXT failed ({:#x})", unsafe {
            eglGetError()
        }));
    }
    let mut handles = vec![std::ptr::null_mut(); count.max(0) as usize];
    if unsafe { query(count, handles.as_mut_ptr(), &mut count) } == 0 {
        return Err("eglQueryDevicesEXT failed".to_owned());
    }
    handles.truncate(count.max(0) as usize);
    Ok(handles
        .into_iter()
        .enumerate()
        .map(|(index, handle)| {
            let extensions = string(unsafe { query_string(handle, EXTENSIONS) });
            let drm = extensions
                .contains("EGL_EXT_device_drm")
                .then(|| string(unsafe { query_string(handle, DRM_DEVICE_FILE_EXT) }))
                .filter(|file| !file.is_empty());
            GpuDevice {
                index,
                handle,
                drm,
                extensions,
            }
        })
        .collect())
}

/// A current ES 3 context on one device. Dropping it destroys it.
pub struct Headless {
    display: Display,
    context: Context,
    surface: Surface,
}

impl Headless {
    pub fn new(device: &GpuDevice) -> Result<Self, String> {
        let platform: GetPlatformDisplay = proc(c"eglGetPlatformDisplayEXT")?;
        unsafe {
            let display = platform(PLATFORM_DEVICE_EXT, device.handle, [NONE].as_ptr());
            if display.is_null() {
                return Err(format!("no EGL display on device {}", device.index));
            }
            let (mut major, mut minor) = (0, 0);
            if eglInitialize(display, &mut major, &mut minor) == 0 {
                return Err(format!(
                    "eglInitialize failed on device {} ({:#x})",
                    device.index,
                    eglGetError()
                ));
            }
            let fail = |what: &str| {
                let error = eglGetError();
                eglTerminate(display);
                Err(format!(
                    "{what} failed on device {} ({error:#x})",
                    device.index
                ))
            };
            if eglBindAPI(OPENGL_ES_API) == 0 {
                return fail("eglBindAPI");
            }
            let attributes = [
                RENDERABLE_TYPE,
                OPENGL_ES3_BIT,
                SURFACE_TYPE,
                PBUFFER_BIT,
                RED_SIZE,
                8,
                GREEN_SIZE,
                8,
                BLUE_SIZE,
                8,
                ALPHA_SIZE,
                8,
                NONE,
            ];
            let mut config = std::ptr::null_mut();
            let mut found = 0;
            if eglChooseConfig(display, attributes.as_ptr(), &mut config, 1, &mut found) == 0
                || found < 1
            {
                return fail("eglChooseConfig (ES 3, RGBA8, pbuffer)");
            }
            // The newest ES 3 the driver gives.
            let context = [(3, 2), (3, 1), (3, 0)].iter().find_map(|&(major, minor)| {
                let attributes = [
                    CONTEXT_MAJOR_VERSION,
                    major,
                    CONTEXT_MINOR_VERSION,
                    minor,
                    NONE,
                ];
                let context =
                    eglCreateContext(display, config, std::ptr::null_mut(), attributes.as_ptr());
                (!context.is_null()).then_some(context)
            });
            let Some(context) = context else {
                return fail("eglCreateContext (ES 3)");
            };
            // A pixel-sized surface to be current on: everything draws into
            // framebuffers of our own.
            let surface =
                eglCreatePbufferSurface(display, config, [WIDTH, 16, HEIGHT, 16, NONE].as_ptr());
            if surface.is_null() {
                eglDestroyContext(display, context);
                return fail("eglCreatePbufferSurface");
            }
            if eglMakeCurrent(display, surface, surface, context) == 0 {
                eglDestroySurface(display, surface);
                eglDestroyContext(display, context);
                return fail("eglMakeCurrent");
            }
            Ok(Self {
                display,
                context,
                surface,
            })
        }
    }

    /// The GL function `name`, for `glow`.
    pub fn proc_address(name: &CStr) -> *const c_void {
        unsafe { eglGetProcAddress(name.as_ptr()) }
    }
}

impl Drop for Headless {
    fn drop(&mut self) {
        unsafe {
            eglMakeCurrent(
                self.display,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            );
            eglDestroySurface(self.display, self.surface);
            eglDestroyContext(self.display, self.context);
            eglTerminate(self.display);
        }
    }
}
