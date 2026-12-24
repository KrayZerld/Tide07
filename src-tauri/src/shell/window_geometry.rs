use std::cmp::Reverse;

use serde::{Deserialize, Serialize};
#[cfg(desktop)]
use tauri::{PhysicalPosition, PhysicalSize, WebviewWindow};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NormalBounds {
    pub width: u32,
    pub height: u32,
    pub x: i32,
    pub y: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct WindowGeometry {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y: Option<i32>,
    #[serde(default)]
    pub maximized: bool,
}

impl WindowGeometry {
    pub fn from_bounds(bounds: Option<NormalBounds>, maximized: bool) -> Self {
        match bounds {
            Some(b) => Self {
                width: Some(b.width),
                height: Some(b.height),
                x: Some(b.x),
                y: Some(b.y),
                maximized,
            },
            None => Self {
                width: None,
                height: None,
                x: None,
                y: None,
                maximized,
            },
        }
    }

    pub fn normal_bounds(&self) -> Option<NormalBounds> {
        Some(NormalBounds {
            width: self.width?,
            height: self.height?,
            x: self.x?,
            y: self.y?,
        })
    }
}

/// Preserves the last normal (non-maximized) bounds when capturing geometry in a maximized state.
/// Never stores maximized full-screen dimensions as normal restore bounds.
pub fn merge_window_geometry(
    previous: Option<&WindowGeometry>,
    captured: WindowGeometry,
) -> WindowGeometry {
    if !captured.maximized {
        return captured;
    }
    let bounds = captured
        .normal_bounds()
        .or_else(|| previous.and_then(WindowGeometry::normal_bounds));
    WindowGeometry::from_bounds(bounds, true)
}

fn valid_scale(scale: f64) -> f64 {
    if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    }
}

pub fn is_valid_window_size(
    width: u32,
    height: u32,
    scale_factor: f64,
    min_logical_width: u32,
    min_logical_height: u32,
) -> bool {
    let scale = valid_scale(scale_factor);
    let logical_w = (width as f64) / scale;
    let logical_h = (height as f64) / scale;
    logical_w >= (min_logical_width as f64) - 1.0 && logical_h >= (min_logical_height as f64) - 1.0
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MonitorRect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub scale_factor: f64,
}

pub fn find_monitor_for_geometry(
    monitors: &[MonitorRect],
    x: i32,
    y: i32,
    width: u32,
    height: u32,
) -> Option<MonitorRect> {
    if monitors.is_empty() {
        return None;
    }
    let center_x = i64::from(x) + i64::from(width / 2);
    let center_y = i64::from(y) + i64::from(height / 2);
    monitors
        .iter()
        .find(|m| {
            let left = i64::from(m.x);
            let top = i64::from(m.y);
            let right = left + i64::from(m.width);
            let bottom = top + i64::from(m.height);
            center_x >= left && center_x < right && center_y >= top && center_y < bottom
        })
        .copied()
}

fn select_monitor(screens: &[MonitorRect], b: NormalBounds) -> Option<MonitorRect> {
    if let Some(center) = find_monitor_for_geometry(screens, b.x, b.y, b.width, b.height) {
        return Some(center);
    }
    // The center may fall in a gap between screens. Ignore zero-area contacts.
    fn overlap(a: i32, len_a: u32, b: i32, len_b: u32) -> u64 {
        let (a, b) = (i64::from(a), i64::from(b));
        ((a + i64::from(len_a)).min(b + i64::from(len_b)) - a.max(b)).max(0) as u64
    }
    screens
        .iter()
        .map(|m| {
            let area = overlap(m.x, m.width, b.x, b.width) * overlap(m.y, m.height, b.y, b.height);
            (area, *m)
        })
        .filter(|(area, _)| *area > 0)
        // Prefer the leftmost, then topmost display on equal overlap.
        .max_by_key(|(area, m)| (*area, Reverse(m.x), Reverse(m.y)))
        .map(|(_, m)| m)
}

fn resolve_monitor<T: Clone>(
    monitors: &[T],
    bounds: NormalBounds,
    screen_rect: impl Fn(&T) -> MonitorRect,
    primary: impl FnOnce() -> Option<T>,
) -> Option<T> {
    let screens: Vec<_> = monitors.iter().map(screen_rect).collect();
    select_monitor(&screens, bounds)
        .and_then(|screen| screens.iter().position(|m| *m == screen))
        .map(|index| monitors[index].clone())
        .or_else(primary)
        .or_else(|| monitors.first().cloned())
}

