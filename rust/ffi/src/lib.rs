//! Quatre fonctions natives, déclarées dans `Native.kt`.
//! Une erreur ou un plantage Rust devient une exception Kotlin.

use anyhow::{anyhow, Context, Result};
use jni::objects::{JByteArray, JObject, JShortArray, JString};
use jni::sys::{jint, jlong, jstring};
use jni::JNIEnv;
use magneto_engine::{api, Engine};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::Path;

fn guard<T>(env: &mut JNIEnv, fallback: T, f: impl FnOnce(&mut JNIEnv) -> Result<T>) -> T {
    let result = catch_unwind(AssertUnwindSafe(|| f(env))).unwrap_or_else(|_| Err(anyhow!("erreur interne du moteur")));
    result.unwrap_or_else(|e| {
        if !env.exception_check().unwrap_or(true) {
            let _ = env.throw_new("java/lang/IllegalStateException", format!("{e:#}"));
        }
        fallback
    })
}

/// `handle` vient de `open`, et le moteur vit aussi longtemps que l'app.
fn engine(handle: jlong) -> Result<&'static Engine> {
    // SAFETY: `open` fuit volontairement une `Engine`, jamais libérée ; Native.kt garde ce nombre privé.
    unsafe { (handle as *const Engine).as_ref() }.context("moteur fermé")
}

#[no_mangle]
pub extern "system" fn Java_fr_magneto_local_engine_Native_open(mut env: JNIEnv, _: JObject, dir: JString) -> jlong {
    guard(&mut env, 0, |env| {
        let dir: String = env.get_string(&dir)?.into();
        Ok(Box::into_raw(Box::new(Engine::open(Path::new(&dir))?)) as jlong)
    })
}

#[no_mangle]
pub extern "system" fn Java_fr_magneto_local_engine_Native_call(mut env: JNIEnv, _: JObject, handle: jlong, request: JString) -> jstring {
    guard(&mut env, std::ptr::null_mut(), |env| {
        let request: String = env.get_string(&request)?.into();
        Ok(env.new_string(api::call(engine(handle)?, &request)?)?.into_raw())
    })
}

#[no_mangle]
pub extern "system" fn Java_fr_magneto_local_engine_Native_pushPcm(mut env: JNIEnv, _: JObject, handle: jlong, pcm: JShortArray, len: jint) {
    guard(&mut env, (), |env| {
        let mut data = vec![0i16; usize::try_from(len)?];
        env.get_short_array_region(&pcm, 0, &mut data)?;
        engine(handle)?.push_pcm(&data)
    });
}

#[no_mangle]
pub extern "system" fn Java_fr_magneto_local_engine_Native_pushAac(mut env: JNIEnv, _: JObject, handle: jlong, frame: JByteArray, len: jint) {
    guard(&mut env, (), |env| {
        let mut data = vec![0i8; usize::try_from(len)?];
        env.get_byte_array_region(&frame, 0, &mut data)?;
        let data: Vec<u8> = data.into_iter().map(|b| b as u8).collect();
        engine(handle)?.push_aac(&data)
    });
}
