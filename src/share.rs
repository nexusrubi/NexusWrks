//! Puts exported files where people can see them:
//! - Android: the shared Downloads folder (Files app > Downloads > Zalinius), through
//!   Android's MediaStore on Android 10+, or a direct write plus media scan before that.
//! - iPhone / iPad: the "Save to Files" sheet (the file also stays in
//!   Files > On My iPhone > Zalinius).
//!
//! Everything here fails softly: the file is always saved in the app folder first.

#[allow(unused_imports)]
use std::path::{Path, PathBuf};

/// What happened to the public copy, for the toast.
pub enum Published {
    /// Copied into the shared Downloads folder under this name.
    Downloads(String),
    /// The Save to Files sheet is open.
    SaveSheet,
    /// Nothing extra on this platform (desktop: the file is already in Documents).
    None,
    /// The public copy failed (the file is still in the app folder).
    Failed(String),
}

pub fn publish(paths: &[PathBuf]) -> Published {
    if paths.is_empty() {
        return Published::None;
    }
    #[cfg(target_os = "android")]
    return android::publish(paths);
    #[cfg(target_os = "ios")]
    return ios::publish(paths);
    #[allow(unreachable_code)]
    Published::None
}

/// The last exported file that can be shared: (uri or path, mime). On Android the
/// share menu only opens when the person taps Share: opening it by itself took them
/// out of the app straight after every export, and Android could close the app
/// while they were away.
static SHARE: std::sync::Mutex<Option<(String, String)>> = std::sync::Mutex::new(None);
/// A new export is ready to be offered (its file name), taken once by the app.
static NEW_EXPORT: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

#[allow(dead_code)]
fn offer(target: String, mime: &str, name: String) {
    *SHARE.lock().unwrap_or_else(|e| e.into_inner()) = Some((target, mime.to_string()));
    *NEW_EXPORT.lock().unwrap_or_else(|e| e.into_inner()) = Some(name);
}

/// The file name of an export that just finished (once), for the "Exported" card.
pub fn take_new_export() -> Option<String> {
    NEW_EXPORT.lock().unwrap_or_else(|e| e.into_inner()).take()
}

/// True when this device has a share menu for exports (Android).
pub fn can_share() -> bool {
    cfg!(target_os = "android") && SHARE.lock().map_or(false, |s| s.is_some())
}

/// Opens the share menu (Save to Drive, send to Discord...) for the last export.
pub fn share_last() {
    #[cfg(target_os = "android")]
    {
        let t = SHARE.lock().unwrap_or_else(|e| e.into_inner()).clone();
        if let Some((target, mime)) = t {
            android::share_now(&target, &mime);
        }
    }
}

#[allow(dead_code)]
pub fn mime_of(p: &Path) -> &'static str {
    match p.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase().as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "mp4" => "video/mp4",
        "gif" => "image/gif",
        "wav" => "audio/wav",
        // Keeps .rbxm / .obj / .glb names as they are (other types can get an extension added).
        _ => "application/octet-stream",
    }
}

/// Asks the screen for its fastest refresh rate (90/120 Hz phones run at 60 otherwise).
/// Returns the rate picked, if any.
pub fn high_refresh() -> Option<f32> {
    #[cfg(target_os = "android")]
    return android::high_refresh();
    #[allow(unreachable_code)]
    None
}

#[cfg(target_os = "android")]
pub use android::call2 as android_call2;

#[cfg(target_os = "android")]
mod android {
    use super::*;
    use macroquad::miniquad::native::android::{self, ndk_sys};
    use std::ffi::{c_char, CString};

    type Env = *mut ndk_sys::JNIEnv;
    type Obj = ndk_sys::jobject;

    unsafe fn clear(env: Env) -> bool {
        if ((**env).ExceptionCheck.unwrap())(env) != 0 {
            ((**env).ExceptionClear.unwrap())(env);
            return true;
        }
        false
    }

    unsafe fn jstr(env: Env, s: &str) -> Obj {
        let c = CString::new(s).unwrap_or_default();
        ((**env).NewStringUTF.unwrap())(env, c.as_ptr())
    }

    unsafe fn class(env: Env, name: &std::ffi::CStr) -> Option<Obj> {
        let c = ((**env).FindClass.unwrap())(env, name.as_ptr());
        if clear(env) || c.is_null() {
            None
        } else {
            Some(c)
        }
    }

    /// Looks a method up without panicking when it is missing (old Android versions).
    unsafe fn method(env: Env, obj: Obj, name: &std::ffi::CStr, sig: &std::ffi::CStr) -> Option<ndk_sys::jmethodID> {
        let cls = ((**env).GetObjectClass.unwrap())(env, obj);
        let m = ((**env).GetMethodID.unwrap())(env, cls, name.as_ptr(), sig.as_ptr());
        if clear(env) || m.is_null() {
            None
        } else {
            Some(m)
        }
    }