fn restore_bounds(
    bounds: NormalBounds,
    work: MonitorRect,
    min_width: u32,
    min_height: u32,
) -> NormalBounds {
    let scale = valid_scale(work.scale_factor);
    let min_w = (f64::from(min_width) * scale).ceil() as u32;
    let min_h = (f64::from(min_height) * scale).ceil() as u32;
    // If the OS minimum exceeds the work area, anchor that axis at its start
    // so the title bar remains reachable without relaxing the window minimum.
    clamp_bounds_to_monitor(
        NormalBounds {
            width: bounds.width.max(min_w),
            height: bounds.height.max(min_h),
            ..bounds
        },
        MonitorRect {
            width: work.width.max(min_w),
            height: work.height.max(min_h),
            ..work
        },
    )
}

/// Clamps restored window bounds inside the target monitor so a frameless titlebar
/// is never positioned above the top edge or off-screen after display resolution changes.
pub fn clamp_bounds_to_monitor(bounds: NormalBounds, monitor: MonitorRect) -> NormalBounds {
    let width = bounds.width.min(monitor.width.max(1));
    let height = bounds.height.min(monitor.height.max(1));
    let min_x = i64::from(monitor.x);
    let min_y = i64::from(monitor.y);
    let max_x = min_x + i64::from(monitor.width.saturating_sub(width));
    let max_y = min_y + i64::from(monitor.height.saturating_sub(height));
    let x = i64::from(bounds.x).clamp(min_x, max_x) as i32;
    let y = i64::from(bounds.y).clamp(min_y, max_y) as i32;
    NormalBounds {
        width,
        height,
        x,
        y,
    }
}

#[cfg(desktop)]
fn capture_normal_bounds(
    window: &WebviewWindow,
    min_logical_width: u32,
    min_logical_height: u32,
) -> Option<NormalBounds> {
    let scale = window.scale_factor().unwrap_or(1.0);
    let (size, pos) = (window.inner_size().ok()?, window.outer_position().ok()?);
    if !is_valid_window_size(
        size.width,
        size.height,
        scale,
        min_logical_width,
        min_logical_height,
    ) {
        return None;
    }
    Some(NormalBounds {
        width: size.width,
        height: size.height,
        x: pos.x,
        y: pos.y,
    })
}

#[cfg(desktop)]
pub fn capture_window_geometry(
    window: &WebviewWindow,
    min_logical_width: u32,
    min_logical_height: u32,
) -> Option<WindowGeometry> {
    if window.is_minimized().ok()? {
        return None;
    }
    if window.is_maximized().ok()? {
        return Some(WindowGeometry::from_bounds(None, true));
    }
    let bounds = capture_normal_bounds(window, min_logical_width, min_logical_height)?;
    Some(WindowGeometry::from_bounds(Some(bounds), false))
}

#[cfg(desktop)]
fn physical_screen(m: &tauri::Monitor) -> MonitorRect {
    MonitorRect {
        x: m.position().x,
        y: m.position().y,
        width: m.size().width,
        height: m.size().height,
        scale_factor: m.scale_factor(),
    }
}

#[cfg(desktop)]
fn target_work_area(window: &WebviewWindow, bounds: NormalBounds) -> Option<MonitorRect> {
    let monitors = window.available_monitors().unwrap_or_else(|err| {
        tracing::warn!(%err, "failed to enumerate monitors");
        Vec::new()
    });
    let target = resolve_monitor(&monitors, bounds, physical_screen, || {
        window.primary_monitor().unwrap_or_else(|err| {
            tracing::warn!(%err, "failed to query primary monitor");
            None
        })
    })?;
    let area = target.work_area();
    Some(MonitorRect {
        x: area.position.x,
        y: area.position.y,
        width: area.size.width,
        height: area.size.height,
        scale_factor: target.scale_factor(),
    })
}

