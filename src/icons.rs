//! Procedurally drawn icons. No Microsoft artwork is used anywhere in VMP;
//! every glyph is built from lines, arcs and polygons at paint time.

use egui::{Color32, FontId, Painter, Pos2, Rect, Shape, Stroke, Vec2, pos2, vec2};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Play,
    Pause,
    Stop,
    Next,
    Previous,
    Shuffle,
    Repeat,
    RepeatOne,
    Volume,
    VolumeLow,
    VolumeMute,
    Search,
    Gear,
    Plus,
    Minus,
    ChevronLeft,
    ChevronRight,
    ChevronDown,
    ChevronUp,
    Close,
    Minimize,
    Maximize,
    Restore,
    MusicNote,
    Film,
    Disc,
    Broadcast,
    Sync,
    List,
    Grid,
    Folder,
    Star,
    StarFilled,
    Trash,
    Pencil,
    Info,
    Fullscreen,
    ExitFullscreen,
    ArrowLeft,
    ArrowRight,
    Library,
    Sort,
    Check,
    Link,
    Download,
    Equalizer,
    Playlist,
    Person,
    Tag,
    Clock,
    External,
    Cast,
    PlayCircle,
    Heart,
    Home,
}

fn line(painter: &Painter, points: &[Pos2], stroke: Stroke) {
    if points.len() >= 2 {
        painter.add(Shape::line(points.to_vec(), stroke));
    }
}

fn poly(painter: &Painter, points: &[Pos2], color: Color32) {
    painter.add(Shape::convex_polygon(
        points.to_vec(),
        color,
        Stroke::NONE,
    ));
}

fn arrow_head(painter: &Painter, tip: Pos2, dir: Vec2, size: f32, stroke: Stroke) {
    let dir = dir.normalized();
    let normal = vec2(-dir.y, dir.x);
    let back = tip - dir * size;
    line(
        painter,
        &[back + normal * size * 0.62, tip, back - normal * size * 0.62],
        stroke,
    );
}

fn arc_points(center: Pos2, radius: f32, start: f32, end: f32, segments: usize) -> Vec<Pos2> {
    let mut points = Vec::with_capacity(segments + 1);
    for i in 0..=segments {
        let t = i as f32 / segments as f32;
        let angle = start + (end - start) * t;
        points.push(pos2(
            center.x + radius * angle.cos(),
            center.y + radius * angle.sin(),
        ));
    }
    points
}

