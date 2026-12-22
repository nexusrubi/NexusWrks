//! Reference videos for the Animator: a clip plays in step with the timeline,
//! over or behind the 3D view, so you (or your AI) can trace real motion.
//!
//! A video is turned into a folder of small JPEG frames (f0000.jpg ...) plus
//! info.json `{fps, count, w, h}`, under `<docs>/.video/<name>/`. Who does that:
//! * Android: MediaMetadataRetriever (android/inject.java), from the gallery picker
//!   or a downloaded file.
//! * iOS: AVFoundation's image generator, from the Files picker or a download.
//! * Computers: GIFs are decoded here; MP4 / MOV / WebM through ffmpeg if it's
//!   installed.

use macroquad::prelude::*;
use std::path::{Path, PathBuf};

/// Longest reference, in seconds (frames are kept small and few).
pub const MAX_SECONDS: f32 = 20.0;
/// Frames per second taken from a video.
pub const TAKE_FPS: f32 = 12.0;
const MAX_SIDE: u32 = 480;

pub const VIDEO_EXT: [&str; 7] = ["mp4", "mov", "m4v", "webm", "gif", "mkv", "3gp"];

pub struct VideoRef {
    pub name: String,
    pub dir: PathBuf,
    pub count: usize,
    pub vfps: f32,
    pub w: u32,
    pub h: u32,
    /// Timeline frame where the video starts.
    pub offset: i32,
    cache: Vec<(usize, Texture2D)>,
}

impl VideoRef {
    pub fn duration(&self) -> f32 {
        self.count as f32 / self.vfps.max(0.1)
    }

    /// The video frame shown at timeline frame `f` (None before / after the clip).
    pub fn index_at(&self, f: f32, fps: f32) -> Option<usize> {
        let t = (f - self.offset as f32) / fps.max(1.0);
        if t < 0.0 || t >= self.duration() {
            return None;
        }
        Some(((t * self.vfps) as usize).min(self.count.saturating_sub(1)))
    }

    pub fn frame_path(&self, i: usize) -> PathBuf {
        self.dir.join(format!("f{i:04}.jpg"))
    }

    pub fn image(&self, i: usize) -> Option<image::RgbaImage> {
        let b = std::fs::read(self.frame_path(i)).ok()?;
        image::load_from_memory(&b).ok().map(|i| i.to_rgba8())
    }

    pub fn texture(&mut self, i: usize) -> Option<Texture2D> {
        if let Some(k) = self.cache.iter().position(|(j, _)| *j == i) {
            let e = self.cache.remove(k);
            let t = e.1.clone();
            self.cache.push(e);
            return Some(t);
        }
        let img = self.image(i)?;
        let t = Texture2D::from_rgba8(img.width() as u16, img.height() as u16, img.as_raw());
        t.set_filter(FilterMode::Linear);
        self.cache.push((i, t.clone()));
        if self.cache.len() > 24 {
            self.cache.remove(0);
        }
        Some(t)
    }

    /// Opens a finished frames folder.
    pub fn open(dir: &Path, name: &str) -> Result<VideoRef, String> {
        let info: serde_json::Value = std::fs::read_to_string(dir.join("info.json")).ok().and_then(|s| serde_json::from_str(&s).ok()).ok_or("the video's frames are missing")?;
        let n = |k: &str| info.get(k).and_then(|v| v.as_f64()).unwrap_or(0.0);
        let count = n("count") as usize;
        if count == 0 {
            return Err("no frames came out of that video".into());
        }
        Ok(VideoRef { name: name.to_string(), dir: dir.to_path_buf(), count, vfps: (n("fps") as f32).max(0.5), w: n("w") as u32, h: n("h") as u32, offset: 0, cache: Vec::new() })
    }
}

/// A video being turned into frames.
pub struct VideoJob {
    pub dir: PathBuf,
    pub name: String,
    pub started: f64,
}

pub enum JobState {
    Working(Option<u32>),
    Done(VideoRef),
    Failed(String),
    Cancelled,
}

