//! Getting a picture onto a lock surface: its size in pixels, the shared-memory buffer and the
//! first plain frame.

use smithay_client_toolkit::output::OutputState;
use smithay_client_toolkit::session_lock::SessionLockSurface;
use smithay_client_toolkit::shm::slot::SlotPool;
use wayland_client::protocol::wl_shm;

use super::Screen;
use super::draw::Layers;

/// A screen in pixels, and its scale.
pub(super) fn pixels(output_state: &OutputState, screen: &Screen) -> (u32, u32, f32) {
    let scale = output_state
        .info(&screen.output)
        .map_or(1, |info| info.scale_factor.max(1)) as f32;
    (
        (screen.size.0 as f32 * scale) as u32,
        (screen.size.1 as f32 * scale) as u32,
        scale,
    )
}

/// Puts the picture on the surface: the words over the picture behind, as the buffer's BGRA
/// (the pixmaps hold RGBA, premultiplied).
pub(super) fn present(
    pool: &mut SlotPool,
    surface: &SessionLockSurface,
    layers: &Layers,
    scale: i32,
) {
    let behind = &layers.behind;
    let (width, height) = (behind.width() as i32, behind.height() as i32);
    let Ok((buffer, canvas)) =
        pool.create_buffer(width, height, width * 4, wl_shm::Format::Argb8888)
    else {
        eprintln!("breve: no room for a frame");
        return;
    };
    let (target, _) = canvas.as_chunks_mut::<4>();
    let (behind, _) = behind.data().as_chunks::<4>();
    for (target, [r, g, b, a]) in target.iter_mut().zip(behind) {
        *target = [*b, *g, *r, *a];
    }
    let (top, _) = layers.top.data().as_chunks::<4>();
    for &(row, from, to) in layers.spans {
        let range = (row * width as u32 + from) as usize..(row * width as u32 + to) as usize;
        for (target, over) in target[range.clone()].iter_mut().zip(&top[range]) {
            // Premultiplied: what is over, plus what shows through.
            let through = 255 - u32::from(over[3]);
            let mix = |over: u8, behind: u8| {
                (u32::from(over) + (u32::from(behind) * through + 127) / 255).min(255) as u8
            };
            let [b, g, r, a] = *target;
            *target = [
                mix(over[2], b),
                mix(over[1], g),
                mix(over[0], r),
                mix(over[3], a),
            ];
        }
    }
    let wl_surface = surface.wl_surface();
    wl_surface.set_buffer_scale(scale);
    wl_surface.damage_buffer(0, 0, width, height);
    if buffer.attach_to(wl_surface).is_ok() {
        wl_surface.commit();
    }
}

/// A solid dark frame, the quickest way to cover a screen the moment it is configured.
pub(super) fn cover_plain(pool: &mut SlotPool, screen: &Screen) {
    let (width, height) = (screen.size.0 as i32, screen.size.1 as i32);
    let Ok((buffer, canvas)) =
        pool.create_buffer(width, height, width * 4, wl_shm::Format::Argb8888)
    else {
        return;
    };
    let (pixels, _) = canvas.as_chunks_mut::<4>();
    pixels.fill([16, 12, 12, 255]);
    let wl_surface = screen.surface.wl_surface();
    wl_surface.damage_buffer(0, 0, width, height);
    if buffer.attach_to(wl_surface).is_ok() {
        wl_surface.commit();
    }
}
