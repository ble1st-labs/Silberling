#![allow(unsafe_code)]
//! JNI surface for playback streams (`NativeBridge.nativeStream*`). Kotlin's proxy-fd callback
//! calls [nativeStreamRead] for every read libVLC makes; that path returns plain ints (bytes or
//! -errno), no JSON. Opening prepares the disc: UDF listing, capacity, encryption check.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Instant;

use jni::JNIEnv;
use jni::objects::{JByteArray, JClass};
use jni::sys::{jint, jlong, jstring};
use log::{debug, info, warn};
use serde_json::json;

use crate::jni_api::{guard, new_string_or_null};
use crate::playback::{DiscStream, SharedSource};
use crate::source::{ReadError, SectorSource};

static STREAMS: Mutex<BTreeMap<i64, Arc<DiscStream>>> = Mutex::new(BTreeMap::new());
static NEXT_HANDLE: AtomicI64 = AtomicI64::new(2_000_001);

fn registry() -> MutexGuard<'static, BTreeMap<i64, Arc<DiscStream>>> {
    STREAMS.lock().unwrap_or_else(|p| p.into_inner())
}

fn err(message: &str, disconnected: bool) -> String {
    json!({ "ok": false, "error": message, "disconnected": disconnected }).to_string()
}

fn err_code(message: &str, code: &str) -> String {
    json!({ "ok": false, "error": message, "code": code, "disconnected": false }).to_string()
}

const PLAYBACK_KBPS: u32 = 4 * crate::scsi::cdb::DVD_1X_KBPS;

fn register(stream: DiscStream, title: &str) -> String {
    let size = stream.size_bytes();
    let handle = NEXT_HANDLE.fetch_add(1, Ordering::Relaxed);
    registry().insert(handle, Arc::new(stream));
    info!("Wiedergabe-Stream als Handle {handle} registriert ({size} B)");
    json!({ "ok": true, "value": { "handle": handle, "size": size, "title": title } }).to_string()
}

#[unsafe(no_mangle)] // nosemgrep
pub extern "system" fn Java_de_ble1st_silberling_NativeBridge_nativeStreamOpenDrive<'l>(mut env: JNIEnv<'l>, _class: JClass<'l>, drive_handle: jlong) -> jstring {
    info!("JNI nativeStreamOpenDrive(drive={drive_handle})");
    let started = Instant::now();
    let json = guard("nativeStreamOpenDrive", err("interner Fehler (Panic) beim Öffnen des Streams", false), || {
        let Some(shared) = crate::jni_drive::shared_drive(drive_handle) else {
            return err(&format!("Laufwerks-Handle {drive_handle} ist nicht (mehr) offen"), false);
        };
        let (title, decoder, sectors, label) = {
            let mut d = shared.lock().unwrap_or_else(|p| p.into_inner());
            let listing = match crate::dvd::list(&mut *d) {
                Ok(l) => l,
                Err(e) => return err(&format!("Disc nicht lesbar: {e}"), e.contains("getrennt")),
            };
            if !listing.has_video_ts {
                return err("Keine Video-DVD (VIDEO_TS fehlt)", false);
            }
            let vobs = crate::dvd::vob_files(&listing);
            let decoder = crate::decoder::get().filter(|dec| dec.probe(&mut *d));
            if decoder.is_none() {
                match vobs.iter().min_by_key(|(_, lba, _)| *lba) {
                    Some((_, lba, _)) => match crate::source::detect::sector_scrambled(&mut *d, *lba) {
                        Ok(true) => {
                            info!("Disc ist verschlüsselt – Wiedergabe verweigert");
                            return err_code("Disc ist verschlüsselt", "scrambled_disc");
                        }
                        Ok(false) => {}
                        Err(e) => {
                            let disconnected = matches!(e, ReadError::Disconnected);
                            return err(&format!("Verschlüsselungsprüfung fehlgeschlagen: {e}"), disconnected);
                        }
                    },
                    None => {}
                }
            }
            // Playback needs ≈1.3x at most; 4x keeps the drive quiet with plenty of headroom.
            let speed = d.set_read_speed(Some(PLAYBACK_KBPS));
            info!("Wiedergabe-Drehzahl: {}", if speed.applied() { "gedrosselt auf 4x" } else { "Laufwerks-Standard (Vorgabe abgelehnt)" });
            let sectors = d.sector_count();
            (listing.logical_volume_id.clone(), decoder, sectors, d.label().to_string())
        };
        let source: SharedSource = shared;
        let stream = DiscStream::open(&format!("Laufwerk „{label}“ / {title}"), source, decoder, sectors);
        info!("Stream vorbereitet in {} ms", started.elapsed().as_millis());
        register(stream, &title)
    });
    new_string_or_null(&mut env, &json)
}