    unsafe fn sdk_int(env: Env) -> i32 {
        let Some(cls) = class(env, c"android/os/Build$VERSION") else { return 0 };
        let f = ((**env).GetStaticFieldID.unwrap())(env, cls, c"SDK_INT".as_ptr(), c"I".as_ptr());
        if clear(env) || f.is_null() {
            return 0;
        }
        ((**env).GetStaticIntField.unwrap())(env, cls, f)
    }

    unsafe fn string_array(env: Env, items: &[&str]) -> Option<Obj> {
        let cls = class(env, c"java/lang/String")?;
        let arr = ((**env).NewObjectArray.unwrap())(env, items.len() as i32, cls, std::ptr::null_mut());
        if clear(env) || arr.is_null() {
            return None;
        }
        for (i, s) in items.iter().enumerate() {
            let js = jstr(env, s);
            ((**env).SetObjectArrayElement.unwrap())(env, arr, i as i32, js);
            ((**env).DeleteLocalRef.unwrap())(env, js);
        }
        Some(arr)
    }

    /// Picks the display mode with the highest refresh rate at the current resolution
    /// (WindowManager.LayoutParams.preferredDisplayModeId, Android 6+). Every failure is
    /// a Java exception that is cleared, so this can never take the app down.
    pub fn high_refresh() -> Option<f32> {
        unsafe {
            let env = android::attach_jni_env();
            let activity = *std::ptr::addr_of!(android::ACTIVITY);
            if env.is_null() || activity.is_null() || sdk_int(env) < 23 {
                return None;
            }
            let obj = |o: Obj, name: &std::ffi::CStr, sig: &std::ffi::CStr| -> Option<Obj> {
                let m = method(env, o, name, sig)?;
                let r = ((**env).CallObjectMethod.unwrap())(env, o, m);
                if clear(env) || r.is_null() {
                    None
                } else {
                    Some(r)
                }
            };
            let int = |o: Obj, name: &std::ffi::CStr| -> Option<i32> {
                let m = method(env, o, name, c"()I")?;
                let r = ((**env).CallIntMethod.unwrap())(env, o, m);
                if clear(env) {
                    None
                } else {
                    Some(r)
                }
            };
            let window = obj(activity, c"getWindow", c"()Landroid/view/Window;")?;
            let wm = obj(activity, c"getWindowManager", c"()Landroid/view/WindowManager;")?;
            let display = obj(wm, c"getDefaultDisplay", c"()Landroid/view/Display;")?;
            let cur = obj(display, c"getMode", c"()Landroid/view/Display$Mode;")?;
            let (cw, ch) = (int(cur, c"getPhysicalWidth")?, int(cur, c"getPhysicalHeight")?);
            let modes = obj(display, c"getSupportedModes", c"()[Landroid/view/Display$Mode;")?;
            let n = ((**env).GetArrayLength.unwrap())(env, modes);
            let mut best: Option<(f32, i32)> = None;
            for i in 0..n {
                let m = ((**env).GetObjectArrayElement.unwrap())(env, modes, i);
                if clear(env) || m.is_null() {
                    continue;
                }
                let same = int(m, c"getPhysicalWidth") == Some(cw) && int(m, c"getPhysicalHeight") == Some(ch);
                let rate = method(env, m, c"getRefreshRate", c"()F").map(|f| ((**env).CallFloatMethod.unwrap())(env, m, f));
                let id = int(m, c"getModeId");
                if clear(env) {
                    continue;
                }
                if let (true, Some(r), Some(id)) = (same, rate, id) {
                    if r.is_finite() && best.map_or(true, |b| r > b.0) {
                        best = Some((r, id));
                    }
                }
                ((**env).DeleteLocalRef.unwrap())(env, m);
            }
            let (rate, id) = best?;
            let params = obj(window, c"getAttributes", c"()Landroid/view/WindowManager$LayoutParams;")?;
            let cls = ((**env).GetObjectClass.unwrap())(env, params);
            let f = ((**env).GetFieldID.unwrap())(env, cls, c"preferredDisplayModeId".as_ptr(), c"I".as_ptr());
            if clear(env) || f.is_null() {
                return None;
            }
            ((**env).SetIntField.unwrap())(env, params, f, id);
            let set = method(env, window, c"setAttributes", c"(Landroid/view/WindowManager$LayoutParams;)V")?;
            ((**env).CallVoidMethod.unwrap())(env, window, set, params);
            if clear(env) {
                return None;
            }
            Some(rate)
        }
    }

