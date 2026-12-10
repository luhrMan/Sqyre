//! The image match behind overlay-button visibility gates
//! ([`sqyre_overlay::OverlayVisibilityPoller`] schedules it).

use rayon::prelude::*;
use sqyre_capture::shared_capturer;
use sqyre_domain::{CoordinateRef, Macro};
use sqyre_match::{
    blur_image_owned, find_peaks_for_method, match_template_with_prepared, prepare_search,
    prepare_template, search_blur_kernel,
};
use sqyre_overlay::GateMatch;
use sqyre_persist::{CatalogView, OverlayVisibilityGate};
use sqyre_ports::clamp_search_rect;
use sqyre_vision::{
    get_cached_blurred_template, get_cached_image_mask, get_cached_prepared_template,
    rgb_capture_to_image_buf, scale_for_match,
};

/// [`sqyre_overlay::GateMatchFn`]: capture the gate's search area and look for
/// any target variant.
pub(crate) fn match_gate(
    catalog: CatalogView<'_>,
    gate: &OverlayVisibilityGate,
    close_dist: i32,
) -> Option<GateMatch> {
    if gate.targets.is_empty() || gate.search_area.trim().is_empty() {
        return Some(GateMatch {
            found: false,
            fresh: true,
        });
    }
    let macro_ = Macro::new("", 0, vec![]);
    let area = CoordinateRef(gate.search_area.clone());
    let (lx, ty, rx, by) = catalog.resolve_search_area(&area, &macro_).ok()?;
    let capturer = shared_capturer().ok()?;
    let vb = capturer.virtual_bounds_ref().ok();
    let bounds = clamp_search_rect(lx, ty, rx, by, vb).ok()?;
    // Never `*_fresh_ref` — compositor kick steals game focus. X11 is live;
    // portal waits briefly for a spontaneous frame, then reports whether it
    // advanced so the worker can retry instead of sleeping a full interval.
    let (rgb, fresh) = capturer.capture_rect_rgb_quiet_ref(bounds).ok()?;
    let search = rgb_capture_to_image_buf(rgb);
    let kernel = search_blur_kernel(gate.blur);
    let search_blurred = match blur_image_owned(search, kernel) {
        Ok(b) => b,
        Err(_) => return None,
    };
    let threshold = gate.tolerance as f32;
    let method = gate.match_method;
    let scale_percent = sqyre_domain::Bounded::MATCH_SCALE_PERCENT.clamp(gate.match_scale_percent);
    let full_scale = scale_percent >= sqyre_domain::DEFAULT_MATCH_SCALE_PERCENT;
    let search_prep = full_scale.then(|| prepare_search(&search_blurred));

    for target in &gate.targets {
        let paths = catalog.variant_paths(target);
        if paths.is_empty() {
            continue;
        }
        let mask_path = catalog.mask_path(target);
        // Warm caches on this thread before parallel variant match (same deadlock
        // class as image search: inflight gates + nested FFT rayon).
        if full_scale {
            for path in &paths {
                let Ok(template_blurred) =
                    get_cached_blurred_template(path, kernel, sqyre_domain::PlaneFlip::None)
                else {
                    continue;
                };
                let mask_bytes = mask_path.as_ref().and_then(|p| {
                    get_cached_image_mask(
                        p,
                        template_blurred.height,
                        template_blurred.width,
                        sqyre_domain::PlaneFlip::None,
                    )
                });
                let _ = get_cached_prepared_template(
                    path,
                    kernel,
                    sqyre_domain::PlaneFlip::None,
                    template_blurred.as_ref(),
                    mask_path.as_deref(),
                    mask_bytes.as_ref().map(|m| m.as_slice()),
                    method,
                );
                if mask_path.is_none() {
                    if let Some(prep) = search_prep.as_ref() {
                        prep.warm_fft_for_template(
                            &search_blurred,
                            template_blurred.width,
                            template_blurred.height,
                        );
                    }
                }
            }
        }
        let hit = paths.par_iter().any(|path| {
            let Ok(template_blurred) =
                get_cached_blurred_template(path, kernel, sqyre_domain::PlaneFlip::None)
            else {
                return false;
            };
            let tmpl_w = template_blurred.width;
            let tmpl_h = template_blurred.height;
            if tmpl_w == 0 || tmpl_h == 0 {
                return false;
            }
            let mask_bytes = mask_path.as_ref().and_then(|p| {
                get_cached_image_mask(p, tmpl_h, tmpl_w, sqyre_domain::PlaneFlip::None)
            });
            if full_scale {
                let Ok(prepared) = get_cached_prepared_template(
                    path,
                    kernel,
                    sqyre_domain::PlaneFlip::None,
                    template_blurred.as_ref(),
                    mask_path.as_deref(),
                    mask_bytes.as_ref().map(|m| m.as_slice()),
                    method,
                ) else {
                    return false;
                };
                match_template_with_prepared(
                    &search_blurred,
                    template_blurred.as_ref(),
                    &prepared,
                    search_prep.as_ref(),
                )
                .ok()
                .map(|map| find_peaks_for_method(&map, threshold, close_dist, method))
                .is_some_and(|hits| !hits.is_empty())
            } else {
                let scaled = scale_for_match(
                    &search_blurred,
                    template_blurred.as_ref(),
                    mask_bytes.as_ref().map(|m| m.as_slice()),
                    scale_percent,
                );
                let Ok(prepared) =
                    prepare_template(&scaled.template, scaled.mask.as_deref(), method)
                else {
                    return false;
                };
                let prep = prepare_search(&scaled.search);
                match_template_with_prepared(
                    &scaled.search,
                    &scaled.template,
                    &prepared,
                    Some(&prep),
                )
                .ok()
                .map(|map| find_peaks_for_method(&map, threshold, close_dist, method))
                .is_some_and(|hits| !hits.is_empty())
            }
        });
        if hit {
            return Some(GateMatch { found: true, fresh });
        }
    }
    Some(GateMatch {
        found: false,
        fresh,
    })
}
