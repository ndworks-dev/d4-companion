//! Reads item tooltips from the screen: capture, OCR (Windows.Media.Ocr) and
//! locating the tooltip of the hovered item.
//!
//! Only screen pixels are read; the game process is never touched.

use anyhow::{Context, Result, anyhow};
use image::RgbaImage;
use windows::Globalization::Language;
use windows::Graphics::Imaging::{BitmapAlphaMode, BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Storage::Streams::DataWriter;
use windows::core::HSTRING;

/// Axis-aligned rectangle in screen pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub fn right(&self) -> f32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }
    fn union(&self, o: &Rect) -> Rect {
        let x = self.x.min(o.x);
        let y = self.y.min(o.y);
        Rect {
            x,
            y,
            w: self.right().max(o.right()) - x,
            h: self.bottom().max(o.bottom()) - y,
        }
    }
}

#[derive(Debug, Clone)]
pub struct OcrLine {
    pub text: String,
    pub rect: Rect,
}

/// A tooltip found on screen.
#[derive(Debug, Clone)]
pub struct Tooltip {
    pub lines: Vec<String>,
    pub rect: Rect,
    pub equipped: bool,
}

/// Captures the monitor that contains the point (or the primary monitor).
pub fn capture_screen(at: Option<(i32, i32)>) -> Result<(RgbaImage, (i32, i32))> {
    let monitors = xcap::Monitor::all().context("listing monitors")?;
    let monitor = at
        .and_then(|(x, y)| {
            monitors.iter().find(|m| {
                let (mx, my) = (m.x().unwrap_or(0), m.y().unwrap_or(0));
                let (w, h) = (
                    m.width().unwrap_or(0) as i32,
                    m.height().unwrap_or(0) as i32,
                );
                x >= mx && x < mx + w && y >= my && y < my + h
            })
        })
        .or_else(|| monitors.iter().find(|m| m.is_primary().unwrap_or(false)))
        .or(monitors.first())
        .ok_or_else(|| anyhow!("no monitor found"))?;
    let origin = (monitor.x().unwrap_or(0), monitor.y().unwrap_or(0));
    let image = monitor.capture_image().context("capturing screen")?;
    Ok((image, origin))
}

/// Current mouse position in screen pixels.
pub fn cursor_position() -> Option<(i32, i32)> {
    use windows::Win32::Foundation::POINT;
    use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;
    let mut p = POINT::default();
    unsafe { GetCursorPos(&mut p) }.ok()?;
    Some((p.x, p.y))
}

pub struct Ocr {
    engine: OcrEngine,
}

impl Ocr {
    /// English OCR engine (the game client is in English).
    pub fn new() -> Result<Self> {
        let lang = Language::CreateLanguage(&HSTRING::from("en-US"))?;
        let engine = OcrEngine::TryCreateFromLanguage(&lang).context(d4c_core::i18n::t(
            "the English (en-US) OCR language is not installed in Windows",
            "o idioma de OCR inglês (en-US) não está instalado no Windows",
        ))?;
        Ok(Self { engine })
    }

    pub fn recognize(&self, image: &RgbaImage) -> Result<Vec<OcrLine>> {
        let (w, h) = image.dimensions();
        let mut bgra = image.as_raw().clone();
        for px in bgra.as_chunks_mut::<4>().0 {
            px.swap(0, 2);
            px[3] = 255;
        }
        let writer = DataWriter::new()?;
        writer.WriteBytes(&bgra)?;
        let buffer = writer.DetachBuffer()?;
        let bitmap = SoftwareBitmap::CreateCopyWithAlphaFromBuffer(
            &buffer,
            BitmapPixelFormat::Bgra8,
            w as i32,
            h as i32,
            BitmapAlphaMode::Premultiplied,
        )?;
        let result = self.engine.RecognizeAsync(&bitmap)?.join()?;

        let mut lines = Vec::new();
        for line in result.Lines()? {
            let mut rect: Option<Rect> = None;
            for word in line.Words()? {
                let r = word.BoundingRect()?;
                let r = Rect {
                    x: r.X,
                    y: r.Y,
                    w: r.Width,
                    h: r.Height,
                };
                rect = Some(rect.map_or(r, |acc| acc.union(&r)));
            }
            if let Some(rect) = rect {
                lines.push(OcrLine {
                    text: line.Text()?.to_string(),
                    rect,
                });
            }
        }
        Ok(lines)
    }
}