/// Paints `icon` inside `rect` using `color`. `stroke` is the line width in
/// points; pass something like 1.5 for 16 px icons and 2.0 for 24 px icons.
pub fn paint(painter: &Painter, rect: Rect, icon: Icon, color: Color32, stroke: f32) {
    let side = rect.width().min(rect.height());
    if side <= 1.0 {
        return;
    }
    let r = Rect::from_center_size(rect.center(), vec2(side, side)).shrink(side * 0.1);
    let p = |x: f32, y: f32| pos2(r.left() + r.width() * x, r.top() + r.height() * y);
    let s = Stroke::new(stroke.max(1.0), color);
    let thin = Stroke::new((stroke * 0.8).max(1.0), color);

    match icon {
        Icon::Play => {
            poly(painter, &[p(0.30, 0.18), p(0.30, 0.82), p(0.82, 0.50)], color);
        }
        Icon::Pause => {
            let w = r.width() * 0.13;
            painter.rect_filled(
                Rect::from_min_max(p(0.30, 0.20), pos2(p(0.30, 0.20).x + w, p(0.30, 0.80).y)),
                1,
                color,
            );
            painter.rect_filled(
                Rect::from_min_max(p(0.57, 0.20), pos2(p(0.57, 0.20).x + w, p(0.57, 0.80).y)),
                1,
                color,
            );
        }
        Icon::Stop => {
            painter.rect_filled(Rect::from_min_max(p(0.26, 0.26), p(0.74, 0.74)), 2, color);
        }
        Icon::Next => {
            poly(painter, &[p(0.20, 0.20), p(0.20, 0.80), p(0.66, 0.50)], color);
            painter.rect_filled(
                Rect::from_min_max(p(0.70, 0.20), pos2(p(0.70, 0.20).x + r.width() * 0.11, p(0.70, 0.80).y)),
                1,
                color,
            );
        }
        Icon::Previous => {
            poly(painter, &[p(0.80, 0.20), p(0.80, 0.80), p(0.34, 0.50)], color);
            painter.rect_filled(
                Rect::from_min_max(p(0.19, 0.20), pos2(p(0.19, 0.20).x + r.width() * 0.11, p(0.19, 0.80).y)),
                1,
                color,
            );
        }
        Icon::Shuffle => {
            line(painter, &[p(0.12, 0.28), p(0.36, 0.28), p(0.64, 0.72), p(0.80, 0.72)], s);
            line(painter, &[p(0.12, 0.72), p(0.36, 0.72), p(0.64, 0.28), p(0.80, 0.28)], s);
            arrow_head(painter, p(0.86, 0.72), vec2(1.0, 0.0), r.width() * 0.12, s);
            arrow_head(painter, p(0.86, 0.28), vec2(1.0, 0.0), r.width() * 0.12, s);
        }
        Icon::Repeat | Icon::RepeatOne => {
            let top = arc_points(p(0.5, 0.5), r.width() * 0.31, -2.55, -0.55, 18);
            let bottom = arc_points(p(0.5, 0.5), r.width() * 0.31, 0.55, 2.55, 18);
            line(painter, &top, s);
            line(painter, &bottom, s);
            arrow_head(painter, top.last().copied().unwrap_or(p(0.8, 0.3)), vec2(0.7, 0.7), r.width() * 0.11, s);
            arrow_head(
                painter,
                bottom.last().copied().unwrap_or(p(0.2, 0.7)),
                vec2(-0.7, -0.7),
                r.width() * 0.11,
                s,
            );
            if icon == Icon::RepeatOne {
                painter.text(
                    p(0.5, 0.5),
                    egui::Align2::CENTER_CENTER,
                    "1",
                    FontId::proportional(r.width() * 0.34),
                    color,
                );
            }
        }
        Icon::Volume | Icon::VolumeLow | Icon::VolumeMute => {
            let speaker = [
                p(0.10, 0.40),
                p(0.28, 0.40),
                p(0.46, 0.22),
                p(0.46, 0.78),
                p(0.28, 0.60),
                p(0.10, 0.60),
            ];
            poly(painter, &speaker, color);
            if icon == Icon::VolumeMute {
                line(painter, &[p(0.58, 0.38), p(0.82, 0.62)], s);
                line(painter, &[p(0.82, 0.38), p(0.58, 0.62)], s);
            } else {
                line(
                    painter,
                    &arc_points(p(0.48, 0.50), r.width() * 0.22, -0.75, 0.75, 10),
                    thin,
                );
                if icon == Icon::Volume {
                    line(
                        painter,
                        &arc_points(p(0.48, 0.50), r.width() * 0.38, -0.75, 0.75, 14),
                        thin,
                    );
                }
            }
        }
        Icon::Search => {
            painter.circle_stroke(p(0.42, 0.42), r.width() * 0.25, s);
            line(painter, &[p(0.62, 0.62), p(0.84, 0.84)], s);
        }
        Icon::Gear => {
            painter.circle_stroke(p(0.5, 0.5), r.width() * 0.20, s);
            for i in 0..8 {
                let a = i as f32 * std::f32::consts::TAU / 8.0;
                let inner = p(0.5, 0.5) + vec2(a.cos(), a.sin()) * r.width() * 0.29;
                let outer = p(0.5, 0.5) + vec2(a.cos(), a.sin()) * r.width() * 0.43;
                line(painter, &[inner, outer], s);
            }
        }
        Icon::Plus => {
            line(painter, &[p(0.5, 0.18), p(0.5, 0.82)], s);
            line(painter, &[p(0.18, 0.5), p(0.82, 0.5)], s);
        }
        Icon::Minus => {
            line(painter, &[p(0.18, 0.5), p(0.82, 0.5)], s);
        }
        Icon::ChevronLeft => {
            line(painter, &[p(0.62, 0.20), p(0.34, 0.50), p(0.62, 0.80)], s);
        }
        Icon::ChevronRight => {
            line(painter, &[p(0.38, 0.20), p(0.66, 0.50), p(0.38, 0.80)], s);
        }
        Icon::ChevronDown => {
            line(painter, &[p(0.20, 0.38), p(0.50, 0.66), p(0.80, 0.38)], s);
        }
        Icon::ChevronUp => {
            line(painter, &[p(0.20, 0.62), p(0.50, 0.34), p(0.80, 0.62)], s);
        }
        Icon::Close => {
            line(painter, &[p(0.26, 0.26), p(0.74, 0.74)], s);
            line(painter, &[p(0.74, 0.26), p(0.26, 0.74)], s);
        }
        Icon::Minimize => {
            line(painter, &[p(0.24, 0.58), p(0.76, 0.58)], s);
        }
        Icon::Maximize => {
            painter.rect_stroke(
                Rect::from_min_max(p(0.24, 0.24), p(0.76, 0.76)),
                1,
                s,
                egui::StrokeKind::Inside,
            );
        }
        Icon::Restore => {
            painter.rect_stroke(
                Rect::from_min_max(p(0.18, 0.30), p(0.64, 0.76)),
                1,
                s,
                egui::StrokeKind::Inside,
            );
            line(painter, &[p(0.34, 0.30), p(0.34, 0.18), p(0.82, 0.18), p(0.82, 0.62), p(0.64, 0.62)], s);
        }
        Icon::MusicNote => {
            let head = p(0.34, 0.72);
            painter.circle_filled(head, r.width() * 0.14, color);
            line(painter, &[p(0.46, 0.70), p(0.46, 0.20)], s);
            line(painter, &[p(0.46, 0.20), p(0.78, 0.30), p(0.78, 0.48)], s);
            painter.circle_filled(p(0.68, 0.55), r.width() * 0.11, color);
        }
        Icon::Film => {
            painter.rect_stroke(
                Rect::from_min_max(p(0.12, 0.22), p(0.88, 0.78)),
                2,
                s,
                egui::StrokeKind::Inside,
            );
            for i in 0..4 {
                let x = 0.18 + i as f32 * 0.18;
                painter.rect_filled(
                    Rect::from_min_max(p(x, 0.27), p(x + 0.07, 0.35)),
                    1,
                    color,
                );
                painter.rect_filled(
                    Rect::from_min_max(p(x, 0.65), p(x + 0.07, 0.73)),
                    1,
                    color,
                );
            }
            line(painter, &[p(0.32, 0.42), p(0.32, 0.58)], thin);
            line(painter, &[p(0.62, 0.42), p(0.62, 0.58)], thin);
        }
        Icon::Disc => {
            painter.circle_stroke(p(0.5, 0.5), r.width() * 0.40, s);
            painter.circle_stroke(p(0.5, 0.5), r.width() * 0.13, thin);
            line(painter, &arc_points(p(0.5, 0.5), r.width() * 0.28, 3.5, 4.9, 8), thin);
        }
        Icon::Broadcast | Icon::Cast => {
            painter.circle_filled(p(0.28, 0.72), r.width() * 0.07, color);
            for (i, radius) in [0.20_f32, 0.34, 0.48].iter().enumerate() {
                let pts = arc_points(p(0.28, 0.72), r.width() * radius, -1.45, 0.0, 10 + i * 2);
                line(painter, &pts, s);
            }
            if icon == Icon::Cast {
                line(painter, &[p(0.58, 0.28), p(0.84, 0.28), p(0.84, 0.78), p(0.58, 0.78)], thin);
            }
        }
        Icon::Sync => {
            let top = arc_points(p(0.5, 0.5), r.width() * 0.30, -2.9, -0.25, 18);
            let bottom = arc_points(p(0.5, 0.5), r.width() * 0.30, 0.25, 2.9, 18);
            line(painter, &top, s);
            line(painter, &bottom, s);
            arrow_head(painter, top.last().copied().unwrap_or(p(0.8, 0.4)), vec2(1.0, -0.4), r.width() * 0.11, s);
            arrow_head(painter, bottom.last().copied().unwrap_or(p(0.2, 0.6)), vec2(-1.0, 0.4), r.width() * 0.11, s);
        }
        Icon::List => {
            for i in 0..3 {
                let y = 0.28 + i as f32 * 0.22;
                painter.circle_filled(p(0.20, y), r.width() * 0.035, color);
                line(painter, &[p(0.34, y), p(0.82, y)], thin);
            }
        }
        Icon::Grid => {
            for x in [0.18_f32, 0.56] {
                for y in [0.18_f32, 0.56] {
                    painter.rect_filled(
                        Rect::from_min_max(p(x, y), p(x + 0.26, y + 0.26)),
                        2,
                        color,
                    );
                }
            }
        }
        Icon::Folder => {
            let pts = [
                p(0.12, 0.30),
                p(0.40, 0.30),
                p(0.48, 0.40),
                p(0.88, 0.40),
                p(0.88, 0.78),
                p(0.12, 0.78),
            ];
            poly(painter, &pts, color);
        }
        Icon::Star | Icon::StarFilled => {
            let mut points = Vec::with_capacity(10);
            for i in 0..10 {
                let angle = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::PI / 5.0;
                let radius = if i % 2 == 0 { 0.42 } else { 0.18 };
                points.push(p(0.5, 0.5) + vec2(angle.cos(), angle.sin()) * r.width() * radius);
            }
            if icon == Icon::StarFilled {
                poly(painter, &points, color);
            } else {
                let mut closed = points.clone();
                closed.push(points[0]);
                line(painter, &closed, Stroke::new(stroke * 0.85, color));
            }
        }
        Icon::Trash => {
            line(painter, &[p(0.18, 0.28), p(0.82, 0.28)], s);
            line(painter, &[p(0.38, 0.28), p(0.40, 0.18), p(0.60, 0.18), p(0.62, 0.28)], thin);
            let pts = [p(0.26, 0.32), p(0.32, 0.84), p(0.68, 0.84), p(0.74, 0.32)];
            line(painter, &pts, s);
            line(painter, &[p(0.42, 0.42), p(0.44, 0.74)], thin);
            line(painter, &[p(0.58, 0.42), p(0.56, 0.74)], thin);
        }
        Icon::Pencil => {
            let pts = [p(0.22, 0.78), p(0.28, 0.58), p(0.64, 0.22), p(0.80, 0.38), p(0.44, 0.74)];
            let mut closed = pts.to_vec();
            closed.push(pts[0]);
            line(painter, &closed, s);
            line(painter, &[p(0.58, 0.28), p(0.74, 0.44)], thin);
        }
        Icon::Info => {
            painter.circle_stroke(p(0.5, 0.5), r.width() * 0.38, s);
            line(painter, &[p(0.5, 0.44), p(0.5, 0.70)], s);
            painter.circle_filled(p(0.5, 0.30), r.width() * 0.045, color);
        }
        Icon::Fullscreen => {
            line(painter, &[p(0.16, 0.36), p(0.16, 0.16), p(0.36, 0.16)], s);
            line(painter, &[p(0.64, 0.16), p(0.84, 0.16), p(0.84, 0.36)], s);
            line(painter, &[p(0.84, 0.64), p(0.84, 0.84), p(0.64, 0.84)], s);
            line(painter, &[p(0.36, 0.84), p(0.16, 0.84), p(0.16, 0.64)], s);
        }
        Icon::ExitFullscreen => {
            line(painter, &[p(0.34, 0.16), p(0.34, 0.34), p(0.16, 0.34)], s);
            line(painter, &[p(0.66, 0.16), p(0.66, 0.34), p(0.84, 0.34)], s);
            line(painter, &[p(0.84, 0.66), p(0.66, 0.66), p(0.66, 0.84)], s);
            line(painter, &[p(0.16, 0.66), p(0.34, 0.66), p(0.34, 0.84)], s);
        }
        Icon::ArrowLeft => {
            line(painter, &[p(0.78, 0.5), p(0.20, 0.5)], s);
            line(painter, &[p(0.44, 0.26), p(0.20, 0.5), p(0.44, 0.74)], s);
        }
        Icon::ArrowRight => {
            line(painter, &[p(0.22, 0.5), p(0.80, 0.5)], s);
            line(painter, &[p(0.56, 0.26), p(0.80, 0.5), p(0.56, 0.74)], s);
        }
        Icon::Library => {
            painter.rect_filled(Rect::from_min_max(p(0.14, 0.22), p(0.28, 0.80)), 1, color);
            painter.rect_filled(Rect::from_min_max(p(0.34, 0.16), p(0.48, 0.80)), 1, color);
            let pts = [p(0.56, 0.22), p(0.76, 0.18), p(0.84, 0.76), p(0.64, 0.80)];
            poly(painter, &pts, color);
        }
        Icon::Sort => {
            line(painter, &[p(0.36, 0.18), p(0.36, 0.82)], s);
            line(painter, &[p(0.22, 0.34), p(0.36, 0.18), p(0.50, 0.34)], s);
            line(painter, &[p(0.66, 0.82), p(0.66, 0.18)], s);
            line(painter, &[p(0.52, 0.66), p(0.66, 0.82), p(0.80, 0.66)], s);
        }
        Icon::Check => {
            line(painter, &[p(0.18, 0.52), p(0.40, 0.74), p(0.82, 0.26)], s);
        }
        Icon::Link => {
            line(painter, &arc_points(p(0.34, 0.5), r.width() * 0.20, -1.0, 1.0, 12), s);
            line(painter, &arc_points(p(0.66, 0.5), r.width() * 0.20, 2.14, 4.14, 12), s);
            line(painter, &[p(0.42, 0.36), p(0.58, 0.36)], thin);
            line(painter, &[p(0.42, 0.64), p(0.58, 0.64)], thin);
        }
        Icon::Download => {
            line(painter, &[p(0.5, 0.16), p(0.5, 0.62)], s);
            line(painter, &[p(0.30, 0.44), p(0.5, 0.64), p(0.70, 0.44)], s);
            line(painter, &[p(0.20, 0.78), p(0.80, 0.78)], s);
        }
        Icon::Equalizer => {
            for (i, h) in [0.26_f32, 0.44, 0.34, 0.54].iter().enumerate() {
                let x = 0.22 + i as f32 * 0.19;
                let base = 0.80;
                painter.rect_filled(
                    Rect::from_min_max(p(x, base - h), p(x + 0.09, base)),
                    2,
                    color,
                );
            }
        }
        Icon::Playlist => {
            for i in 0..3 {
                let y = 0.28 + i as f32 * 0.20;
                line(painter, &[p(0.16, y), p(0.62, y)], thin);
            }
            poly(painter, &[p(0.66, 0.58), p(0.66, 0.88), p(0.88, 0.73)], color);
        }
        Icon::Person => {
            painter.circle_stroke(p(0.5, 0.34), r.width() * 0.17, s);
            line(painter, &arc_points(p(0.5, 0.86), r.width() * 0.28, 3.34, 6.08, 14), s);
        }
        Icon::Tag => {
            let pts = [p(0.14, 0.36), p(0.36, 0.14), p(0.84, 0.14), p(0.84, 0.62), p(0.62, 0.84), p(0.14, 0.36)];
            let mut closed = pts.to_vec();
            closed.push(pts[0]);
            line(painter, &closed, s);
            painter.circle_filled(p(0.66, 0.32), r.width() * 0.055, color);
        }
        Icon::Clock => {
            painter.circle_stroke(p(0.5, 0.5), r.width() * 0.38, s);
            line(painter, &[p(0.5, 0.28), p(0.5, 0.52), p(0.66, 0.62)], s);
        }
        Icon::External => {
            painter.rect_stroke(
                Rect::from_min_max(p(0.16, 0.30), p(0.70, 0.84)),
                2,
                s,
                egui::StrokeKind::Inside,
            );
            line(painter, &[p(0.46, 0.54), p(0.84, 0.16)], s);
            line(painter, &[p(0.62, 0.16), p(0.84, 0.16), p(0.84, 0.38)], s);
        }
        Icon::PlayCircle => {
            painter.circle_stroke(p(0.5, 0.5), r.width() * 0.39, s);
            poly(painter, &[p(0.42, 0.34), p(0.42, 0.66), p(0.68, 0.50)], color);
        }
        Icon::Heart => {
            let pts = [
                p(0.5, 0.80),
                p(0.18, 0.48),
                p(0.18, 0.30),
                p(0.30, 0.18),
                p(0.44, 0.22),
                p(0.50, 0.34),
                p(0.56, 0.22),
                p(0.70, 0.18),
                p(0.82, 0.30),
                p(0.82, 0.48),
            ];
            let mut closed = pts.to_vec();
            closed.push(pts[0]);
            line(painter, &closed, s);
        }
        Icon::Home => {
            line(painter, &[p(0.14, 0.48), p(0.5, 0.16), p(0.86, 0.48)], s);
            line(painter, &[p(0.24, 0.44), p(0.24, 0.84), p(0.76, 0.84), p(0.76, 0.44)], s);
            line(painter, &[p(0.42, 0.84), p(0.42, 0.60), p(0.58, 0.60), p(0.58, 0.84)], thin);
        }
    }
}