impl VideoJob {
    pub fn poll(&self) -> JobState {
        if let Ok(e) = std::fs::read_to_string(self.dir.join("error.txt")) {
            return JobState::Failed(e);
        }
        if self.dir.join("cancel.txt").exists() {
            return JobState::Cancelled;
        }
        if self.dir.join("info.json").exists() {
            return match VideoRef::open(&self.dir, &self.name) {
                Ok(v) => JobState::Done(v),
                Err(e) => JobState::Failed(e),
            };
        }
        if get_time() - self.started > 300.0 {
            return JobState::Failed("reading the video took too long".into());
        }
        JobState::Working(std::fs::read_to_string(self.dir.join("progress.txt")).ok().and_then(|s| s.trim().parse().ok()))
    }
}

fn root() -> PathBuf {
    crate::files::docs_dir().join(".video")
}

fn new_dir(name: &str) -> PathBuf {
    let safe: String = name.chars().map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).take(40).collect();
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
    let d = root().join(format!("{safe}-{stamp}"));
    let _ = std::fs::create_dir_all(&d);
    d
}

/// Video files in the documents folder (newest first).
pub fn list_videos() -> Vec<String> {
    let mut v: Vec<(std::time::SystemTime, String)> = std::fs::read_dir(crate::files::docs_dir())
        .map(|rd| {
            rd.flatten()
                .filter(|e| e.path().extension().and_then(|x| x.to_str()).is_some_and(|x| VIDEO_EXT.contains(&x.to_ascii_lowercase().as_str())))
                .map(|e| (e.metadata().and_then(|m| m.modified()).unwrap_or(std::time::UNIX_EPOCH), e.file_name().to_string_lossy().into_owned()))
                .collect()
        })
        .unwrap_or_default();
    v.sort_by(|a, b| b.0.cmp(&a.0));
    v.into_iter().map(|x| x.1).take(12).collect()
}

/// Whether this device can pick a video from the phone's gallery / Files.
pub fn can_pick() -> bool {
    cfg!(any(target_os = "android", target_os = "ios"))
}

/// Opens the phone's video picker; the frames land in the returned job's folder.
pub fn pick() -> Result<VideoJob, String> {
    let dir = new_dir("picked");
    let job = VideoJob { dir: dir.clone(), name: "Video".into(), started: get_time() };
    #[cfg(target_os = "android")]
    {
        if !crate::share::android_call2(c"nexusPickVideo", &dir.display().to_string(), "") {
            return Err("this version of Android can't open the video picker".into());
        }
        return Ok(job);
    }
    #[cfg(target_os = "ios")]
    {
        ios::pick(dir)?;
        return Ok(job);
    }
    #[allow(unreachable_code)]
    {
        let _ = job;
        Err("pick a video from the list (put videos in your Zalinius folder)".into())
    }
}

/// Starts turning a video file or link into frames.
pub fn load(src: &str) -> Result<VideoJob, String> {
    let src = src.trim().to_string();
    let name = src.rsplit(['/', '\\']).next().unwrap_or("Video").split('?').next().unwrap_or("Video").to_string();
    let name = if name.is_empty() { "Video".to_string() } else { name };
    let dir = new_dir(&name);
    let job = VideoJob { dir: dir.clone(), name: name.clone(), started: get_time() };
    let path = if src.starts_with("http") { None } else {
        let p = PathBuf::from(&src);
        let p = if p.is_absolute() { p } else { crate::files::docs_dir().join(p) };
        if !p.exists() {
            return Err(format!("no video file named {src}"));
        }
        Some(p)
    };
    std::thread::spawn(move || {
        let fail = |e: String| {
            let _ = std::fs::write(dir.join("error.txt"), e);
        };
        let file = match path {
            Some(p) => p,
            None => match download(&src, &dir) {
                Ok(p) => p,
                Err(e) => return fail(e),
            },
        };
        if let Err(e) = decode_file(&file, &dir) {
            fail(e);
        }
    });
    Ok(job)
}