/// Full pipeline on a screenshot: locate the hovered tooltip, then re-read it
/// from an enhanced crop (colored text is easy to miss on the full screen).
pub fn read_tooltip(
    ocr: &Ocr,
    screen: &RgbaImage,
    cursor: Option<(f32, f32)>,
) -> Result<Option<Tooltip>> {
    let lines = ocr.recognize(screen)?;
    find_tooltip(&lines, screen.height(), cursor)
        .map(|found| reread(ocr, screen, found))
        .transpose()
}

/// Like [`read_tooltip`], plus the "EQUIPPED" tooltips the game shows next to
/// the hovered one for comparison.
pub fn read_tooltip_and_equipped(
    ocr: &Ocr,
    screen: &RgbaImage,
    cursor: Option<(f32, f32)>,
) -> Result<Option<(Tooltip, Vec<Tooltip>)>> {
    let lines = ocr.recognize(screen)?;
    let Some(hovered) = find_tooltip(&lines, screen.height(), cursor) else {
        return Ok(None);
    };
    let equipped = if hovered.equipped {
        Vec::new()
    } else {
        all_tooltips(&lines, screen.height())
            .into_iter()
            .filter(|t| t.equipped)
            .map(|t| reread(ocr, screen, t))
            .collect::<Result<_>>()?
    };
    Ok(Some((reread(ocr, screen, hovered)?, equipped)))
}

/// Reads a located tooltip again from an enhanced crop.
fn reread(ocr: &Ocr, screen: &RgbaImage, found: Tooltip) -> Result<Tooltip> {
    let scale = screen.height() as f32 / 1080.0;
    let pad = 20.0 * scale;
    let x0 = (found.rect.x - pad).max(0.0) as u32;
    let y0 = (found.rect.y - pad).max(0.0) as u32;
    let x1 = ((found.rect.right() + pad) as u32).min(screen.width());
    let y1 = ((found.rect.bottom() + pad) as u32).min(screen.height());
    if x1 <= x0 || y1 <= y0 {
        return Ok(found);
    }
    let crop = image::imageops::crop_imm(screen, x0, y0, x1 - x0, y1 - y0).to_image();
    let enhanced = enhance_for_ocr(&crop);
    if let Ok(path) = std::env::var("D4C_SAVE_CROP") {
        let _ = enhanced.save(path);
    }
    let factor = enhanced.width() as f32 / crop.width() as f32;
    let mut crop_lines = ocr.recognize(&enhanced)?;
    for l in &mut crop_lines {
        l.rect = Rect {
            x: x0 as f32 + l.rect.x / factor,
            y: y0 as f32 + l.rect.y / factor,
            w: l.rect.w / factor,
            h: l.rect.h / factor,
        };
    }
    let rows = merge_rows(crop_lines);
    let greater: Vec<bool> = rows
        .iter()
        .map(|l| is_greater_bullet(screen, &l.rect, scale))
        .collect();
    // The crop holds a single tooltip: keep everything from the item name down.
    let start = rows
        .iter()
        .position(|l| !l.text.eq_ignore_ascii_case("equipped"))
        .unwrap_or(0);
    Ok(Tooltip {
        lines: rows[start..]
            .iter()
            .zip(&greater[start..])
            .map(|(l, &g)| {
                let text = clean_line(&l.text);
                if g {
                    format!("{GREATER_MARK}{text}")
                } else {
                    text
                }
            })
            .collect(),
        rect: found.rect,
        equipped: found.equipped,
    })
}

/// Prefix added to tooltip lines whose bullet is the greater-affix icon.
pub const GREATER_MARK: &str = "\u{2605} ";

/// Greater affixes have a warm icon (a salmon burst; an orange star in older
/// seasons) where other affixes have a gray diamond, a blue square or an
/// anvil. Looks at the bullet column and the start of the line, counting
/// salmon pixels only: values can be orange too (`+182` on upgraded affixes).
fn is_greater_bullet(screen: &RgbaImage, rect: &Rect, scale: f32) -> bool {
    let x0 = (rect.x - 30.0 * scale).max(0.0) as u32;
    // OCR sometimes takes the icon for a character, so look a little into the line too.
    let x1 = ((rect.x + 22.0 * scale) as u32).min(screen.width());
    let y0 = rect.y.max(0.0) as u32;
    let y1 = ((rect.y + rect.h) as u32).min(screen.height());
    let mut warm = 0u32;
    for y in y0..y1 {
        for x in x0..x1 {
            let [r, g, b, _] = screen.get_pixel(x, y).0;
            if is_warm(r, g, b) {
                warm += 1;
            }
        }
    }
    if std::env::var_os("D4C_DEBUG_BULLETS").is_some() {
        eprintln!("bullet x{x0}-{x1} y{y0}-{y1}: {warm} warm px");
    }
    warm as f32 >= 12.0 * scale * scale
}

