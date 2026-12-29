use crate::metrics::Reading;
use crate::win::*;
use std::ptr::null_mut;

const HOT_PERCENT: u32 = 90;

// Layout in 96-dpi pixels
const WIDTH: i32 = 206;
const FONT_SIZE: i32 = 12;
const PADDING: i32 = 6;
const COLUMNS: [i32; 5] = [0, 38, 80, 109, 156];

#[derive(Clone, Copy, PartialEq)]
enum Ink {
    Text,
    Label,
    Hot,
}

#[derive(PartialEq)]
struct Cell {
    row: i32,
    column: usize,
    /// Column where the next cell of the row starts.
    until: Option<usize>,
    text: String,
    ink: Ink,
}

/// An off-screen image of the strip that is redrawn only when its text changes.
pub struct Canvas {
    dc: Handle,
    bitmap: Handle,
    font: Handle,
    bits: *mut u32,
    scale: f32,
    pub size: Pair,
    cells: Vec<Cell>,
}

impl Canvas {
    pub fn new(scale: f32, height: i32) -> Self {
        let size = Pair { x: width(scale), y: height };
        let header = BitmapHeader {
            size: size_of::<BitmapHeader>() as u32,
            width: size.x,
            height: -size.y, // top-down
            planes: 1,
            bits: 32,
            rest: [0; 6],
        };
        const GRAYSCALE_ANTIALIASED: u32 = 4;
        const TRANSPARENT: i32 = 1;
        let mut bits = null_mut();
        unsafe {
            let dc = CreateCompatibleDC(0);
            let bitmap = CreateDIBSection(dc, &header, 0, &mut bits, 0, 0);
            let font = CreateFontW(
                -scaled(FONT_SIZE, scale), 0, 0, 0, 400, 0, 0, 0, 1, 0, 0,
                GRAYSCALE_ANTIALIASED, 0, wide("Segoe UI").as_ptr(),
            );
            SelectObject(dc, bitmap);
            SelectObject(dc, font);
            SetBkMode(dc, TRANSPARENT);
            SetTextColor(dc, 0xFF_FFFF);
            Canvas { dc, bitmap, font, bits, scale, size, cells: Vec::new() }
        }
    }

    pub fn fits(&self, scale: f32, height: i32) -> bool {
        self.size == Pair { x: width(scale), y: height }
    }

    pub fn invalidate(&mut self) {
        self.cells.clear();
    }

    /// Returns whether the image changed.
    pub fn draw(&mut self, reading: &Reading, light: bool) -> bool {
        let cells = layout(reading);
        if cells == self.cells {
            return false;
        }
        self.cells = cells;

        let pixels = unsafe { std::slice::from_raw_parts_mut(self.bits, (self.size.x * self.size.y) as usize) };
        pixels.fill(0);

        // GDI text has no alpha: draw it white on black, then use the brightness as coverage.
        for cell in &self.cells {
            let text: Vec<u16> = cell.text.encode_utf16().collect();
            let x = scaled(PADDING * i32::from(cell.column == 0) + COLUMNS[cell.column], self.scale);
            unsafe {
                let mut extent = Pair::default();
                GetTextExtentPoint32W(self.dc, text.as_ptr(), text.len() as i32, &mut extent);
                let y = (self.size.y - 2 * extent.y) / 2 + cell.row * extent.y;
                TextOutW(self.dc, x, y, text.as_ptr(), text.len() as i32);
            }
        }
        unsafe { GdiFlush() };

        let half = self.size.y / 2;
        for cell in &self.cells {
            let color = color(cell.ink, light);
            let left = scaled(COLUMNS[cell.column], self.scale) as usize;
            let right = cell.until.map_or(self.size.x, |c| scaled(COLUMNS[c], self.scale)) as usize;
            let rows = if cell.row == 0 { 0..half } else { half..self.size.y };
            for y in rows {
                let start = (y * self.size.x) as usize;
                for pixel in &mut pixels[start + left..start + right] {
                    *pixel = tint(color, *pixel & 0xFF);
                }
            }
        }
        true
    }

    pub fn present(&self, window: Handle, position: Pair) {
        const ULW_ALPHA: u32 = 2;
        const AC_SRC_ALPHA: u8 = 1;
        let blend = Blend { op: 0, flags: 0, alpha: 255, format: AC_SRC_ALPHA };
        unsafe {
            UpdateLayeredWindow(window, 0, &position, &self.size, self.dc, &Pair::default(), 0, &blend, ULW_ALPHA)
        };
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            DeleteDC(self.dc);
            DeleteObject(self.bitmap);
            DeleteObject(self.font);
        }
    }
}