/// Generates the application/window icon at 64×64.
pub fn app_icon() -> egui::IconData {
    let size = 64usize;
    let mut rgba = vec![0u8; size * size * 4];
    for y in 0..size {
        for x in 0..size {
            let i = (y * size + x) * 4;
            let t = y as f32 / (size - 1) as f32;
            let top = (0x2E, 0x9B, 0xE8);
            let bottom = (0x0E, 0x4F, 0x92);
            let r = (top.0 as f32 + (bottom.0 as f32 - top.0 as f32) * t) as u8;
            let g = (top.1 as f32 + (bottom.1 as f32 - top.1 as f32) * t) as u8;
            let b = (top.2 as f32 + (bottom.2 as f32 - top.2 as f32) * t) as u8;
            // Rounded square mask.
            let cx = x as f32 - 31.5;
            let cy = y as f32 - 31.5;
            let half = 28.0;
            let radius = 9.0;
            let dx = (cx.abs() - (half - radius)).max(0.0);
            let dy = (cy.abs() - (half - radius)).max(0.0);
            let inside = dx * dx + dy * dy <= radius * radius;
            let alpha = if inside { 255 } else { 0 };
            rgba[i] = r;
            rgba[i + 1] = g;
            rgba[i + 2] = b;
            rgba[i + 3] = alpha;
        }
    }
    // White play triangle.
    let a = (25.0_f32, 18.0_f32);
    let b = (25.0, 46.0);
    let c = (48.0, 32.0);
    for y in 0..size {
        for x in 0..size {
            let px = x as f32 + 0.5;
            let py = y as f32 + 0.5;
            let area = |p1: (f32, f32), p2: (f32, f32), p3: (f32, f32)| {
                (p1.0 - p3.0) * (py - p3.1) - (p2.0 - p3.0) * (px - p3.1)
            };
            let d1 = area(a, b, (px, py));
            let d2 = area(b, c, (px, py));
            let d3 = area(c, a, (px, py));
            let neg = d1 < 0.0 || d2 < 0.0 || d3 < 0.0;
            let pos = d1 > 0.0 || d2 > 0.0 || d3 > 0.0;
            if !(neg && pos) {
                let i = (y * size + x) * 4;
                rgba[i] = 255;
                rgba[i + 1] = 255;
                rgba[i + 2] = 255;
                rgba[i + 3] = 255;
            }
        }
    }
    egui::IconData {
        rgba,
        width: size as u32,
        height: size as u32,
    }
}
