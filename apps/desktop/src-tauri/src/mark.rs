//! The bars of the app icon on their own, for a menu bar icon in one colour
//! (T-0075). macOS takes only the opacity and picks the colour itself.

/// Pixels per side: 18 points on a Retina display.
const SIDE: u32 = 36;
/// Left, top and right of each bar in the 256 pixel app icon, and its opacity.
const BARS: [(f32, f32, f32, f32); 4] = [
    (75.0, 62.0, 175.0, 1.0),
    (55.0, 117.0, 140.0, 1.0),
    (150.0, 117.0, 197.0, 0.45),
    (90.0, 172.0, 160.0, 1.0),
];
const HEIGHT: f32 = 20.0;
/// The part of the app icon that is shown: its bars with little around them.
const FROM: (f32, f32) = (50.0, 51.0);
const SHOWN: f32 = 152.0;

/// Opacity of a point of the app icon.
fn opacity(x: f32, y: f32, scale: f32) -> f32 {
    let r = HEIGHT / 2.0;
    BARS.iter()
        .map(|&(left, top, right, full)| {
            // Distance to the line through the middle of the bar, whose ends are round.
            let dx = x - x.clamp(left + r, right - r);
            let away = dx.hypot(y - (top + r)) - r;
            full * (0.5 - away / scale).clamp(0.0, 1.0)
        })
        .fold(0.0, f32::max)
}

pub fn icon() -> tauri::image::Image<'static> {
    let scale = SHOWN / SIDE as f32;
    let mut rgba = Vec::with_capacity((SIDE * SIDE * 4) as usize);
    for y in 0..SIDE {
        for x in 0..SIDE {
            let at = |i: u32, from: f32| from + (i as f32 + 0.5) * scale;
            let o = opacity(at(x, FROM.0), at(y, FROM.1), scale);
            rgba.extend([0, 0, 0, (o * 255.0).round() as u8]);
        }
    }
    tauri::image::Image::new_owned(rgba, SIDE, SIDE)
}

#[cfg(test)]
mod tests {
    #[test]
    fn four_bars_on_nothing() {
        let icon = super::icon();
        let row = |y: usize| -> Vec<u8> {
            let of = icon.rgba().chunks(4).skip(y * 36).take(36);
            of.map(|p| p[3]).collect()
        };
        assert_eq!((icon.width(), icon.height()), (36, 36));
        assert!(row(0).iter().chain(&row(35)).all(|a| *a == 0));
        // The two bars of the middle row, the second one paler, with a gap.
        let middle = row(18);
        assert_eq!((middle[10], middle[29]), (255, 115));
        assert!(middle[21..23].contains(&0));
    }
}