    pub fn publish(paths: &[PathBuf]) -> Published {
        unsafe {
            let env = android::attach_jni_env();
            let activity = *std::ptr::addr_of!(android::ACTIVITY);
            if env.is_null() || activity.is_null() {
                return Published::Failed("no Android activity".into());
            }
            let sdk = sdk_int(env);
            let mut last = String::new();
            let mut share_target = None;
            for p in paths {
                let r = if sdk >= 29 { media_store(env, activity, p) } else { legacy(env, activity, sdk, p) };
                match r {
                    Ok((name, target)) => {
                        last = name;
                        share_target = Some((target, mime_of(p)));
                    }
                    Err(e) => {
                        // The Downloads copy failed: the Share button can still send the app's
                        // own copy (only possible as a file on Android 9 and older).
                        if sdk < 29 {
                            let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("export").to_string();
                            offer(p.display().to_string(), mime_of(p), name);
                        }
                        return Published::Failed(e);
                    }
                }
            }
            // The share menu (Save to Drive, Discord...) waits for the Share button.
            if let Some((t, m)) = share_target {
                offer(t, m, last.clone());
            }
            Published::Downloads(last)
        }
    }

    /// The share menu for a file saved earlier (the Share button).
    /// Calls a `void name(String, String)` method of MainActivity (android/inject.java).
    pub fn call2(name: &std::ffi::CStr, a: &str, b: &str) -> bool {
        unsafe {
            let env = android::attach_jni_env();
            let activity = *std::ptr::addr_of!(android::ACTIVITY);
            if env.is_null() || activity.is_null() {
                return false;
            }
            match method(env, activity, name, c"(Ljava/lang/String;Ljava/lang/String;)V") {
                Some(m) => {
                    let (x, y) = (jstr(env, a), jstr(env, b));
                    ((**env).CallVoidMethod.unwrap())(env, activity, m, x, y);
                    !clear(env)
                }
                None => false,
            }
        }
    }

    pub fn share_now(target: &str, mime: &str) {
        unsafe {
            let env = android::attach_jni_env();
            let activity = *std::ptr::addr_of!(android::ACTIVITY);
            if !env.is_null() && !activity.is_null() {
                share(env, activity, target, mime);
            }
        }
    }

    /// Calls MainActivity.nexusShare (android/inject.java): Android's share menu.
    unsafe fn share(env: Env, activity: Obj, target: &str, mime: &str) {
        if let Some(m) = method(env, activity, c"nexusShare", c"(Ljava/lang/String;Ljava/lang/String;)V") {
            let (a, b) = (jstr(env, target), jstr(env, mime));
            ((**env).CallVoidMethod.unwrap())(env, activity, m, a, b);
            clear(env);
        }
    }

    /// The text of a Java object's toString().
    unsafe fn to_string(env: Env, o: Obj) -> Option<String> {
        let m = method(env, o, c"toString", c"()Ljava/lang/String;")?;
        let s = ((**env).CallObjectMethod.unwrap())(env, o, m);
        if clear(env) || s.is_null() {
            return None;
        }
        let c = ((**env).GetStringUTFChars.unwrap())(env, s, std::ptr::null_mut());
        if c.is_null() {
            return None;
        }
        let out = std::ffi::CStr::from_ptr(c).to_string_lossy().into_owned();
        ((**env).ReleaseStringUTFChars.unwrap())(env, s, c);
        Some(out)
    }

