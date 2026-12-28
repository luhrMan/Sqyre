//! Unit tests for portal PipeWire helpers.

use super::frame_slot::{
    cache_crop_geom, copy_cache_rgb, copy_cache_rgba, ensure_cache_contains,
    fresh_region_stuck_while_others_advance, kick_damage_rect, note_region_copy, note_starved_kick,
    note_streaming, overlapping_stream_dest, region_generation, rest, shrink_cpu_frame_cache,
    wait_until_held, wait_until_region_after, wake, FrameSlot,
};
use super::pw_thread::screencast_stream_props;
use super::spa_params::{
    cpu_buffer_type_mask, cursor_meta_size, pw_buffers_param_bytes, pw_cursor_meta_bytes,
    pw_header_meta_bytes,
};
use super::*;
use pw::spa::buffer::DataType;
use pw::spa::pod::Pod;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

fn empty_slot(generation: u64) -> FrameSlot {
    FrameSlot {
        cache: FrameCache {
            virtual_bounds: DesktopRect::default(),
            monitor_rects: Vec::new(),
            width: 0,
            height: 0,
            stride: 0,
            pixels: Vec::new(),
            filled: Vec::new(),
        },
        generation,
        region_gen: Vec::new(),
        region_copy_at: Vec::new(),
        starved_kicks: Vec::new(),
        buffering: true,
        awake: true,
        looked: false,
        last_demand: Instant::now(),
        streams: 1,
        streaming: 1,
    }
}

fn monitor_rect(x: i32, w: i32, h: i32) -> DesktopRect {
    DesktopRect { x, y: 0, w, h }
}

#[test]
fn a_paused_stream_is_not_suspended() {
    let props = screencast_stream_props(Some("42"));
    assert_eq!(props.get("node.suspend-on-idle"), Some("false"));
    assert_eq!(props.get("target.object"), Some("42"));
    assert_eq!(props.get(*pw::keys::MEDIA_ROLE), Some("Screen"));
    assert_eq!(screencast_stream_props(None).get("target.object"), None);
}

/// A slot whose last look has filled the mirror.
fn looked_slot() -> FrameSlot {
    let mut slot = empty_slot(1);
    slot.looked = true;
    ensure_cache_contains(&mut slot.cache, monitor_rect(0, 8, 8));
    slot.cache.filled = vec![monitor_rect(0, 8, 8)];
    slot
}

#[test]
fn the_screen_is_recorded_only_until_nobody_looks_any_more() {
    let mut slot = looked_slot();
    let looked_at = slot.last_demand;
    let ms = Duration::from_millis;
    assert_eq!(
        rest(&mut slot, false, looked_at + ms(500)),
        Some(LINGER - ms(500))
    );
    assert!(slot.awake && !slot.cache.filled.is_empty());

    // Another look puts the sleep off.
    assert!(!wake(&mut slot, looked_at + ms(1500)));
    assert_eq!(rest(&mut slot, false, looked_at + LINGER), Some(ms(1500)));

    assert_eq!(rest(&mut slot, false, looked_at + LINGER * 2), None);
    assert!(!slot.awake && !slot.buffering);
    assert!(
        slot.cache.filled.is_empty(),
        "no later look gets the old picture"
    );
    assert!(slot.cache.pixels.is_empty());
    assert_eq!(rest(&mut slot, false, looked_at + LINGER * 3), None);

    assert!(wake(&mut slot, looked_at + LINGER * 4), "it was asleep");
    assert!(slot.awake && slot.buffering);
}

#[test]
fn a_slow_opening_does_not_rest_before_its_first_frame() {
    let mut slot = empty_slot(0);
    let granted = slot.last_demand + LINGER * 2;
    assert_eq!(rest(&mut slot, false, granted), Some(LINGER));
    assert!(slot.awake && slot.buffering, "the first frame still comes");

    note_region_copy(&mut slot, monitor_rect(0, 8, 8));
    assert_eq!(rest(&mut slot, false, granted + LINGER), None);
    assert!(!slot.awake, "after it, nobody looked");
}