#[unsafe(no_mangle)] // nosemgrep
pub extern "system" fn Java_de_ble1st_silberling_NativeBridge_nativeStreamOpenIso<'l>(mut env: JNIEnv<'l>, _class: JClass<'l>, iso_handle: jlong) -> jstring {
    info!("JNI nativeStreamOpenIso(iso={iso_handle})");
    let json = guard("nativeStreamOpenIso", err("interner Fehler (Panic) beim Öffnen des Streams", false), || {
        let Some(shared) = crate::jni_iso::shared_iso(iso_handle) else {
            return err(&format!("ISO-Handle {iso_handle} ist nicht (mehr) offen"), false);
        };
        let (title, decoder, sectors, label) = {
            let mut iso = shared.lock().unwrap_or_else(|p| p.into_inner());
            let listing = crate::dvd::list(&mut *iso).ok();
            let decoder = crate::decoder::get().filter(|dec| dec.probe(&mut *iso));
            if decoder.is_none()
                && let Some(l) = listing.as_ref()
                && let Some((_, lba, _)) = crate::dvd::vob_files(l).iter().max_by_key(|(_, _, s)| *s)
            {
                match crate::source::detect::sector_scrambled(&mut *iso, *lba) {
                    Ok(true) => {
                        info!("ISO enthält verschlüsselte Sektoren – Wiedergabe verweigert");
                        return err_code("ISO enthält verschlüsselte Sektoren", "scrambled_disc");
                    }
                    Ok(false) => {}
                    Err(e) => {
                        let disconnected = matches!(e, ReadError::Disconnected);
                        return err(&format!("Verschlüsselungsprüfung fehlgeschlagen: {e}"), disconnected);
                    }
                }
            }
            (listing.map(|l| l.logical_volume_id).unwrap_or_default(), decoder, iso.sector_count(), iso.describe())
        };
        let source: SharedSource = shared;
        let stream = DiscStream::open(&label, source, decoder, sectors);
        register(stream, &title)
    });
    new_string_or_null(&mut env, &json)
}

/// Returns bytes read (0 = end), or -errno.
#[unsafe(no_mangle)] // nosemgrep
pub extern "system" fn Java_de_ble1st_silberling_NativeBridge_nativeStreamRead<'l>(
    env: JNIEnv<'l>,
    _class: JClass<'l>,
    handle: jlong,
    offset: jlong,
    size: jint,
    buf: JByteArray<'l>,
) -> jint {
    guard("nativeStreamRead", -libc::EIO, || {
        let Some(stream) = registry().get(&handle).cloned() else {
            warn!("nativeStreamRead: Stream {handle} unbekannt");
            return -libc::EBADF;
        };
        if offset < 0 || size < 0 {
            return -libc::EINVAL;
        }
        thread_local! {
            static SCRATCH: std::cell::RefCell<Vec<u8>> = const { std::cell::RefCell::new(Vec::new()) };
        }
        SCRATCH.with(|scratch| {
            let mut scratch = scratch.borrow_mut();
            scratch.resize(size as usize, 0);
            match stream.read_at(offset as u64, &mut scratch[..]) {
                Ok(n) => {
                    // SAFETY-free: jbyte is i8; reinterpret the filled prefix.
                    let bytes: &[i8] = bytemuck::cast_slice(&scratch[..n]);
                    if let Err(e) = env.set_byte_array_region(&buf, 0, bytes) {
                        warn!("nativeStreamRead: Kopieren nach Java fehlgeschlagen: {e}");
                        return -libc::EIO;
                    }
                    n as jint
                }
                Err(ReadError::Disconnected) => -libc::ENXIO,
                Err(e) => {
                    warn!("nativeStreamRead({offset}+{size}): {e}");
                    -libc::EIO
                }
            }
        })
    })
}


#[unsafe(no_mangle)] // nosemgrep
pub extern "system" fn Java_de_ble1st_silberling_NativeBridge_nativeStreamStats<'l>(mut env: JNIEnv<'l>, _class: JClass<'l>, handle: jlong) -> jstring {
    let json = guard("nativeStreamStats", err("Panic", false), || match registry().get(&handle) {
        Some(s) => json!({ "ok": true, "value": s.stats() }).to_string(),
        None => err("Stream nicht offen", false),
    });
    new_string_or_null(&mut env, &json)
}

/// Phase 6.6: Android asked for memory back. `keep_mib` is what the block cache may still use;
/// `why` names the trim level for the log. Trims every open stream, since there is normally one.
#[unsafe(no_mangle)] // nosemgrep
pub extern "system" fn Java_de_ble1st_silberling_NativeBridge_nativeStreamTrim<'l>(mut env: JNIEnv<'l>, _class: JClass<'l>, keep_mib: jint, why: jni::objects::JString<'l>) {
    let reason = env.get_string(&why).map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|_| "unbekannt".into());
    guard("nativeStreamTrim", (), || {
        let streams: Vec<Arc<DiscStream>> = registry().values().cloned().collect();
        if streams.is_empty() {
            debug!("nativeStreamTrim({keep_mib} MiB, {reason}): kein Stream offen");
            return;
        }
        for s in streams {
            s.trim(keep_mib.max(0) as usize, &reason);
        }
    });
}

#[unsafe(no_mangle)] // nosemgrep
pub extern "system" fn Java_de_ble1st_silberling_NativeBridge_nativeStreamClose<'l>(_env: JNIEnv<'l>, _class: JClass<'l>, handle: jlong) {
    guard("nativeStreamClose", (), || match registry().remove(&handle) {
        Some(stream) => match Arc::try_unwrap(stream) {
            Ok(mut s) => s.close(),
            Err(still_used) => {
                debug!("Stream {handle}: noch ein Leseaufruf aktiv, schließt beim letzten Zugriff");
                drop(still_used);
            }
        },
        None => warn!("nativeStreamClose: Stream {handle} war nicht offen"),
    });
}