fn download(url: &str, dir: &Path) -> Result<PathBuf, String> {
    let low = url.to_ascii_lowercase();
    if low.contains("youtube.com") || low.contains("youtu.be") || low.contains("tiktok.com") {
        return Err("that's a video page, not a video file: save the video to your phone first, then pick it".into());
    }
    let r = ureq::get(url).timeout(std::time::Duration::from_secs(60)).set("User-Agent", "Mozilla/5.0 (Zalinius video reference)").call().map_err(|e| match e {
        ureq::Error::Status(c, _) => format!("the website answered HTTP {c}"),
        e => format!("couldn't download the video: {e}"),
    })?;
    let ct = r.content_type().to_ascii_lowercase();
    if ct.starts_with("text/html") {
        return Err("that link is a web page, not a video file (it should end in .mp4, .mov or .gif)".into());
    }
    let ext = if ct.contains("gif") || low.ends_with(".gif") { "gif" } else if ct.contains("quicktime") || low.ends_with(".mov") { "mov" } else if ct.contains("webm") || low.ends_with(".webm") { "webm" } else { "mp4" };
    let p = dir.join(format!("source.{ext}"));
    let mut out = Vec::new();
    use std::io::Read;
    r.into_reader().take(200 << 20).read_to_end(&mut out).map_err(|e| format!("download failed: {e}"))?;
    std::fs::write(&p, out).map_err(|e| e.to_string())?;
    Ok(p)
}

fn is_gif(p: &Path) -> bool {
    std::fs::read(p).ok().is_some_and(|b| b.starts_with(b"GIF8"))
}

/// Turns a video file into frames in `dir` (runs on a background thread, except
/// on Android where the Java side does it on its own thread).
fn decode_file(p: &Path, dir: &Path) -> Result<(), String> {
    if is_gif(p) {
        return decode_gif(p, dir);
    }
    #[cfg(target_os = "android")]
    {
        if !crate::share::android_call2(c"nexusVideoFrames", &p.display().to_string(), &dir.display().to_string()) {
            return Err("this version of Android can't read videos".into());
        }
        return Ok(());
    }
    #[cfg(target_os = "ios")]
    {
        return ios::frames(p, dir);
    }
    #[allow(unreachable_code)]
    decode_ffmpeg(p, dir)
}

fn save_frame(img: &image::RgbaImage, dir: &Path, n: usize) -> Result<(u32, u32), String> {
    let mut img = image::DynamicImage::ImageRgba8(img.clone());
    if img.width().max(img.height()) > MAX_SIDE {
        img = img.resize(MAX_SIDE, MAX_SIDE, image::imageops::FilterType::Triangle);
    }
    let rgb = img.to_rgb8();
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 80).encode_image(&rgb).map_err(|e| e.to_string())?;
    std::fs::write(dir.join(format!("f{n:04}.jpg")), out).map_err(|e| e.to_string())?;
    Ok((rgb.width(), rgb.height()))
}

fn write_info(dir: &Path, fps: f32, count: usize, w: u32, h: u32) -> Result<(), String> {
    std::fs::write(dir.join("info.json"), serde_json::json!({"fps": fps, "count": count, "w": w, "h": h}).to_string()).map_err(|e| e.to_string())
}

fn decode_gif(p: &Path, dir: &Path) -> Result<(), String> {
    use image::AnimationDecoder;
    let f = std::fs::File::open(p).map_err(|e| e.to_string())?;
    let dec = image::codecs::gif::GifDecoder::new(std::io::BufReader::new(f)).map_err(|e| format!("not a GIF Zalinius can read: {e}"))?;
    let mut frames: Vec<(f32, image::RgbaImage)> = Vec::new();
    let mut t = 0.0f32;
    for fr in dec.into_frames() {
        let fr = fr.map_err(|e| e.to_string())?;
        let (n, d) = fr.delay().numer_denom_ms();
        let ms = if d == 0 { 100.0 } else { n as f32 / d as f32 };
        let ms = if ms < 10.0 { 100.0 } else { ms };
        frames.push((t, fr.into_buffer()));
        t += ms / 1000.0;
        if t > MAX_SECONDS {
            break;
        }
    }
    if frames.is_empty() {
        return Err("that GIF has no frames".into());
    }
    let total = t.max(0.05);
    let count = ((total * TAKE_FPS).floor() as usize).clamp(1, (MAX_SECONDS * TAKE_FPS) as usize);
    let (mut w, mut h) = (0, 0);
    let mut k = 0;
    for n in 0..count {
        let at = n as f32 / TAKE_FPS;
        while k + 1 < frames.len() && frames[k + 1].0 <= at {
            k += 1;
        }
        (w, h) = save_frame(&frames[k].1, dir, n)?;
        let _ = std::fs::write(dir.join("progress.txt"), format!("{}", 100 * (n + 1) / count));
    }
    write_info(dir, TAKE_FPS, count, w, h)
}