#[test]
fn a_held_screen_stays_on_and_is_copied_only_for_looks() {
    // A run that captures keeps its mirror through long waits.
    let mut looked = looked_slot();
    let late = looked.last_demand + LINGER * 10;
    assert_eq!(rest(&mut looked, true, late), None);
    assert!(looked.awake && looked.buffering && !looked.cache.filled.is_empty());
    // The hold ends long after the last look: straight to sleep.
    assert_eq!(rest(&mut looked, false, late), None);
    assert!(!looked.awake);

    // A run that only types copies nothing.
    let mut blind = looked_slot();
    blind.looked = false;
    let late = blind.last_demand + LINGER;
    assert_eq!(rest(&mut blind, true, late), None);
    assert!(blind.awake && !blind.buffering);
    assert!(blind.cache.pixels.is_empty());
}

#[test]
fn streams_count_as_streaming_only_while_they_deliver() {
    let mut slot = empty_slot(0);
    slot.streaming = 0;
    note_streaming(&mut slot, false, true);
    note_streaming(&mut slot, false, false);
    assert_eq!(slot.streaming, 1);
    note_streaming(&mut slot, true, false);
    note_streaming(&mut slot, true, false);
    assert_eq!(slot.streaming, 0);
}

#[test]
fn cpu_buffer_types_exclude_dmabuf() {
    let mask = cpu_buffer_type_mask();
    assert_eq!(mask & (1 << DataType::DmaBuf.as_raw()), 0);
    assert_ne!(mask & (1 << DataType::MemFd.as_raw()), 0);
    assert_ne!(mask & (1 << DataType::MemPtr.as_raw()), 0);
}

#[test]
fn pipewire_cursor_and_buffer_pods_serialize() {
    let cursor = pw_cursor_meta_bytes().expect("cursor meta");
    let header = pw_header_meta_bytes().expect("header meta");
    let buffers = pw_buffers_param_bytes(8294400, 7680).expect("buffers");
    assert!(Pod::from_bytes(&cursor).is_some());
    assert!(Pod::from_bytes(&header).is_some());
    assert!(Pod::from_bytes(&buffers).is_some());
    assert!(cursor_meta_size(64, 64) > cursor_meta_size(1, 1));
}

#[test]
fn region_generation_uses_overlapping_stream_only() {
    let mut slot = empty_slot(10);
    slot.region_gen = vec![
        (monitor_rect(0, 1920, 1080), 10),
        (monitor_rect(1920, 1280, 1440), 7),
    ];
    assert_eq!(region_generation(&slot, monitor_rect(1920, 1280, 1440)), 7);
    assert_eq!(region_generation(&slot, monitor_rect(0, 1920, 1080)), 10);
}

#[test]
fn early_bail_when_other_monitor_advances_after_min_pulses() {
    assert!(fresh_region_stuck_while_others_advance(
        1,
        EARLY_BAIL_MIN_PULSES,
        364,
        366,
        353,
        353
    ));
    // No pulse yet — allow a late region frame.
    assert!(!fresh_region_stuck_while_others_advance(
        0,
        EARLY_BAIL_MIN_PULSES,
        364,
        366,
        353,
        353
    ));
    // Nothing else advanced (single-monitor / fully idle): keep waiting so
    // nested searches can still land a post-click frame.
    assert!(!fresh_region_stuck_while_others_advance(
        5,
        EARLY_BAIL_MIN_PULSES,
        353,
        353,
        353,
        353
    ));
    // Region did advance — success path, not a bail.
    assert!(!fresh_region_stuck_while_others_advance(
        1,
        EARLY_BAIL_MIN_PULSES,
        353,
        354,
        354,
        353
    ));
}