    /// Android 10+: a new item in MediaStore.Downloads under Download/Zalinius.
    /// Returns its name and content:// uri.
    unsafe fn media_store(env: Env, activity: Obj, p: &Path) -> Result<(String, String), String> {
        let bytes = std::fs::read(p).map_err(|e| e.to_string())?;
        let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("export").to_string();
        let gm = method(env, activity, c"getContentResolver", c"()Landroid/content/ContentResolver;").ok_or("no content resolver")?;
        let resolver = ((**env).CallObjectMethod.unwrap())(env, activity, gm);
        if clear(env) || resolver.is_null() {
            return Err("no content resolver".into());
        }
        // Replace an earlier export with the same name instead of piling up "name (1)".
        let dl = class(env, c"android/provider/MediaStore$Downloads").ok_or("no MediaStore.Downloads")?;
        let f = ((**env).GetStaticFieldID.unwrap())(env, dl, c"EXTERNAL_CONTENT_URI".as_ptr(), c"Landroid/net/Uri;".as_ptr());
        if clear(env) || f.is_null() {
            return Err("no Downloads uri".into());
        }
        let coll = ((**env).GetStaticObjectField.unwrap())(env, dl, f);
        if let Some(del) = method(env, resolver, c"delete", c"(Landroid/net/Uri;Ljava/lang/String;[Ljava/lang/String;)I") {
            let wh = jstr(env, "_display_name=? AND relative_path=?");
            if let Some(args) = string_array(env, &[&name, "Download/Zalinius/"]) {
                ((**env).CallIntMethod.unwrap())(env, resolver, del, wh, args);
                clear(env);
            }
        }
        let cv = {
            let cls = class(env, c"android/content/ContentValues").ok_or("no ContentValues")?;
            let init = ((**env).GetMethodID.unwrap())(env, cls, c"<init>".as_ptr(), c"()V".as_ptr());
            let o = ((**env).NewObject.unwrap())(env, cls, init);
            if clear(env) || o.is_null() {
                return Err("ContentValues failed".into());
            }
            o
        };
        let put = method(env, cv, c"put", c"(Ljava/lang/String;Ljava/lang/String;)V").ok_or("ContentValues.put missing")?;
        for (k, v) in [("_display_name", name.as_str()), ("mime_type", mime_of(p)), ("relative_path", "Download/Zalinius")] {
            let (jk, jv) = (jstr(env, k), jstr(env, v));
            ((**env).CallVoidMethod.unwrap())(env, cv, put, jk, jv);
            clear(env);
        }
        let ins = method(env, resolver, c"insert", c"(Landroid/net/Uri;Landroid/content/ContentValues;)Landroid/net/Uri;").ok_or("insert missing")?;
        let item = ((**env).CallObjectMethod.unwrap())(env, resolver, ins, coll, cv);
        if clear(env) || item.is_null() {
            return Err("Android refused to add the file to Downloads".into());
        }
        let open = method(env, resolver, c"openOutputStream", c"(Landroid/net/Uri;)Ljava/io/OutputStream;").ok_or("openOutputStream missing")?;
        let os = ((**env).CallObjectMethod.unwrap())(env, resolver, open, item);
        if clear(env) || os.is_null() {
            return Err("couldn't open the Downloads file".into());
        }
        let write = method(env, os, c"write", c"([BII)V").ok_or("write missing")?;
        // Write in chunks so a big file never needs one huge Java array.
        const CHUNK: usize = 1 << 20;
        let arr = ((**env).NewByteArray.unwrap())(env, CHUNK.min(bytes.len()).max(1) as i32);
        if clear(env) || arr.is_null() {
            return Err("out of memory".into());
        }
        for part in bytes.chunks(CHUNK) {
            ((**env).SetByteArrayRegion.unwrap())(env, arr, 0, part.len() as i32, part.as_ptr() as *const ndk_sys::jbyte);
            ((**env).CallVoidMethod.unwrap())(env, os, write, arr, 0 as i32, part.len() as i32);
            if clear(env) {
                return Err("writing to Downloads failed".into());
            }
        }
        if let Some(close) = method(env, os, c"close", c"()V") {
            ((**env).CallVoidMethod.unwrap())(env, os, close);
            clear(env);
        }
        ((**env).DeleteLocalRef.unwrap())(env, arr);
        let uri = to_string(env, item).unwrap_or_default();
        Ok((name, uri))
    }

    /// Android 9 and older: asks for storage permission, writes Download/Zalinius
    /// directly and tells the media scanner so the Files app sees it.
    unsafe fn legacy(env: Env, activity: Obj, sdk: i32, p: &Path) -> Result<(String, String), String> {
        const PERM: &str = "android.permission.WRITE_EXTERNAL_STORAGE";
        if sdk >= 23 {
            if let Some(check) = method(env, activity, c"checkSelfPermission", c"(Ljava/lang/String;)I") {
                let jp = jstr(env, PERM);
                let granted = ((**env).CallIntMethod.unwrap())(env, activity, check, jp) == 0;
                clear(env);
                if !granted {
                    if let (Some(req), Some(arr)) = (method(env, activity, c"requestPermissions", c"([Ljava/lang/String;I)V"), string_array(env, &[PERM])) {
                        ((**env).CallVoidMethod.unwrap())(env, activity, req, arr, 7 as i32);
                        clear(env);
                    }
                    return Err("allow storage access, then export again".into());
                }
            }
        }
        let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("export").to_string();
        let dir = PathBuf::from("/storage/emulated/0/Download/Zalinius");
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let dst = dir.join(&name);
        std::fs::copy(p, &dst).map_err(|e| e.to_string())?;
        if let (Some(cls), Some(arr)) = (class(env, c"android/media/MediaScannerConnection"), string_array(env, &[&dst.display().to_string()])) {
            let m = ((**env).GetStaticMethodID.unwrap())(
                env,
                cls,
                c"scanFile".as_ptr(),
                c"(Landroid/content/Context;[Ljava/lang/String;[Ljava/lang/String;Landroid/media/MediaScannerConnection$OnScanCompletedListener;)V".as_ptr() as *const c_char,
            );
            if !clear(env) && !m.is_null() {
                ((**env).CallStaticVoidMethod.unwrap())(env, cls, m, activity, arr, std::ptr::null_mut::<std::ffi::c_void>(), std::ptr::null_mut::<std::ffi::c_void>());
                clear(env);
            }
        }
        Ok((name, dst.display().to_string()))
    }
}