#[allow(dead_code)]
fn decode_ffmpeg(p: &Path, dir: &Path) -> Result<(), String> {
    let out = std::process::Command::new("ffmpeg")
        .args(["-y", "-loglevel", "error", "-t", &format!("{MAX_SECONDS}"), "-i"])
        .arg(p)
        .args(["-vf", &format!("fps={TAKE_FPS},scale='min({MAX_SIDE},iw)':-2"), "-q:v", "4", "-start_number", "0"])
        .arg(dir.join("f%04d.jpg"))
        .output()
        .map_err(|_| "to use MP4/MOV videos on a computer, install ffmpeg (or use a GIF)".to_string())?;
    if !out.status.success() {
        return Err(format!("ffmpeg couldn't read that video: {}", String::from_utf8_lossy(&out.stderr).lines().next().unwrap_or("")));
    }
    let count = (0..).take_while(|i| dir.join(format!("f{i:04}.jpg")).exists()).count();
    if count == 0 {
        return Err("no frames came out of that video".into());
    }
    let first = image::open(dir.join("f0000.jpg")).map_err(|e| e.to_string())?;
    write_info(dir, TAKE_FPS, count, first.width(), first.height())
}

/// Lays `count` evenly spaced frames out in a grid with their times, for an AI to
/// see the whole motion at once. Returns the picture and the frame times.
pub fn contact_sheet(v: &VideoRef, count: usize) -> Option<(image::RgbaImage, Vec<f32>)> {
    let count = count.clamp(1, 16).min(v.count);
    let cols = (count as f32).sqrt().ceil() as u32;
    let rows = (count as u32).div_ceil(cols);
    let cw = 320u32;
    let ch = ((cw as f32 * v.h.max(1) as f32 / v.w.max(1) as f32) as u32).clamp(80, 480);
    let mut sheet = image::RgbaImage::from_pixel(cols * cw, rows * ch, image::Rgba([20, 22, 28, 255]));
    let mut times = Vec::new();
    for k in 0..count {
        let i = if count == 1 { 0 } else { k * (v.count - 1) / (count - 1) };
        times.push(i as f32 / v.vfps);
        let Some(img) = v.image(i) else { continue };
        let img = image::imageops::resize(&img, cw - 4, ch - 4, image::imageops::FilterType::Triangle);
        image::imageops::overlay(&mut sheet, &img, ((k as u32 % cols) * cw + 2) as i64, ((k as u32 / cols) * ch + 2) as i64);
        // A number tag in the corner (k+1) as small white blocks: 1 block per frame number digit.
        draw_tag(&mut sheet, (k as u32 % cols) * cw + 6, (k as u32 / cols) * ch + 6, k + 1);
    }
    Some((sheet, times))
}