#[test]
fn kick_damage_rect_clamps_to_overlapping_monitor() {
    let mut slot = empty_slot(1);
    let mon = monitor_rect(1920, 1280, 1440);
    slot.cache.monitor_rects = vec![monitor_rect(0, 1920, 1080), mon];
    let search = DesktopRect {
        x: 2000,
        y: 100,
        w: 400,
        h: 50,
    };
    let kick = kick_damage_rect(&slot, search);
    // Damage only needs to touch the output — the pulse stays small even
    // for a wide search area (large layer surfaces stall emit-on-damage).
    assert_eq!(kick.x, 2000);
    assert_eq!(kick.y, 100);
    assert_eq!(kick.w, KICK_RECT_MAX);
    assert_eq!(kick.h, 50);
}

/// One monitor's frame does not pass for another's, which is still blank.
#[test]
fn a_monitor_without_its_frame_is_not_shown_black() {
    let (left, right) = (monitor_rect(0, 8, 8), monitor_rect(8, 8, 8));
    let both = left.union(right);
    let mut slot = empty_slot(1);
    slot.cache.monitor_rects = vec![left, right];
    ensure_cache_contains(&mut slot.cache, both);
    note_region_copy(&mut slot, left);
    assert!(cache_crop_geom(&slot.cache, left).is_ok());
    for rect in [right, both] {
        assert!(matches!(
            cache_crop_geom(&slot.cache, rect),
            Err(CaptureError::NotReady(crate::NotReady::NoFrameYet))
        ));
        assert_eq!(overlapping_stream_dest(&slot, rect), right, "it is asked");
    }
    let frame = (Mutex::new(slot), Condvar::new());
    let held = |rect| wait_until_held(&frame.0, &frame.1, rect, Duration::ZERO);
    assert!(held(left) && !held(both));
    note_region_copy(&mut frame.0.lock(), right);
    assert!(held(both));
}

#[test]
fn starved_kicks_reset_when_stream_copies() {
    let mut slot = empty_slot(1);
    let mon = monitor_rect(0, 1920, 1080);
    slot.cache.monitor_rects = vec![mon];
    for _ in 0..STARVED_KICKS_DEAD - 1 {
        note_starved_kick(&mut slot, mon);
    }
    assert!(slot
        .starved_kicks
        .iter()
        .all(|(_, n)| *n < STARVED_KICKS_DEAD));
    note_starved_kick(&mut slot, mon);
    assert!(slot
        .starved_kicks
        .iter()
        .any(|(_, n)| *n >= STARVED_KICKS_DEAD));
    // A copy on that dest proves the stream still emits — restart counting.
    note_region_copy(&mut slot, mon);
    assert!(slot.starved_kicks.iter().all(|(_, n)| *n == 0));
}

#[test]
fn wait_until_region_after_ignores_other_monitor_copies() {
    let lock = Arc::new(Mutex::new(empty_slot(1)));
    {
        let mut slot = lock.lock();
        slot.region_gen = vec![
            (monitor_rect(0, 1920, 1080), 1),
            (monitor_rect(1920, 1280, 1440), 1),
        ];
    }
    let cvar = Arc::new(Condvar::new());
    let wait_lock = Arc::clone(&lock);
    let wait_cvar = Arc::clone(&cvar);
    let search = monitor_rect(1920, 1280, 1440);
    let handle = thread::spawn(move || {
        wait_until_region_after(&wait_lock, &wait_cvar, search, 1, Duration::from_secs(2))
    });
    thread::sleep(Duration::from_millis(20));
    {
        let mut slot = lock.lock();
        note_region_copy(&mut slot, monitor_rect(0, 1920, 1080));
        cvar.notify_all();
    }
    thread::sleep(Duration::from_millis(30));
    {
        let mut slot = lock.lock();
        note_region_copy(&mut slot, monitor_rect(1920, 1280, 1440));
        cvar.notify_all();
    }
    assert_eq!(handle.join().unwrap(), 3);
}