/// The salmon of the burst: red well above blue, but with some blue (orange
/// value text has almost none).
fn is_warm(r: u8, g: u8, b: u8) -> bool {
    let (r, g, b) = (r as i32, g as i32, b as i32);
    r > 170 && r - b >= 45 && b >= 60 && g >= b - 10
}

/// Grayscale from the brightest channel (so blue/green/orange text becomes
/// white) and a 2x upscale, which Windows OCR reads much more reliably.
fn enhance_for_ocr(img: &RgbaImage) -> RgbaImage {
    let gray = RgbaImage::from_fn(img.width(), img.height(), |x, y| {
        let p = img.get_pixel(x, y).0;
        let v = p[0].max(p[1]).max(p[2]) as i32;
        // Stretch contrast and invert: dark text on a light background.
        let v = (255 - ((v - 50) * 2).clamp(0, 255)) as u8;
        image::Rgba([v, v, v, 255])
    });
    image::imageops::resize(
        &gray,
        img.width() * 2,
        img.height() * 2,
        image::imageops::FilterType::CatmullRom,
    )
}

/// Joins OCR lines that sit on the same row (OCR sometimes splits a row).
fn merge_rows(mut lines: Vec<OcrLine>) -> Vec<OcrLine> {
    lines.sort_by(|a, b| a.rect.y.total_cmp(&b.rect.y));
    let mut rows: Vec<Vec<OcrLine>> = Vec::new();
    for line in lines {
        let center = line.rect.y + line.rect.h / 2.0;
        match rows.last_mut() {
            Some(row)
                if row.iter().any(|l| {
                    let c = l.rect.y + l.rect.h / 2.0;
                    (c - center).abs() < l.rect.h.max(line.rect.h) * 0.5
                }) =>
            {
                row.push(line)
            }
            _ => rows.push(vec![line]),
        }
    }
    rows.into_iter()
        .map(|mut row| {
            row.sort_by(|a, b| a.rect.x.total_cmp(&b.rect.x));
            let rect = row
                .iter()
                .skip(1)
                .fold(row[0].rect, |acc, l| acc.union(&l.rect));
            let text = row
                .iter()
                .map(|l| l.text.as_str())
                .collect::<Vec<_>>()
                .join(" ");
            OcrLine { text, rect }
        })
        .collect()
}

/// Drops affix bullet icons that OCR reads as `*`, `•`, `o`...
fn clean_line(text: &str) -> String {
    let trimmed = text.trim();
    let mut rest = trimmed;
    // Up to two short junk tokens before the real text.
    for _ in 0..2 {
        let Some((first, tail)) = rest.split_once(' ') else {
            break;
        };
        let junk = first.len() <= 3
            && !first
                .chars()
                .any(|c| c.is_ascii_alphanumeric() || "+-[(".contains(c))
            || matches!(first, "o" | "O" | "0" | "•" | "*" | "·" | "®" | "e");
        let next_starts_value = tail.trim_start().starts_with(['+', '-', '[', 'x'])
            || tail
                .trim_start()
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_digit());
        if junk && next_starts_value {
            rest = tail.trim_start();
        } else {
            break;
        }
    }
    fix_leading_number(rest)
}

/// OCR confuses digits with letters in the stylized numbers: `xSO%` -> `x50%`.
fn fix_leading_number(text: &str) -> String {
    let (first, tail) = text.split_once(' ').unwrap_or((text, ""));
    let body = first.trim_start_matches(['x', '+', '-']);
    let prefix = &first[..first.len() - body.len()];
    let looks_numeric = !body.is_empty()
        && body
            .chars()
            .any(|c| c.is_ascii_digit() || "SOIl".contains(c))
        && body
            .chars()
            .all(|c| c.is_ascii_digit() || ",.%SOIl".contains(c))
        && (body.ends_with('%') || body.chars().any(|c| c.is_ascii_digit()));
    if prefix.is_empty() && !body.ends_with('%') || !looks_numeric {
        return text.to_string();
    }
    let fixed: String = body
        .chars()
        .map(|c| match c {
            'S' => '5',
            'O' => '0',
            'I' | 'l' => '1',
            c => c,
        })
        .collect();
    if tail.is_empty() {
        format!("{prefix}{fixed}")
    } else {
        format!("{prefix}{fixed} {tail}")
    }
}