/// Draws a small numeral (1-16) with a 3x5 pixel font, scaled up.
fn draw_tag(img: &mut image::RgbaImage, x: u32, y: u32, n: usize) {
    const DIGITS: [[u8; 5]; 10] = [
        [7, 5, 5, 5, 7], [2, 6, 2, 2, 7], [7, 1, 7, 4, 7], [7, 1, 7, 1, 7], [5, 5, 7, 1, 1],
        [7, 4, 7, 1, 7], [7, 4, 7, 5, 7], [7, 1, 1, 1, 1], [7, 5, 7, 5, 7], [7, 5, 7, 1, 7],
    ];
    let s = 4u32;
    let txt = n.to_string();
    let w = txt.len() as u32 * 4 * s + s;
    for yy in 0..(5 * s + 2 * s) {
        for xx in 0..w + s {
            if x + xx < img.width() && y + yy < img.height() {
                img.put_pixel(x + xx, y + yy, image::Rgba([0, 0, 0, 255]));
            }
        }
    }
    for (k, ch) in txt.chars().enumerate() {
        let g = DIGITS[ch.to_digit(10).unwrap_or(0) as usize];
        for (row, bits) in g.iter().enumerate() {
            for col in 0..3u32 {
                if bits & (4 >> col) != 0 {
                    for dy in 0..s {
                        for dx in 0..s {
                            let px = x + s + k as u32 * 4 * s + col * s + dx;
                            let py = y + s + row as u32 * s + dy;
                            if px < img.width() && py < img.height() {
                                img.put_pixel(px, py, image::Rgba([255, 255, 255, 255]));
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Puts the reference frame into a screenshot (top-left), so an AI comparing its
/// pose with the video sees both in one picture.
pub fn inset(shot: &mut image::RgbaImage, frame: &image::RgbaImage) {
    let tw = (shot.width() as f32 * 0.36) as u32;
    if tw < 32 || frame.width() == 0 {
        return;
    }
    let th = (tw as f32 * frame.height() as f32 / frame.width() as f32) as u32;
    let th = th.min(shot.height().saturating_sub(16)).max(8);
    let small = image::imageops::resize(frame, tw, th, image::imageops::FilterType::Triangle);
    for y in 0..th + 6 {
        for x in 0..tw + 6 {
            if x + 4 < shot.width() && y + 4 < shot.height() {
                shot.put_pixel(x + 4, y + 4, image::Rgba([224, 69, 123, 255]));
            }
        }
    }
    image::imageops::overlay(shot, &small, 7, 7);
}

#[cfg(target_os = "ios")]
mod ios {
    //! The Files picker (UIDocumentPickerViewController, import mode) and
    //! AVFoundation's AVAssetImageGenerator, through the Objective-C runtime.
    use std::ffi::{c_char, c_void, CStr, CString};
    use std::path::{Path, PathBuf};
    use std::sync::Mutex;
    type Id = *mut c_void;
    type Sel = *const c_void;
    type Class = *mut c_void;

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct CMTime {
        value: i64,
        timescale: i32,
        flags: u32,
        epoch: i64,
    }
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct CGSize {
        w: f64,
        h: f64,
    }
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct CGRect {
        x: f64,
        y: f64,
        w: f64,
        h: f64,
    }

    #[link(name = "objc", kind = "dylib")]
    extern "C" {
        fn objc_getClass(name: *const c_char) -> Id;
        fn sel_registerName(name: *const c_char) -> Sel;
        fn objc_msgSend();
        fn objc_allocateClassPair(sup: Class, name: *const c_char, extra: usize) -> Class;
        fn objc_registerClassPair(cls: Class);
        fn class_addMethod(cls: Class, name: Sel, imp: *const c_void, types: *const c_char) -> bool;
        fn objc_autoreleasePoolPush() -> *mut c_void;
        fn objc_autoreleasePoolPop(p: *mut c_void);
    }
    #[link(name = "AVFoundation", kind = "framework")]
    extern "C" {}
    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" {
        fn CGColorSpaceCreateDeviceRGB() -> *mut c_void;
        fn CGColorSpaceRelease(c: *mut c_void);
        fn CGBitmapContextCreate(data: *mut c_void, w: usize, h: usize, bpc: usize, bpr: usize, cs: *mut c_void, info: u32) -> *mut c_void;
        fn CGContextDrawImage(ctx: *mut c_void, r: CGRect, img: *mut c_void);
        fn CGContextRelease(ctx: *mut c_void);
        fn CGImageGetWidth(img: *mut c_void) -> usize;
        fn CGImageGetHeight(img: *mut c_void) -> usize;
        fn CGImageRelease(img: *mut c_void);
    }

    unsafe fn sel(s: &CStr) -> Sel {
        sel_registerName(s.as_ptr())
    }
    unsafe fn cls(s: &CStr) -> Id {
        objc_getClass(s.as_ptr())
    }
    unsafe fn nsstring(s: &str) -> Id {
        let c = CString::new(s).unwrap_or_default();
        let f: extern "C" fn(Id, Sel, *const c_char) -> Id = std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
        f(cls(c"NSString"), sel(c"stringWithUTF8String:"), c.as_ptr())
    }
    unsafe fn rstring(s: Id) -> Option<String> {
        if s.is_null() {
            return None;
        }
        let f: extern "C" fn(Id, Sel) -> *const c_char = std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
        let p = f(s, sel(c"UTF8String"));
        (!p.is_null()).then(|| CStr::from_ptr(p).to_string_lossy().into_owned())
    }

    /// Where the picked video's frames go.
    static OUT: Mutex<Option<PathBuf>> = Mutex::new(None);

    extern "C" fn did_pick(_this: Id, _cmd: Sel, _picker: Id, urls: Id) {
        unsafe {
            let Some(out) = OUT.lock().ok().and_then(|mut o| o.take()) else { return };
            let count: extern "C" fn(Id, Sel) -> usize = std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            let at: extern "C" fn(Id, Sel, usize) -> Id = std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            let get: extern "C" fn(Id, Sel) -> Id = std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            if urls.is_null() || count(urls, sel(c"count")) == 0 {
                let _ = std::fs::write(out.join("cancel.txt"), "cancelled");
                return;
            }
            let url = at(urls, sel(c"objectAtIndex:"), 0);
            let Some(path) = rstring(get(url, sel(c"path"))) else {
                let _ = std::fs::write(out.join("error.txt"), "couldn't open that video");
                return;
            };
            // Import mode hands us a temporary copy: keep our own before it goes.
            let ext = Path::new(&path).extension().and_then(|e| e.to_str()).unwrap_or("mov").to_string();
            let mine = out.join(format!("source.{ext}"));
            if let Err(e) = std::fs::copy(&path, &mine) {
                let _ = std::fs::write(out.join("error.txt"), format!("couldn't copy that video: {e}"));
                return;
            }
            std::thread::spawn(move || {
                let r = if super::is_gif(&mine) { super::decode_gif(&mine, &out) } else { frames(&mine, &out) };
                if let Err(e) = r {
                    let _ = std::fs::write(out.join("error.txt"), e);
                }
            });
        }
    }

    extern "C" fn was_cancelled(_this: Id, _cmd: Sel, _picker: Id) {
        if let Some(out) = OUT.lock().ok().and_then(|mut o| o.take()) {
            let _ = std::fs::write(out.join("cancel.txt"), "cancelled");
        }
    }

    unsafe fn delegate() -> Option<Id> {
        static DELEGATE: Mutex<usize> = Mutex::new(0);
        let mut d = DELEGATE.lock().ok()?;
        if *d != 0 {
            return Some(*d as Id);
        }
        let name = c"ZaliniusVideoPickerDelegate";
        let mut c = objc_getClass(name.as_ptr());
        if c.is_null() {
            c = objc_allocateClassPair(cls(c"NSObject"), name.as_ptr(), 0);
            if c.is_null() {
                return None;
            }
            class_addMethod(c, sel(c"documentPicker:didPickDocumentsAtURLs:"), did_pick as *const c_void, c"v@:@@".as_ptr());
            class_addMethod(c, sel(c"documentPickerWasCancelled:"), was_cancelled as *const c_void, c"v@:@".as_ptr());
            objc_registerClassPair(c);
        }
        let send0: extern "C" fn(Id, Sel) -> Id = std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
        let obj = send0(send0(c, sel(c"alloc")), sel(c"init"));
        if obj.is_null() {
            return None;
        }
        *d = obj as usize; // kept forever: the picker only holds it weakly
        Some(obj)
    }

    pub fn pick(out: PathBuf) -> Result<(), String> {
        unsafe {
            let send0: extern "C" fn(Id, Sel) -> Id = std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            let send1: extern "C" fn(Id, Sel, Id) = std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            let send_arr: extern "C" fn(Id, Sel, *const Id, usize) -> Id = std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            let init_types: extern "C" fn(Id, Sel, Id, usize) -> Id = std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            let present: extern "C" fn(Id, Sel, Id, bool, Id) = std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            let picker_cls = cls(c"UIDocumentPickerViewController");
            let app_cls = cls(c"UIApplication");
            if picker_cls.is_null() || app_cls.is_null() {
                return Err("the Files picker isn't available".into());
            }
            let d = delegate().ok_or("the Files picker isn't available")?;
            *OUT.lock().map_err(|_| "busy")? = Some(out);
            let types = [nsstring("public.movie"), nsstring("com.compuserve.gif")];
            let arr = send_arr(cls(c"NSArray"), sel(c"arrayWithObjects:count:"), types.as_ptr(), types.len());
            // Import mode (0): iOS copies the file in for us.
            let picker = init_types(send0(picker_cls, sel(c"alloc")), sel(c"initWithDocumentTypes:inMode:"), arr, 0);
            if picker.is_null() {
                return Err("couldn't open the Files picker".into());
            }
            send1(picker, sel(c"setDelegate:"), d);
            let app = send0(app_cls, sel(c"sharedApplication"));
            let win = send0(app, sel(c"keyWindow"));
            let mut vc = if win.is_null() { std::ptr::null_mut() } else { send0(win, sel(c"rootViewController")) };
            if vc.is_null() {
                return Err("couldn't open the Files picker".into());
            }
            // Present from whatever is on top.
            loop {
                let top = send0(vc, sel(c"presentedViewController"));
                if top.is_null() {
                    break;
                }
                vc = top;
            }
            present(vc, sel(c"presentViewController:animated:completion:"), picker, true, std::ptr::null_mut());
            Ok(())
        }
    }

    /// Reads frames with AVAssetImageGenerator (blocking: call on a thread).
    pub fn frames(p: &Path, dir: &Path) -> Result<(), String> {
        unsafe {
            let pool = objc_autoreleasePoolPush();
            let r = frames_inner(p, dir);
            objc_autoreleasePoolPop(pool);
            r
        }
    }

    unsafe fn frames_inner(p: &Path, dir: &Path) -> Result<(), String> {
        let send0: extern "C" fn(Id, Sel) -> Id = std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
        let send1: extern "C" fn(Id, Sel, Id) -> Id = std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
        let send2: extern "C" fn(Id, Sel, Id, Id) -> Id = std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
        let set_bool: extern "C" fn(Id, Sel, bool) = std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
        let set_size: extern "C" fn(Id, Sel, CGSize) = std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
        let set_time: extern "C" fn(Id, Sel, CMTime) = std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
        let get_time: extern "C" fn(Id, Sel) -> CMTime = std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
        let copy_img: extern "C" fn(Id, Sel, CMTime, *mut CMTime, *mut Id) -> *mut c_void = std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
        let asset_cls = cls(c"AVURLAsset");
        let gen_cls = cls(c"AVAssetImageGenerator");
        if asset_cls.is_null() || gen_cls.is_null() {
            return Err("this iPhone can't read videos here".into());
        }
        let url = send1(cls(c"NSURL"), sel(c"fileURLWithPath:"), nsstring(&p.display().to_string()));
        let asset = send2(asset_cls, sel(c"URLAssetWithURL:options:"), url, std::ptr::null_mut());
        if asset.is_null() {
            return Err("couldn't open that video".into());
        }
        let dur = get_time(asset, sel(c"duration"));
        let secs = if dur.timescale > 0 { dur.value as f64 / dur.timescale as f64 } else { 0.0 };
        if secs <= 0.0 {
            return Err("that file has no video in it".into());
        }
        let gen = send1(gen_cls, sel(c"assetImageGeneratorWithAsset:"), asset);
        if gen.is_null() {
            return Err("couldn't read that video".into());
        }
        set_bool(gen, sel(c"setAppliesPreferredTrackTransform:"), true);
        set_size(gen, sel(c"setMaximumSize:"), CGSize { w: super::MAX_SIDE as f64, h: super::MAX_SIDE as f64 });
        // Exact frames (not just the nearest keyframe).
        let zero = CMTime { value: 0, timescale: 600, flags: 1, epoch: 0 };
        set_time(gen, sel(c"setRequestedTimeToleranceBefore:"), zero);
        set_time(gen, sel(c"setRequestedTimeToleranceAfter:"), zero);
        let use_s = secs.min(super::MAX_SECONDS as f64);
        let count = ((use_s * super::TAKE_FPS as f64).floor() as usize).max(1);
        let (mut w, mut h, mut n) = (0, 0, 0);
        for i in 0..count {
            let t = CMTime { value: (i as f64 / super::TAKE_FPS as f64 * 600.0) as i64, timescale: 600, flags: 1, epoch: 0 };
            let mut err: Id = std::ptr::null_mut();
            let img = copy_img(gen, sel(c"copyCGImageAtTime:actualTime:error:"), t, std::ptr::null_mut(), &mut err);
            if img.is_null() {
                continue;
            }
            let (iw, ih) = (CGImageGetWidth(img), CGImageGetHeight(img));
            if iw > 0 && ih > 0 && iw * ih < 4096 * 4096 {
                let mut buf = vec![0u8; iw * ih * 4];
                let cs = CGColorSpaceCreateDeviceRGB();
                // kCGImageAlphaPremultipliedLast | kCGBitmapByteOrder32Big = RGBA bytes.
                let ctx = CGBitmapContextCreate(buf.as_mut_ptr() as *mut c_void, iw, ih, 8, iw * 4, cs, 1 | (4 << 12));
                if !ctx.is_null() {
                    CGContextDrawImage(ctx, CGRect { x: 0.0, y: 0.0, w: iw as f64, h: ih as f64 }, img);
                    CGContextRelease(ctx);
                    if let Some(im) = image::RgbaImage::from_raw(iw as u32, ih as u32, buf) {
                        if let Ok(d) = super::save_frame(&im, dir, n) {
                            (w, h) = d;
                            n += 1;
                        }
                    }
                }
                CGColorSpaceRelease(cs);
            }
            CGImageRelease(img);
            let _ = std::fs::write(dir.join("progress.txt"), format!("{}", 100 * (i + 1) / count));
        }
        let _ = send0;
        if n == 0 {
            return Err("couldn't read any frames from that video".into());
        }
        super::write_info(dir, super::TAKE_FPS * n as f32 / count as f32, n, w, h)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gif_becomes_frames() {
        let dir = std::env::temp_dir().join(format!("zal-gif-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let gif = dir.join("a.gif");
        {
            let f = std::fs::File::create(&gif).unwrap();
            let mut enc = image::codecs::gif::GifEncoder::new(f);
            let frames: Vec<image::Frame> = (0..5)
                .map(|k| {
                    let img = image::RgbaImage::from_pixel(64, 32, image::Rgba([k * 50, 100, 200, 255]));
                    image::Frame::from_parts(img, 0, 0, image::Delay::from_numer_denom_ms(200, 1))
                })
                .collect();
            enc.encode_frames(frames).unwrap();
        }
        let out = dir.join("out");
        std::fs::create_dir_all(&out).unwrap();
        decode_gif(&gif, &out).unwrap();
        let v = VideoRef::open(&out, "a").unwrap();
        assert_eq!(v.count, 12); // 1 s at 12 fps
        assert_eq!((v.w, v.h), (64, 32));
        assert_eq!(v.index_at(0.0, 24.0), Some(0));
        assert_eq!(v.index_at(12.0, 24.0), Some(6));
        assert_eq!(v.index_at(30.0, 24.0), None);
        let (sheet, times) = contact_sheet(&v, 4).unwrap();
        assert_eq!(times.len(), 4);
        assert!(sheet.width() > 0);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