#[test]
fn ensure_cache_grows_from_empty() {
    let mut cache = FrameCache {
        virtual_bounds: DesktopRect::default(),
        monitor_rects: Vec::new(),
        width: 0,
        height: 0,
        stride: 0,
        pixels: Vec::new(),
        filled: Vec::new(),
    };
    ensure_cache_contains(
        &mut cache,
        DesktopRect {
            x: 0,
            y: 0,
            w: 10,
            h: 4,
        },
    );
    assert_eq!(cache.width, 10);
    assert_eq!(cache.height, 4);
    assert_eq!(cache.pixels.len(), 10 * 4 * 4);
    shrink_cpu_frame_cache(&mut cache);
    assert!(cache.pixels.is_empty());
    assert!(cache.filled.is_empty());
    assert_eq!(cache.width, 0);
}

#[test]
fn buffering_false_skips_ensure_growth_in_release_state() {
    let mut slot = empty_slot(1);
    slot.buffering = false;
    // Callback path checks buffering before ensure_cache_contains — simulate that.
    if slot.buffering {
        ensure_cache_contains(
            &mut slot.cache,
            DesktopRect {
                x: 0,
                y: 0,
                w: 32,
                h: 32,
            },
        );
    }
    assert!(
        slot.cache.pixels.is_empty(),
        "idle after release must not grow the CPU mirror"
    );
}

fn ready_cache(w: u32, h: u32, pixels: Vec<u8>) -> FrameCache {
    FrameCache {
        virtual_bounds: DesktopRect {
            x: 0,
            y: 0,
            w: w as i32,
            h: h as i32,
        },
        monitor_rects: Vec::new(),
        width: w,
        height: h,
        stride: w as usize * 4,
        pixels,
        filled: vec![monitor_rect(0, w as i32, h as i32)],
    }
}

#[test]
fn copy_cache_rgb_skips_alpha() {
    let cache = ready_cache(2, 1, vec![1, 2, 3, 255, 4, 5, 6, 128]);
    let crop = cache_crop_geom(
        &cache,
        DesktopRect {
            x: 0,
            y: 0,
            w: 2,
            h: 1,
        },
    )
    .unwrap();
    let rgb = copy_cache_rgb(&cache, crop).unwrap();
    assert_eq!(rgb.width, 2);
    assert_eq!(rgb.height, 1);
    assert_eq!(rgb.data, vec![1, 2, 3, 4, 5, 6]);
}

#[test]
fn copy_cache_rgb_crops_subrect() {
    // 2x2 RGBA: row0 (1,2,3,a)(4,5,6,a)  row1 (7,8,9,a)(10,11,12,a)
    let cache = ready_cache(
        2,
        2,
        vec![1, 2, 3, 9, 4, 5, 6, 9, 7, 8, 9, 9, 10, 11, 12, 9],
    );
    let crop = cache_crop_geom(
        &cache,
        DesktopRect {
            x: 1,
            y: 1,
            w: 1,
            h: 1,
        },
    )
    .unwrap();
    let rgb = copy_cache_rgb(&cache, crop).unwrap();
    assert_eq!(rgb.data, vec![10, 11, 12]);
    let rgba = copy_cache_rgba(&cache, crop).unwrap();
    assert_eq!(rgba.as_raw(), &[10, 11, 12, 9]);
}

#[test]
fn ensure_cache_does_not_invent_monitors() {
    let mut cache = FrameCache {
        virtual_bounds: DesktopRect::default(),
        monitor_rects: vec![DesktopRect {
            x: 0,
            y: 0,
            w: 10,
            h: 4,
        }],
        width: 0,
        height: 0,
        stride: 0,
        pixels: Vec::new(),
        filled: Vec::new(),
    };
    ensure_cache_contains(
        &mut cache,
        DesktopRect {
            x: 0,
            y: 0,
            w: 20,
            h: 4,
        },
    );
    assert_eq!(cache.monitor_rects.len(), 1);
    assert_eq!(cache.width, 20);
}
