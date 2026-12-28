//! Glint for Android's door into Glint's picture engine (`glint-core`).
//!
//! The phone app decodes most pictures itself (Android knows JPEG, HEIC, WebP and PNG) and hands
//! the pixels over; RAW files are developed here by Glint's own RAW code. Each open picture is a
//! numbered session that keeps the full picture and smaller copies for quick previews.

mod engine;
mod looks;

use jni::JNIEnv;
use jni::objects::{JByteBuffer, JClass, JString};
use jni::sys::{jbyteArray, jint, jlong, jstring};

fn text(env: &mut JNIEnv, s: &JString) -> String {
    env.get_string(s).map(Into::into).unwrap_or_default()
}

/// Runs `f`, turning a panic inside Glint's engine into `fallback` so the app gets an error
/// instead of being closed by the system.
fn guard<T>(fallback: T, f: impl FnOnce() -> T) -> T {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).unwrap_or(fallback)
}

fn out(env: &mut JNIEnv, s: String) -> jstring {
    env.new_string(s).map(|j| j.into_raw()).unwrap_or(std::ptr::null_mut())
}

/// JSON in, JSON out, for everything that is not pixels: `{"ok": …}` or `{"error": "…"}`.
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_webhookstudios_glint_core_Native_call<'a>(mut env: JNIEnv<'a>, _: JClass<'a>, method: JString<'a>, args: JString<'a>) -> jstring {
    let (m, a) = (text(&mut env, &method), text(&mut env, &args));
    let reply = guard(engine::error("Glint's engine stopped unexpectedly."), || engine::call(&m, &a));
    out(&mut env, reply)
}

/// A picture as RGBA bytes (Android's ARGB_8888 bitmaps are laid out that way). Returns a session.
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_webhookstudios_glint_core_Native_openPixels<'a>(env: JNIEnv<'a>, _: JClass<'a>, w: jint, h: jint, buf: JByteBuffer<'a>) -> jlong {
    let (Ok(ptr), Ok(len)) = (env.get_direct_buffer_address(&buf), env.get_direct_buffer_capacity(&buf)) else { return 0 };
    let need = w.max(0) as usize * h.max(0) as usize * 4;
    if ptr.is_null() || len < need || need == 0 {
        return 0;
    }
    // SAFETY: the buffer is a direct ByteBuffer the caller keeps alive for this call, and at least `need` bytes long.
    let bytes = unsafe { std::slice::from_raw_parts(ptr, need) }.to_vec();
    guard(0, || engine::open_pixels(w as u32, h as u32, bytes))
}

/// A RAW file, read from `path` (a `/proc/self/fd/…` path works). Returns a session, or 0.
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_webhookstudios_glint_core_Native_openRaw<'a>(mut env: JNIEnv<'a>, _: JClass<'a>, path: JString<'a>) -> jlong {
    let p = text(&mut env, &path);
    guard(0, || engine::open_raw(&p))
}

/// Renders the picture with `edit` (JSON) at most `edge` pixels on its long side into `buf`.
/// Returns `{"ok": {"w": …, "h": …}}`.
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_webhookstudios_glint_core_Native_render<'a>(mut env: JNIEnv<'a>, _: JClass<'a>, id: jlong, edit: JString<'a>, edge: jint, buf: JByteBuffer<'a>) -> jstring {
    let e = text(&mut env, &edit);
    let reply = match guard(Err("Glint's engine stopped unexpectedly.".into()), || engine::render(id, &e, edge.max(16) as u32)) {
        Ok(img) => {
            let (w, h) = img.dimensions();
            match (env.get_direct_buffer_address(&buf), env.get_direct_buffer_capacity(&buf)) {
                (Ok(ptr), Ok(len)) if !ptr.is_null() && len >= img.as_raw().len() => {
                    // SAFETY: checked above that the direct buffer holds at least this many bytes.
                    unsafe { std::ptr::copy_nonoverlapping(img.as_raw().as_ptr(), ptr, img.as_raw().len()) };
                    serde_json::json!({"ok": {"w": w, "h": h}}).to_string()
                }
                _ => engine::error("The preview buffer is too small."),
            }
        }
        Err(e) => engine::error(&e),
    };
    out(&mut env, reply)
}

/// The finished picture as a JPEG at full size (or at most `edge` pixels when above 0).
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_webhookstudios_glint_core_Native_exportJpeg<'a>(mut env: JNIEnv<'a>, _: JClass<'a>, id: jlong, edit: JString<'a>, quality: jint, edge: jint) -> jbyteArray {
    let e = text(&mut env, &edit);
    match guard(Err("Glint's engine stopped unexpectedly.".into()), || engine::export_jpeg(id, &e, quality.clamp(1, 100) as u8, edge.max(0) as u32)) {
        Ok(bytes) => env.byte_array_from_slice(&bytes).map(|a| a.into_raw()).unwrap_or(std::ptr::null_mut()),
        Err(_) => std::ptr::null_mut(),
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_webhookstudios_glint_core_Native_close<'a>(_: JNIEnv<'a>, _: JClass<'a>, id: jlong) {
    guard((), || engine::close(id));
}