#[cfg(desktop)]
pub fn restore_window_geometry(
    window: &WebviewWindow,
    geom: &WindowGeometry,
    min_logical_width: u32,
    min_logical_height: u32,
) {
    if let Some(bounds) = geom.normal_bounds() {
        if let Some(work) = target_work_area(window, bounds) {
            let restored = restore_bounds(bounds, work, min_logical_width, min_logical_height);
            // Move first so sizing uses the destination monitor's DPI.
            if let Err(err) = window.set_position(PhysicalPosition::new(restored.x, restored.y)) {
                tracing::warn!(%err, ?restored, "failed to restore window position");
            }
            if let Err(err) = window.set_size(PhysicalSize::new(restored.width, restored.height)) {
                tracing::warn!(%err, ?restored, "failed to restore window size");
            }
        } else {
            tracing::warn!(?bounds, "no monitor available for window restoration");
        }
    }

    if geom.maximized {
        if let Err(err) = window.maximize() {
            tracing::warn!(%err, "failed to restore maximized window");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: MonitorRect = MonitorRect {
        x: 0,
        y: 0,
        width: 1920,
        height: 1080,
        scale_factor: 1.0,
    };
    const SAVED: NormalBounds = NormalBounds {
        x: 120,
        y: 80,
        width: 1000,
        height: 650,
    };

    #[test]
    fn higher_dpi_expands_size_without_discarding_position() {
        let work = MonitorRect {
            scale_factor: 1.5,
            ..SCREEN
        };
        assert_eq!(
            restore_bounds(SAVED, work, 900, 600),
            NormalBounds {
                width: 1350,
                height: 900,
                ..SAVED
            }
        );
        assert_eq!(restore_bounds(SAVED, SCREEN, 900, 600), SAVED);
    }

    #[test]
    fn taskbar_strip_is_part_of_screen_but_not_restore_area() {
        let saved = NormalBounds { y: -300, ..SAVED };
        let work = MonitorRect {
            y: 48,
            height: 1032,
            ..SCREEN
        };
        assert_eq!(select_monitor(&[SCREEN], saved), Some(SCREEN));
        assert_eq!(restore_bounds(saved, work, 900, 600).y, 48);
    }

    #[test]
    fn gap_uses_largest_overlap() {
        let right = MonitorRect { x: 2200, ..SCREEN };
        let gap = NormalBounds { x: 1600, ..SAVED };
        for screens in [[SCREEN, right], [right, SCREEN]] {
            assert_eq!(select_monitor(&screens, gap), Some(right));
        }
    }

    #[test]
    fn equal_overlap_prefers_left_then_top_in_either_order() {
        let right = MonitorRect { x: 2200, ..SCREEN };
        let below = MonitorRect { y: 1280, ..SCREEN };
        // Centers at x=2060 and y=1180 bisect the respective gaps.
        for (neighbor, bounds) in [
            (right, NormalBounds { x: 1560, ..SAVED }),
            (below, NormalBounds { y: 855, ..SAVED }),
        ] {
            for screens in [[SCREEN, neighbor], [neighbor, SCREEN]] {
                assert_eq!(select_monitor(&screens, bounds), Some(SCREEN));
            }
        }
    }

    #[test]
    fn matched_monitor_skips_primary_query() {
        let other = MonitorRect { x: -1920, ..SCREEN };
        let target = resolve_monitor(
            &[other, SCREEN],
            SAVED,
            |m| *m,
            || panic!("unexpected primary query"),
        );
        assert_eq!(target, Some(SCREEN));
    }

    #[test]
    fn removed_monitor_falls_back_to_primary_then_first_available() {
        let removed = NormalBounds { x: 2300, ..SAVED };
        let first = MonitorRect { x: -1920, ..SCREEN };
        let screens = [first, SCREEN];
        let target = resolve_monitor(&screens, removed, |m| *m, || Some(SCREEN));
        assert_eq!(target, Some(SCREEN));
        assert_eq!(restore_bounds(removed, target.unwrap(), 900, 600).x, 920);
        assert_eq!(
            resolve_monitor(&screens, removed, |m| *m, || None),
            Some(first)
        );
    }

    #[test]
    fn empty_enumeration_still_tries_primary() {
        assert_eq!(
            resolve_monitor(&[], SAVED, |m| *m, || Some(SCREEN)),
            Some(SCREEN)
        );
        assert_eq!(resolve_monitor(&[], SAVED, |m| *m, || None), None);
    }

    #[test]
    fn tiny_work_area_keeps_minimum_size_and_anchors_titlebar() {
        let work = MonitorRect {
            x: -800,
            y: 40,
            width: 800,
            height: 520,
            ..SCREEN
        };
        assert_eq!(
            restore_bounds(SAVED, work, 900, 600),
            NormalBounds {
                x: -800,
                y: 40,
                width: 900,
                height: 600
            }
        );
    }

    #[test]
    fn preserves_normal_bounds_when_saving_maximized_geometry() {
        let normal = WindowGeometry::from_bounds(
            Some(NormalBounds {
                width: 1200,
                height: 760,
                x: 120,
                y: 80,
            }),
            false,
        );
        let maximized_without_cached_bounds = WindowGeometry::from_bounds(None, true);

        let merged = merge_window_geometry(Some(&normal), maximized_without_cached_bounds.clone());
        assert_eq!(
            merged,
            WindowGeometry::from_bounds(
                Some(NormalBounds {
                    width: 1200,
                    height: 760,
                    x: 120,
                    y: 80,
                }),
                true,
            )
        );

        // First-launch maximize without any prior normal bounds persists only `maximized: true`.
        let first_launch_max = merge_window_geometry(None, maximized_without_cached_bounds);
        assert_eq!(first_launch_max, WindowGeometry::from_bounds(None, true));
        assert!(first_launch_max.normal_bounds().is_none());

        // When recent normal bounds were captured before maximizing, prefer the newer bounds.
        let latest_before_max = NormalBounds {
            width: 1360,
            height: 820,
            x: 240,
            y: 90,
        };
        let merged_with_latest = merge_window_geometry(
            Some(&normal),
            WindowGeometry::from_bounds(Some(latest_before_max), true),
        );
        assert_eq!(merged_with_latest.normal_bounds(), Some(latest_before_max));
        assert!(merged_with_latest.maximized);

        let restored_capture = WindowGeometry::from_bounds(
            Some(NormalBounds {
                width: 1100,
                height: 700,
                x: 200,
                y: 100,
            }),
            false,
        );
        assert_eq!(
            merge_window_geometry(Some(&merged), restored_capture.clone()),
            restored_capture
        );
    }

    #[test]
    fn shared_edges_belong_to_the_right_or_lower_monitor_in_either_order() {
        let main = MonitorRect {
            x: 0,
            y: 0,
            width: 1920,
            height: 1080,
            scale_factor: 1.5,
        };
        let left = MonitorRect {
            x: -1920,
            scale_factor: 1.0,
            ..main
        };
        let above = MonitorRect {
            y: -1080,
            scale_factor: 1.0,
            ..main
        };
        for (neighbor, x, y) in [(left, -400, 0), (above, 0, -300)] {
            for screens in [[neighbor, main], [main, neighbor]] {
                assert_eq!(
                    find_monitor_for_geometry(&screens, x, y, 800, 600),
                    Some(main)
                );
            }
        }
        assert_eq!(find_monitor_for_geometry(&[main], 1520, 0, 800, 600), None);
        assert_eq!(find_monitor_for_geometry(&[main], 0, 780, 800, 600), None);
    }

    #[test]
    fn validates_secondary_monitor_geometry_using_target_scale_factor() {
        let monitors = [
            MonitorRect {
                x: 0,
                y: 0,
                width: 2560,
                height: 1440,
                scale_factor: 1.5,
            },
            MonitorRect {
                x: 2560,
                y: 0,
                width: 1920,
                height: 1080,
                scale_factor: 1.0,
            },
        ];

        // 1000x650 on 100% secondary monitor is valid for 900x600 min logical size,
        // even though it would be rejected if wrongly validated against primary 150% DPI.
        let target = find_monitor_for_geometry(&monitors, 2700, 120, 1000, 650)
            .expect("should match secondary monitor");
        assert_eq!(target.scale_factor, 1.0);
        assert!(is_valid_window_size(
            1000,
            650,
            target.scale_factor,
            900,
            600
        ));
        assert!(!is_valid_window_size(
            1000,
            650,
            monitors[0].scale_factor,
            900,
            600
        ));

        // Disconnected monitor coordinates should not match any monitor.
        assert!(find_monitor_for_geometry(&monitors, -3000, 100, 1000, 650).is_none());

        // Extreme unsigned sizes from hand-edited config files must not wrap into i32 matches.
        assert!(find_monitor_for_geometry(&monitors, 0, 0, u32::MAX, u32::MAX).is_none());
    }

    #[test]
    fn clamps_oversized_and_off_top_bounds_inside_target_monitor() {
        let monitor = MonitorRect {
            x: 1920,
            y: 0,
            width: 1920,
            height: 1080,
            scale_factor: 1.0,
        };

        // Top edge dragged above the monitor top (y = -48) and right edge past monitor right.
        let off_edge = NormalBounds {
            width: 1280,
            height: 800,
            x: 3200,
            y: -48,
        };
        assert_eq!(
            clamp_bounds_to_monitor(off_edge, monitor),
            NormalBounds {
                width: 1280,
                height: 800,
                x: 1920 + (1920 - 1280),
                y: 0,
            }
        );

        // Window previously sized on a 4K display shrinks to fit a 1080p display cleanly.
        let oversized = NormalBounds {
            width: 2400,
            height: 1400,
            x: 2000,
            y: 50,
        };
        assert_eq!(
            clamp_bounds_to_monitor(oversized, monitor),
            NormalBounds {
                width: 1920,
                height: 1080,
                x: 1920,
                y: 0,
            }
        );
    }
}