#[cfg(target_os = "ios")]
mod ios {
    use super::*;
    use std::ffi::{c_char, c_void, CString};
    type Id = *mut c_void;
    type Sel = *const c_void;
    #[link(name = "objc", kind = "dylib")]
    extern "C" {
        fn objc_getClass(name: *const c_char) -> Id;
        fn sel_registerName(name: *const c_char) -> Sel;
        fn objc_msgSend();
    }

    unsafe fn sel(s: &std::ffi::CStr) -> Sel {
        sel_registerName(s.as_ptr())
    }

    /// Opens the Save to Files sheet for the files.
    pub fn publish(paths: &[PathBuf]) -> Published {
        unsafe {
            let send0: extern "C" fn(Id, Sel) -> Id = std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            let send_ptr: extern "C" fn(Id, Sel, *const c_char) -> Id = std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            let send_sel: extern "C" fn(Id, Sel, Sel) -> bool = std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            let send_arr: extern "C" fn(Id, Sel, *const Id, usize) -> Id = std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            let send_copy: extern "C" fn(Id, Sel, Id, bool) -> Id = std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            let send_mode: extern "C" fn(Id, Sel, Id, usize) -> Id = std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            let send_present: extern "C" fn(Id, Sel, Id, bool, Id) = std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            let ns_string = objc_getClass(c"NSString".as_ptr());
            let ns_url = objc_getClass(c"NSURL".as_ptr());
            let ns_array = objc_getClass(c"NSArray".as_ptr());
            let picker_cls = objc_getClass(c"UIDocumentPickerViewController".as_ptr());
            let app_cls = objc_getClass(c"UIApplication".as_ptr());
            if [ns_string, ns_url, ns_array, picker_cls, app_cls].iter().any(|c| c.is_null()) {
                return Published::Failed("Save to Files isn't available".into());
            }
            let mut urls: Vec<Id> = Vec::new();
            for p in paths {
                let Ok(c) = CString::new(p.display().to_string()) else { continue };
                let s = send_ptr(ns_string, sel(c"stringWithUTF8String:"), c.as_ptr());
                let u = {
                    let f: extern "C" fn(Id, Sel, Id) -> Id = std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
                    f(ns_url, sel(c"fileURLWithPath:"), s)
                };
                if !u.is_null() {
                    urls.push(u);
                }
            }
            if urls.is_empty() {
                return Published::Failed("no file".into());
            }
            let arr = send_arr(ns_array, sel(c"arrayWithObjects:count:"), urls.as_ptr(), urls.len());
            let alloc = send0(picker_cls, sel(c"alloc"));
            let picker = if send_sel(alloc, sel(c"respondsToSelector:"), sel(c"initForExportingURLs:asCopy:")) {
                send_copy(alloc, sel(c"initForExportingURLs:asCopy:"), arr, true)
            } else {
                // iOS 13 and older: one file, "export to service" mode (2).
                send_mode(alloc, sel(c"initWithURL:inMode:"), urls[0], 2)
            };
            if picker.is_null() {
                return Published::Failed("Save to Files failed".into());
            }
            let app = send0(app_cls, sel(c"sharedApplication"));
            let mut win = send0(app, sel(c"keyWindow"));
            if win.is_null() {
                let wins = send0(app, sel(c"windows"));
                win = if wins.is_null() { wins } else { send0(wins, sel(c"firstObject")) };
            }
            if win.is_null() {
                return Published::Failed("no window".into());
            }
            let mut vc = send0(win, sel(c"rootViewController"));
            if vc.is_null() {
                return Published::Failed("no view controller".into());
            }
            loop {
                let p = send0(vc, sel(c"presentedViewController"));
                if p.is_null() {
                    break;
                }
                vc = p;
            }
            send_present(vc, sel(c"presentViewController:animated:completion:"), picker, true, std::ptr::null_mut());
            Published::SaveSheet
        }
    }
}
