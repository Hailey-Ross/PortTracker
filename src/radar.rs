pub fn radar_rgba(size: u32) -> Vec<u8> {
    let c = size as f32 / 2.0;
    let mut rgba = vec![0u8; (size * size * 4) as usize];
    for y in 0..size {
        for x in 0..size {
            let (dx, dy) = (x as f32 + 0.5 - c, y as f32 + 0.5 - c);
            let r = (dx * dx + dy * dy).sqrt() / c;
            if r > 1.0 {
                continue;
            }
            let i = ((y * size + x) * 4) as usize;
            let mut col = [20.0f32, 30.0, 38.0];
            let ang = dx.atan2(-dy).rem_euclid(std::f32::consts::TAU);
            let sweep = (1.0 - ang / 1.6).max(0.0);
            for (k, v) in col.iter_mut().zip([62.0, 207.0, 142.0]) {
                *k += (v - *k) * sweep * 0.55;
            }
            let ring = |at: f32, w: f32| ((w - (r - at).abs()) / w).clamp(0.0, 1.0);
            let rings = ring(0.93, 0.08).max(ring(0.55, 0.06));
            for (k, v) in col.iter_mut().zip([62.0, 207.0, 142.0]) {
                *k += (v - *k) * rings;
            }
            let (bx, by) = (dx / c - 0.32, dy / c + 0.30);
            if bx * bx + by * by < 0.016 {
                col = [240.0, 180.0, 41.0];
            }
            let edge = ((1.0 - r) * c).clamp(0.0, 1.0);
            rgba[i] = col[0] as u8;
            rgba[i + 1] = col[1] as u8;
            rgba[i + 2] = col[2] as u8;
            rgba[i + 3] = (edge * 255.0) as u8;
        }
    }
    rgba
}
