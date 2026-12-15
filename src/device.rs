//! Screen facts the UI sizes itself by: pixels per point (density) and the
//! safe area (notch / Dynamic Island / home indicator) on phones.
//!
//! Desktop previews: `NEXUS_DENSITY=3` and `NEXUS_SAFE=l,t,r,b` (pixels).

use std::sync::OnceLock;

/// Pixels per point/dp (iPhone 16: 3, a typical Android phone: 2.6-3.5).
/// None when the platform doesn't say.
pub fn density() -> Option<f32> {
    static D: OnceLock<Option<f32>> = OnceLock::new();
    D.get_or_init(|| {
        if let Some(v) = std::env::var("NEXUS_DENSITY").ok().and_then(|v| v.parse::<f32>().ok()) {
            return Some(v);
        }
        #[cfg(target_os = "ios")]
        return ios::scale();
        #[cfg(target_os = "android")]
        return android::density();
        #[allow(unreachable_code)]
        None
    })
    .filter(|d| d.is_finite() && *d >= 0.75 && *d <= 6.0)
}

/// Safe-area insets in pixels: (left, top, right, bottom).
pub fn safe_insets() -> [f32; 4] {
    if let Ok(v) = std::env::var("NEXUS_SAFE") {
        let p: Vec<f32> = v.split(',').filter_map(|x| x.trim().parse().ok()).collect();
        if p.len() == 4 {
            return [p[0], p[1], p[2], p[3]];
        }
    }
    #[cfg(target_os = "ios")]
    return ios::safe_insets();
    #[allow(unreachable_code)]
    [0.0; 4]
}

#[cfg(target_os = "ios")]
mod ios {
    use std::ffi::{c_char, c_void};
    type Id = *mut c_void;
    type Sel = *const c_void;

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Insets {
        top: f64,
        left: f64,
        bottom: f64,
        right: f64,
    }

    #[link(name = "objc", kind = "dylib")]
    extern "C" {
        fn objc_getClass(name: *const c_char) -> Id;
        fn sel_registerName(name: *const c_char) -> Sel;
        fn objc_msgSend();
    }

    pub fn scale() -> Option<f32> {
        unsafe {
            let send0: extern "C" fn(Id, Sel) -> Id = std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            let send_f: extern "C" fn(Id, Sel) -> f64 = std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            let cls = objc_getClass(c"UIScreen".as_ptr());
            if cls.is_null() {
                return None;
            }
            let screen = send0(cls, sel_registerName(c"mainScreen".as_ptr()));
            if screen.is_null() {
                return None;
            }
            Some(send_f(screen, sel_registerName(c"scale".as_ptr())) as f32)
        }
    }

    /// The key window's safe area (it changes when the phone rotates).
    pub fn safe_insets() -> [f32; 4] {
        unsafe {
            let send0: extern "C" fn(Id, Sel) -> Id = std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            // arm64: struct returns go through plain objc_msgSend.
            let send_ins: extern "C" fn(Id, Sel) -> Insets = std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            let app_cls = objc_getClass(c"UIApplication".as_ptr());
            if app_cls.is_null() {
                return [0.0; 4];
            }
            let app = send0(app_cls, sel_registerName(c"sharedApplication".as_ptr()));
            if app.is_null() {
                return [0.0; 4];
            }
            let windows = send0(app, sel_registerName(c"windows".as_ptr()));
            if windows.is_null() {
                return [0.0; 4];
            }
            let win = send0(windows, sel_registerName(c"firstObject".as_ptr()));
            if win.is_null() {
                return [0.0; 4];
            }
            let i = send_ins(win, sel_registerName(c"safeAreaInsets".as_ptr()));
            let s = scale().unwrap_or(1.0);
            let v = [i.left as f32 * s, i.top as f32 * s, i.right as f32 * s, i.bottom as f32 * s];
            if v.iter().all(|x| x.is_finite() && *x >= 0.0 && *x < 400.0) {
                v
            } else {
                [0.0; 4]
            }
        }
    }
}

#[cfg(target_os = "android")]
mod android {
    use macroquad::miniquad::native::android;

    pub fn density() -> Option<f32> {
        unsafe {
            let env = android::attach_jni_env();
            let activity = *std::ptr::addr_of!(android::ACTIVITY);
            if env.is_null() || activity.is_null() {
                return None;
            }
            let res = macroquad::miniquad::call_object_method!(env, activity, "getResources", "()Landroid/content/res/Resources;");
            if res.is_null() {
                return None;
            }
            let dm = macroquad::miniquad::call_object_method!(env, res, "getDisplayMetrics", "()Landroid/util/DisplayMetrics;");
            if dm.is_null() {
                return None;
            }
            let get_class = (**env).GetObjectClass.unwrap();
            let get_field = (**env).GetFieldID.unwrap();
            let get_float = (**env).GetFloatField.unwrap();
            let cls = get_class(env, dm);
            let fid = get_field(env, cls, c"density".as_ptr(), c"F".as_ptr());
            if fid.is_null() {
                return None;
            }
            Some(get_float(env, dm, fid))
        }
    }
}
