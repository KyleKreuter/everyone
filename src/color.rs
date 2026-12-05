// SPDX-License-Identifier: GPL-3.0-or-later
//! Conversion from sRGB to the OKLab perceptual colour space.
//!
//! OKLab is defined by Björn Ottosson: <https://bottosson.github.io/posts/oklab/>.

use std::sync::OnceLock;

/// Linear-light value of each 8-bit sRGB channel value.
fn linear_table() -> &'static [f32; 256] {
    static TABLE: OnceLock<[f32; 256]> = OnceLock::new();
    TABLE.get_or_init(|| {
        let mut table = [0.0; 256];
        for (i, v) in table.iter_mut().enumerate() {
            let c = i as f64 / 255.0;
            let lin = if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            };
            *v = lin as f32;
        }
        table
    })
}

/// Converts an 8-bit sRGB colour to OKLab `(L, a, b)`.
///
/// `L` is 0 for black and 1 for white; `a` and `b` stay roughly within ±0.4.
pub fn srgb_to_oklab(rgb: [u8; 3]) -> [f32; 3] {
    let table = linear_table();
    let [r, g, b] = rgb.map(|c| table[usize::from(c)]);

    let l = 0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b;
    let m = 0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b;
    let s = 0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b;

    let (l, m, s) = (l.cbrt(), m.cbrt(), s.cbrt());

    [
        0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s,
        1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s,
        0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_close(actual: [f32; 3], expected: [f32; 3]) {
        for (a, e) in actual.iter().zip(expected) {
            assert!((a - e).abs() < 1e-3, "{actual:?} != {expected:?}");
        }
    }

    #[test]
    fn reference_values() {
        assert_close(srgb_to_oklab([0, 0, 0]), [0.0, 0.0, 0.0]);
        assert_close(srgb_to_oklab([255, 255, 255]), [1.0, 0.0, 0.0]);
        assert_close(
            srgb_to_oklab([255, 0, 0]),
            [0.627_955, 0.224_863, 0.125_846],
        );
        assert_close(
            srgb_to_oklab([0, 255, 0]),
            [0.866_440, -0.233_888, 0.179_498],
        );
        assert_close(
            srgb_to_oklab([0, 0, 255]),
            [0.452_014, -0.032_457, -0.311_528],
        );
    }
}
