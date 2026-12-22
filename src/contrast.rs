//! Contraste dual nativo WCAG 2.1 (ratio) y APCA (Lc) sin dependencias.
//! Mismas fórmulas que usa la suite E2E de accesibilidad de Behemoth.

pub type Rgb = (u8, u8, u8);

/// Parsea `#rgb`, `#rrggbb` o `#rrggbbaa` (ignora alfa).
pub fn parse_hex(hex: &str) -> Option<Rgb> {
    let s = hex.trim().trim_start_matches('#');
    let expand = |c: u8| -> u8 { c * 17 };
    match s.len() {
        3 => {
            let r = u8::from_str_radix(&s[0..1], 16).ok()?;
            let g = u8::from_str_radix(&s[1..2], 16).ok()?;
            let b = u8::from_str_radix(&s[2..3], 16).ok()?;
            Some((expand(r), expand(g), expand(b)))
        }
        6 | 8 => {
            let r = u8::from_str_radix(&s[0..2], 16).ok()?;
            let g = u8::from_str_radix(&s[2..4], 16).ok()?;
            let b = u8::from_str_radix(&s[4..6], 16).ok()?;
            Some((r, g, b))
        }
        _ => None,
    }
}

/// Parsea `rgb(r, g, b)` o `rgba(r, g, b, a)`.
pub fn parse_rgb_function(text: &str) -> Option<Rgb> {
    let inner = text.trim().strip_prefix("rgb")?.trim_start_matches('a').trim();
    let inner = inner.strip_prefix('(')?.strip_suffix(')')?;
    let nums: Vec<u8> = inner
        .split(',')
        .take(3)
        .filter_map(|p| p.trim().parse::<f64>().ok().map(|v| v.clamp(0.0, 255.0).round() as u8))
        .collect();
    if nums.len() == 3 {
        Some((nums[0], nums[1], nums[2]))
    } else {
        None
    }
}

pub fn parse_color(text: &str) -> Option<Rgb> {
    if text.trim_start().starts_with('#') {
        parse_hex(text)
    } else if text.trim_start().starts_with("rgb") {
        parse_rgb_function(text)
    } else {
        None
    }
}

fn srgb_linear(channel: u8) -> f64 {
    let s = channel as f64 / 255.0;
    if s <= 0.03928 {
        s / 12.92
    } else {
        ((s + 0.055) / 1.055).powf(2.4)
    }
}

pub fn relative_luminance(rgb: Rgb) -> f64 {
    0.2126 * srgb_linear(rgb.0) + 0.7152 * srgb_linear(rgb.1) + 0.0722 * srgb_linear(rgb.2)
}

/// Ratio WCAG 2.1 (1.0 a 21.0).
pub fn wcag_ratio(fg: Rgb, bg: Rgb) -> f64 {
    let l1 = relative_luminance(fg);
    let l2 = relative_luminance(bg);
    let lighter = l1.max(l2);
    let darker = l1.min(l2);
    (lighter + 0.05) / (darker + 0.05)
}

/// APCA |Lc| según la fórmula usada por la suite E2E de Behemoth.
pub fn apca_abs(fg: Rgb, bg: Rgb) -> f64 {
    let y_of = |c: Rgb| -> f64 {
        let mut y = (c.0 as f64 / 255.0).powf(2.4) * 0.2126729
            + (c.1 as f64 / 255.0).powf(2.4) * 0.7151522
            + (c.2 as f64 / 255.0).powf(2.4) * 0.072175;
        if y < 0.022 {
            y += (0.022 - y).powf(1.414);
        }
        y
    };
    let y_t = y_of(fg);
    let y_b = y_of(bg);
    let sapc = if y_b > y_t {
        (y_b.powf(0.56) - y_t.powf(0.57)) * 1.14
    } else {
        (y_b.powf(0.65) - y_t.powf(0.62)) * 1.14
    };
    let out = if y_b > y_t {
        if sapc < 0.1 {
            0.0
        } else {
            sapc - 0.027
        }
    } else if sapc > -0.1 {
        0.0
    } else {
        sapc + 0.027
    };
    (out * 100.0).abs()
}

/// Comprueba el umbral dual: WCAG AA >= 4.5 y APCA |Lc| >= 60.
pub fn passes_dual_contrast(fg: Rgb, bg: Rgb) -> bool {
    wcag_ratio(fg, bg) >= 4.5 && apca_abs(fg, bg) >= 60.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parseo_de_colores() {
        assert_eq!(parse_hex("#fff"), Some((255, 255, 255)));
        assert_eq!(parse_hex("#141414"), Some((20, 20, 20)));
        assert_eq!(parse_hex("#112233cc"), Some((0x11, 0x22, 0x33)));
        assert_eq!(parse_rgb_function("rgba(20, 30, 40, 0.5)"), Some((20, 30, 40)));
        assert_eq!(parse_color("rgb(255, 0, 0)"), Some((255, 0, 0)));
        assert_eq!(parse_color("inexistente"), None);
        assert_eq!(parse_hex("#12"), None);
    }

    #[test]
    fn wcag_blanco_sobre_negro_es_21() {
        let ratio = wcag_ratio((0, 0, 0), (255, 255, 255));
        assert!((ratio - 21.0).abs() < 0.01, "{}", ratio);
        assert_eq!(wcag_ratio((255, 255, 255), (255, 255, 255)), 1.0);
        // Gris #777 sobre blanco ronda 4.48 (justo por debajo de AA).
        let gray = wcag_ratio((0x77, 0x77, 0x77), (255, 255, 255));
        assert!(gray > 4.4 && gray < 4.5, "{}", gray);
        assert!(!passes_dual_contrast((0x77, 0x77, 0x77), (255, 255, 255)));
    }

    #[test]
    fn apca_blanco_negro_supera_100_y_texto_claro_es_legible() {
        let lc = apca_abs((0, 0, 0), (255, 255, 255));
        assert!(lc > 100.0, "{}", lc);
        let lc2 = apca_abs((255, 255, 255), (0, 0, 0));
        assert!(lc2 > 100.0, "{}", lc2);
        assert!(passes_dual_contrast((255, 255, 255), (0, 0, 0)));
        assert!(passes_dual_contrast((10, 10, 10), (250, 250, 250)));
        // Mismo color: sin contraste
        assert_eq!(apca_abs((120, 120, 120), (120, 120, 120)), 0.0);
    }
}