/// Finds item tooltips among the OCR lines of a screenshot and returns the
/// hovered one: not the "EQUIPPED" comparison, and closest to the cursor.
pub fn find_tooltip(
    lines: &[OcrLine],
    screen_height: u32,
    cursor: Option<(f32, f32)>,
) -> Option<Tooltip> {
    let tooltips = all_tooltips(lines, screen_height);

    let distance = |t: &Tooltip| {
        cursor.map_or(0.0, |(cx, _)| {
            if cx < t.rect.x {
                t.rect.x - cx
            } else if cx > t.rect.right() {
                cx - t.rect.right()
            } else {
                0.0
            }
        })
    };
    let pick = |only_unequipped: bool| {
        tooltips
            .iter()
            .filter(|t| !only_unequipped || !t.equipped)
            .min_by(|a, b| distance(a).total_cmp(&distance(b)))
            .cloned()
    };
    pick(true).or_else(|| pick(false))
}

/// Every item tooltip among the OCR lines (one per "Item Power" line).
fn all_tooltips(lines: &[OcrLine], screen_height: u32) -> Vec<Tooltip> {
    let scale = screen_height as f32 / 1080.0;
    let mut tooltips: Vec<Tooltip> = lines
        .iter()
        .enumerate()
        .filter(|(_, l)| l.text.to_ascii_lowercase().contains("item power"))
        .map(|(i, anchor)| tooltip_around(lines, i, anchor, scale))
        .collect();
    tooltips
        .dedup_by(|a, b| (a.rect.x - b.rect.x).abs() < 10.0 && (a.rect.y - b.rect.y).abs() < 10.0);
    tooltips
}

fn tooltip_around(lines: &[OcrLine], anchor_index: usize, anchor: &OcrLine, scale: f32) -> Tooltip {
    let left = anchor.rect.x - 40.0 * scale;
    // Line starts stay within ~330px of the left edge (right-aligned footer lines);
    // comparison tooltips sit ~40px apart, so a wider column would mix them.
    let right = anchor.rect.x + 370.0 * scale;
    let mut column: Vec<&OcrLine> = lines
        .iter()
        .filter(|l| l.rect.x >= left && l.rect.x <= right)
        .collect();
    column.sort_by(|a, b| a.rect.y.total_cmp(&b.rect.y));
    let pos = column
        .iter()
        .position(|l| std::ptr::eq(*l, &lines[anchor_index]))
        .unwrap_or(0);

    // Upwards: type line and the (up to three) name lines, closely stacked.
    let mut start = pos;
    while start > 0 && pos - start < 6 {
        let gap = column[start].rect.y - column[start - 1].rect.bottom();
        if gap > 45.0 * scale {
            break;
        }
        start -= 1;
    }
    // Downwards until a large vertical gap (end of tooltip).
    let mut end = pos;
    while end + 1 < column.len() {
        let gap = column[end + 1].rect.y - column[end].rect.bottom();
        if gap > 90.0 * scale {
            break;
        }
        end += 1;
    }
    let selected = &column[start..=end];
    let rect = selected
        .iter()
        .skip(1)
        .fold(selected[0].rect, |acc, l| acc.union(&l.rect));
    let equipped = selected
        .iter()
        .take(pos - start + 1)
        .any(|l| l.text.eq_ignore_ascii_case("equipped"))
        || lines.iter().any(|l| {
            l.text.eq_ignore_ascii_case("equipped")
                && l.rect.bottom() <= rect.y + 5.0
                && rect.y - l.rect.bottom() < 60.0 * scale
                && l.rect.x >= left
                && l.rect.x <= right
        });
    Tooltip {
        lines: selected.iter().map(|l| l.text.clone()).collect(),
        rect,
        equipped,
    }
}

#[cfg(test)]
mod tests {
    use super::{clean_line, fix_leading_number};

    #[test]
    fn strips_bullet_icons() {
        assert_eq!(
            clean_line("* +196 Weapon Damage (-39)"),
            "+196 Weapon Damage (-39)"
        );
        assert_eq!(
            clean_line("o x13% Cold Damage Multiplier"),
            "x13% Cold Damage Multiplier"
        );
        assert_eq!(clean_line("Empty Socket"), "Empty Socket");
    }

    #[test]
    fn fixes_letters_in_numbers() {
        assert_eq!(
            fix_leading_number("xSO% Critical Strike Damage"),
            "x50% Critical Strike Damage"
        );
        assert_eq!(
            fix_leading_number("+I5% Movement Speed"),
            "+15% Movement Speed"
        );
        assert_eq!(fix_leading_number("Socket bonus"), "Socket bonus");
        assert_eq!(fix_leading_number("x13% Cold"), "x13% Cold");
    }
}