fn layout(reading: &Reading) -> Vec<Cell> {
    let label = |row, column, text: &str| Cell { row, column, until: Some(column + 1), text: text.into(), ink: Ink::Label };
    let percent = |row, column, until, value: u32| Cell {
        row,
        column,
        until,
        text: format!("{value}%"),
        ink: if value >= HOT_PERCENT { Ink::Hot } else { Ink::Text },
    };
    vec![
        label(0, 0, "CPU"),
        percent(0, 1, Some(2), reading.cpu),
        label(0, 2, "DSK"),
        percent(0, 3, None, reading.disk),
        label(1, 0, "MEM"),
        percent(1, 1, Some(2), reading.memory),
        label(1, 2, "NET"),
        Cell { row: 1, column: 3, until: Some(4), text: format!("↓{}", rate(reading.down)), ink: Ink::Text },
        Cell { row: 1, column: 4, until: None, text: format!("↑{}", rate(reading.up)), ink: Ink::Text },
    ]
}

fn color(ink: Ink, light: bool) -> [u32; 3] {
    match (ink, light) {
        (Ink::Text, true) => [26, 26, 26],
        (Ink::Text, false) => [255, 255, 255],
        (Ink::Label, true) => [95, 95, 95],
        (Ink::Label, false) => [180, 180, 180],
        (Ink::Hot, true) => [196, 43, 28],
        (Ink::Hot, false) => [255, 120, 120],
    }
}

/// Premultiplied ARGB. Never fully transparent, so the gaps between letters still take clicks.
fn tint([r, g, b]: [u32; 3], coverage: u32) -> u32 {
    let part = |c: u32| c * coverage / 255;
    coverage.max(1) << 24 | part(r) << 16 | part(g) << 8 | part(b)
}

fn width(scale: f32) -> i32 {
    scaled(WIDTH, scale)
}

fn scaled(pixels: i32, scale: f32) -> i32 {
    (pixels as f32 * scale).round() as i32
}

fn rate(bytes: f64) -> String {
    let kb = bytes / 1024.0;
    let mb = kb / 1024.0;
    if kb < 999.5 {
        format!("{kb:.0}K")
    } else if mb < 99.95 {
        format!("{mb:.1}M")
    } else if mb < 999.5 {
        format!("{mb:.0}M")
    } else {
        format!("{:.1}G", mb / 1024.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rate_stays_within_five_characters() {
        const MB: f64 = 1024.0 * 1024.0;
        for (bytes, expected) in [
            (0.0, "0K"),
            (999.0 * 1024.0, "999K"),
            (1000.0 * 1024.0, "1.0M"),
            (5.24 * MB, "5.2M"),
            (99.96 * MB, "100M"),
            (999.0 * MB, "999M"),
            (1229.0 * MB, "1.2G"),
        ] {
            assert_eq!(rate(bytes), expected);
        }
    }

    #[test]
    fn values_turn_hot_at_ninety() {
        let inks = |cpu| layout(&Reading { cpu, ..Default::default() })[1].ink;
        assert!(inks(89) == Ink::Text);
        assert!(inks(90) == Ink::Hot);
    }

    #[test]
    fn redraws_only_when_the_text_changes() {
        let mut canvas = Canvas::new(2.0, 96);
        let reading = Reading { cpu: 12, ..Default::default() };
        assert!(canvas.draw(&reading, true));
        assert!(!canvas.draw(&reading, true));
        assert!(canvas.draw(&Reading { cpu: 13, ..reading }, true));
    }

    /// Widest realistic text at every common scaling must leave a gap before the next column.
    #[test]
    fn text_fits_its_column() {
        let widest = Reading { cpu: 100, memory: 100, disk: 100, down: 88.8 * 1048576.0, up: 88.8 * 1048576.0 };
        for scale in [1.0, 1.25, 1.5, 2.0] {
            let canvas = Canvas::new(scale, (48.0 * scale) as i32);
            for cell in layout(&widest) {
                let text: Vec<u16> = cell.text.encode_utf16().collect();
                let mut extent = Pair::default();
                unsafe { GetTextExtentPoint32W(canvas.dc, text.as_ptr(), text.len() as i32, &mut extent) };
                let start = scaled(PADDING * i32::from(cell.column == 0) + COLUMNS[cell.column], scale);
                let end = cell.until.map_or(canvas.size.x, |c| scaled(COLUMNS[c], scale));
                assert!(start + extent.x < end, "{} at {scale}: {} >= {end}", cell.text, start + extent.x);
            }
        }
    }
}
