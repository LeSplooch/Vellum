//! Pure-Rust anti-aliased vector SDF icon rasterizer and extensible [`IconRegistry`].
//!
//! Ships 61 universal [`CoreIcon`] glyphs on a 24×24 design grid with 2×2 supersampling,
//! plus app-extensible custom SDF closures and alpha-mask rasterizers cached directly
//! inside [`crate::TextureAtlas`].

use std::collections::HashMap;

use crate::atlas::{AtlasEntry, TextureAtlas};

/// Universal built-in vector icon set (zero application-specific branding).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CoreIcon {
    Search,
    Close,
    Check,
    ChevronLeft,
    ChevronRight,
    ChevronUp,
    ChevronDown,
    Plus,
    Minus,
    Menu,
    MoreHorizontal,
    MoreVertical,
    Settings,
    Home,
    User,
    Users,
    Bell,
    BellOff,
    Lock,
    Unlock,
    Eye,
    EyeOff,
    Copy,
    Paste,
    Trash,
    Edit,
    Send,
    Paperclip,
    Image,
    File,
    Folder,
    Download,
    Upload,
    Refresh,
    Play,
    Pause,
    Volume,
    VolumeMute,
    Mic,
    MicOff,
    Sun,
    Moon,
    Star,
    Heart,
    Info,
    Warning,
    Error,
    Help,
    Filter,
    Sort,
    Maximize,
    Minimize,
    ExternalLink,
    Pin,
    Share,
    Sparkles,
    Sliders,
    Terminal,
    Layers,
    Grid,
    List,
}

impl CoreIcon {
    /// Complete slice of every built-in [`CoreIcon`] variant.
    pub const ALL: &'static [CoreIcon] = &[
        Self::Search,
        Self::Close,
        Self::Check,
        Self::ChevronLeft,
        Self::ChevronRight,
        Self::ChevronUp,
        Self::ChevronDown,
        Self::Plus,
        Self::Minus,
        Self::Menu,
        Self::MoreHorizontal,
        Self::MoreVertical,
        Self::Settings,
        Self::Home,
        Self::User,
        Self::Users,
        Self::Bell,
        Self::BellOff,
        Self::Lock,
        Self::Unlock,
        Self::Eye,
        Self::EyeOff,
        Self::Copy,
        Self::Paste,
        Self::Trash,
        Self::Edit,
        Self::Send,
        Self::Paperclip,
        Self::Image,
        Self::File,
        Self::Folder,
        Self::Download,
        Self::Upload,
        Self::Refresh,
        Self::Play,
        Self::Pause,
        Self::Volume,
        Self::VolumeMute,
        Self::Mic,
        Self::MicOff,
        Self::Sun,
        Self::Moon,
        Self::Star,
        Self::Heart,
        Self::Info,
        Self::Warning,
        Self::Error,
        Self::Help,
        Self::Filter,
        Self::Sort,
        Self::Maximize,
        Self::Minimize,
        Self::ExternalLink,
        Self::Pin,
        Self::Share,
        Self::Sparkles,
        Self::Sliders,
        Self::Terminal,
        Self::Layers,
        Self::Grid,
        Self::List,
    ];
}

/// Identifies either a built-in [`CoreIcon`] or an application-registered custom icon.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum IconId {
    Core(CoreIcon),
    Custom(u32),
}

impl From<CoreIcon> for IconId {
    #[inline]
    fn from(icon: CoreIcon) -> Self {
        Self::Core(icon)
    }
}

/// Backing definition for an application-registered custom icon.
enum CustomIconSource {
    Sdf {
        filled: bool,
        eval: Box<dyn Fn(f32, f32) -> f32 + Send + Sync>,
    },
    AlphaMask(Box<dyn Fn(u32) -> Vec<u8> + Send + Sync>),
}

/// Extensible icon registry mapping built-in [`CoreIcon`]s and app-registered custom SDF
/// closures or alpha-mask rasterizers to cached [`TextureAtlas`] entries.
pub struct IconRegistry {
    custom: HashMap<u32, CustomIconSource>,
    by_name: HashMap<String, IconId>,
    next_custom_id: u32,
}

impl Default for IconRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl IconRegistry {
    pub fn new() -> Self {
        Self {
            custom: HashMap::new(),
            by_name: HashMap::new(),
            next_custom_id: 1,
        }
    }

    fn alloc_id(&mut self) -> u32 {
        let mut id = self.next_custom_id.max(1);
        while self.custom.contains_key(&id) {
            id = id.wrapping_add(1).max(1);
        }
        self.next_custom_id = id.wrapping_add(1).max(1);
        id
    }

    /// Registers a custom SDF icon on the 24×24 design grid (`filled == false` strokes
    /// along `d == 0`, `filled == true` fills `d <= 0`).
    pub fn register_sdf<F>(&mut self, name: impl Into<String>, filled: bool, sdf: F) -> IconId
    where
        F: Fn(f32, f32) -> f32 + Send + Sync + 'static,
    {
        let raw_id = self.alloc_id();
        let id = IconId::Custom(raw_id);
        self.custom.insert(
            raw_id,
            CustomIconSource::Sdf {
                filled,
                eval: Box::new(sdf),
            },
        );
        self.by_name.insert(name.into(), id);
        id
    }

    /// Convenience wrapper for registering a thin-stroke SDF icon (`filled = false`).
    pub fn register_sdf_stroke<F>(&mut self, name: impl Into<String>, sdf: F) -> IconId
    where
        F: Fn(f32, f32) -> f32 + Send + Sync + 'static,
    {
        self.register_sdf(name, false, sdf)
    }

    /// Convenience wrapper for registering a solid filled SDF icon (`filled = true`).
    pub fn register_sdf_fill<F>(&mut self, name: impl Into<String>, sdf: F) -> IconId
    where
        F: Fn(f32, f32) -> f32 + Send + Sync + 'static,
    {
        self.register_sdf(name, true, sdf)
    }

    /// Registers a custom alpha-mask rasterizer (`Fn(size_px) -> Vec<u8>` returning `size_px * size_px` bytes).
    pub fn register_alpha_rasterizer<F>(
        &mut self,
        name: impl Into<String>,
        rasterizer: F,
    ) -> IconId
    where
        F: Fn(u32) -> Vec<u8> + Send + Sync + 'static,
    {
        let raw_id = self.alloc_id();
        let id = IconId::Custom(raw_id);
        self.custom
            .insert(raw_id, CustomIconSource::AlphaMask(Box::new(rasterizer)));
        self.by_name.insert(name.into(), id);
        id
    }

    /// Looks up a previously registered custom icon by its string name.
    pub fn lookup(&self, name: &str) -> Option<IconId> {
        self.by_name.get(name).copied()
    }

    /// Returns `true` for any [`IconId::Core`] and any registered [`IconId::Custom`].
    pub fn contains(&self, id: IconId) -> bool {
        match id {
            IconId::Core(_) => true,
            IconId::Custom(raw) => self.custom.contains_key(&raw),
        }
    }

    /// Number of registered custom icons.
    pub fn custom_count(&self) -> usize {
        self.custom.len()
    }

    /// Rasterizes `id` to an `size_px × size_px` anti-aliased alpha mask (`0..=255`).
    pub fn rasterize(&self, id: IconId, size_px: u32) -> Option<Vec<u8>> {
        let size = size_px.max(1);
        match id {
            IconId::Core(icon) => Some(rasterize_core_icon(icon, size)),
            IconId::Custom(raw) => match self.custom.get(&raw)? {
                CustomIconSource::Sdf { filled, eval } => {
                    Some(rasterize_sdf(size, *filled, eval))
                }
                CustomIconSource::AlphaMask(func) => {
                    let mask = func(size);
                    if mask.len() >= (size as usize).saturating_mul(size as usize) {
                        Some(mask)
                    } else {
                        None
                    }
                }
            },
        }
    }

    /// Fetches the cached [`AtlasEntry`] for `(id, size_px)`, rasterizing and uploading it
    /// into `atlas` on a cache miss.
    pub fn get_or_upload(
        &self,
        atlas: &mut TextureAtlas,
        id: impl Into<IconId>,
        size_px: u32,
    ) -> Option<AtlasEntry> {
        let id = id.into();
        let size = size_px.clamp(4, 256);
        if let Some(entry) = atlas.get_icon(id, size) {
            return Some(entry);
        }
        let mask = self.rasterize(id, size)?;
        atlas.insert_icon_alpha(id, size, &mask)
    }
}

// ---------------------------------------------------------------------------
// Reusable 2D SDF primitives (24×24 design grid)
// ---------------------------------------------------------------------------

#[inline]
pub fn dist_seg(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let pax = px - ax;
    let pay = py - ay;
    let bax = bx - ax;
    let bay = by - ay;
    let h = ((pax * bax + pay * bay) / (bax * bax + bay * bay).max(1e-6)).clamp(0.0, 1.0);
    (pax - bax * h).hypot(pay - bay * h)
}

#[inline]
pub fn dist_circle_ring(px: f32, py: f32, cx: f32, cy: f32, r: f32) -> f32 {
    ((px - cx).hypot(py - cy) - r).abs()
}

#[inline]
pub fn dist_circle_fill(px: f32, py: f32, cx: f32, cy: f32, r: f32) -> f32 {
    (px - cx).hypot(py - cy) - r
}

#[inline]
pub fn dist_round_rect_fill(
    px: f32,
    py: f32,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    r: f32,
) -> f32 {
    let bx = w * 0.5;
    let by = h * 0.5;
    let qx = (px - (x + bx)).abs() - bx + r;
    let qy = (py - (y + by)).abs() - by + r;
    qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r
}

#[inline]
pub fn dist_round_rect_stroke(
    px: f32,
    py: f32,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    r: f32,
) -> f32 {
    dist_round_rect_fill(px, py, x, y, w, h, r).abs()
}

#[inline]
pub fn dist_polyline(px: f32, py: f32, pts: &[(f32, f32)]) -> f32 {
    let mut best = 1e6f32;
    for w in pts.windows(2) {
        best = best.min(dist_seg(px, py, w[0].0, w[0].1, w[1].0, w[1].1));
    }
    best
}

#[inline]
pub fn dist_triangle_fill(
    px: f32,
    py: f32,
    a: (f32, f32),
    b: (f32, f32),
    c: (f32, f32),
) -> f32 {
    let edge = |p0: (f32, f32), p1: (f32, f32)| -> f32 {
        (px - p0.0) * (p1.1 - p0.1) - (py - p0.1) * (p1.0 - p0.0)
    };
    let e0 = edge(a, b);
    let e1 = edge(b, c);
    let e2 = edge(c, a);
    let d = dist_seg(px, py, a.0, a.1, b.0, b.1)
        .min(dist_seg(px, py, b.0, b.1, c.0, c.1))
        .min(dist_seg(px, py, c.0, c.1, a.0, a.1));
    if (e0 >= 0.0 && e1 >= 0.0 && e2 >= 0.0) || (e0 <= 0.0 && e1 <= 0.0 && e2 <= 0.0) {
        -d
    } else {
        d
    }
}

#[inline]
pub fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Evaluates the signed distance for a [`CoreIcon`] on the 24×24 design grid.
/// Returns `(distance, is_filled)`.
fn core_icon_sdf(icon: CoreIcon, x: f32, y: f32) -> (f32, bool) {
    match icon {
        CoreIcon::Search => {
            let d = dist_circle_ring(x, y, 10.6, 10.6, 6.0)
                .min(dist_seg(x, y, 15.1, 15.1, 19.8, 19.8));
            (d, false)
        }
        CoreIcon::Close => (
            dist_seg(x, y, 6.2, 6.2, 17.8, 17.8).min(dist_seg(x, y, 17.8, 6.2, 6.2, 17.8)),
            false,
        ),
        CoreIcon::Check => (
            dist_polyline(x, y, &[(4.8, 12.6), (9.6, 17.4), (19.2, 6.8)]),
            false,
        ),
        CoreIcon::ChevronLeft => (
            dist_polyline(x, y, &[(14.5, 6.5), (9.0, 12.0), (14.5, 17.5)]),
            false,
        ),
        CoreIcon::ChevronRight => (
            dist_polyline(x, y, &[(9.5, 6.5), (15.0, 12.0), (9.5, 17.5)]),
            false,
        ),
        CoreIcon::ChevronUp => (
            dist_polyline(x, y, &[(6.5, 14.5), (12.0, 9.0), (17.5, 14.5)]),
            false,
        ),
        CoreIcon::ChevronDown => (
            dist_polyline(x, y, &[(6.5, 9.5), (12.0, 15.0), (17.5, 9.5)]),
            false,
        ),
        CoreIcon::Plus => (
            dist_seg(x, y, 12.0, 5.5, 12.0, 18.5).min(dist_seg(x, y, 5.5, 12.0, 18.5, 12.0)),
            false,
        ),
        CoreIcon::Minus => (dist_seg(x, y, 5.5, 12.0, 18.5, 12.0), false),
        CoreIcon::Menu => {
            let d = dist_seg(x, y, 4.5, 7.0, 19.5, 7.0)
                .min(dist_seg(x, y, 4.5, 12.0, 19.5, 12.0))
                .min(dist_seg(x, y, 4.5, 17.0, 19.5, 17.0));
            (d, false)
        }
        CoreIcon::MoreHorizontal => {
            let d = dist_circle_fill(x, y, 6.0, 12.0, 1.55)
                .min(dist_circle_fill(x, y, 12.0, 12.0, 1.55))
                .min(dist_circle_fill(x, y, 18.0, 12.0, 1.55));
            (d, true)
        }
        CoreIcon::MoreVertical => {
            let d = dist_circle_fill(x, y, 12.0, 6.0, 1.55)
                .min(dist_circle_fill(x, y, 12.0, 12.0, 1.55))
                .min(dist_circle_fill(x, y, 12.0, 18.0, 1.55));
            (d, true)
        }
        CoreIcon::Settings => {
            let mut d = dist_circle_ring(x, y, 12.0, 12.0, 3.2)
                .min(dist_circle_ring(x, y, 12.0, 12.0, 6.6));
            for i in 0..8 {
                let ang = (i as f32) * std::f32::consts::FRAC_PI_4;
                d = d.min(dist_seg(
                    x,
                    y,
                    12.0 + ang.cos() * 6.8,
                    12.0 + ang.sin() * 6.8,
                    12.0 + ang.cos() * 9.5,
                    12.0 + ang.sin() * 9.5,
                ));
            }
            (d, false)
        }
        CoreIcon::Home => {
            let roof = dist_polyline(x, y, &[(3.5, 11.4), (12.0, 4.0), (20.5, 11.4)]);
            let body = dist_polyline(
                x,
                y,
                &[(5.6, 9.8), (5.6, 19.6), (18.4, 19.6), (18.4, 9.8)],
            );
            let door = dist_polyline(
                x,
                y,
                &[(9.8, 19.6), (9.8, 13.8), (14.2, 13.8), (14.2, 19.6)],
            );
            (roof.min(body).min(door), false)
        }
        CoreIcon::User => {
            let head = dist_circle_ring(x, y, 12.0, 8.0, 3.6);
            let shoulders = if (13.4..=19.8).contains(&y) {
                dist_circle_ring(x, y, 12.0, 21.6, 7.6)
            } else {
                9.0
            };
            let base = dist_seg(x, y, 4.8, 19.8, 19.2, 19.8);
            (head.min(shoulders).min(base), false)
        }
        CoreIcon::Users => {
            let head1 = dist_circle_ring(x, y, 9.2, 8.2, 3.2);
            let sh1 = if (13.6..=19.6).contains(&y) {
                dist_circle_ring(x, y, 9.2, 21.4, 6.4)
            } else {
                9.0
            };
            let head2 = dist_circle_ring(x, y, 16.2, 9.0, 2.5);
            let sh2 = if (14.0..=19.6).contains(&y) && x >= 13.8 {
                dist_circle_ring(x, y, 16.2, 20.8, 5.2)
            } else {
                9.0
            };
            (head1.min(sh1).min(head2).min(sh2), false)
        }
        CoreIcon::Bell => {
            let d = (if y <= 11.5 {
                dist_circle_ring(x, y, 12.0, 11.5, 6.0)
            } else {
                9.0
            })
            .min(dist_polyline(
                x,
                y,
                &[
                    (6.0, 11.5),
                    (6.0, 16.2),
                    (4.5, 18.0),
                    (19.5, 18.0),
                    (18.0, 16.2),
                    (18.0, 11.5),
                ],
            ))
            .min(dist_seg(x, y, 10.2, 20.4, 13.8, 20.4));
            (d, false)
        }
        CoreIcon::BellOff => {
            let (d, _) = core_icon_sdf(CoreIcon::Bell, x, y);
            (d.min(dist_seg(x, y, 4.0, 4.0, 20.0, 20.0)), false)
        }
        CoreIcon::Lock => {
            let d = dist_round_rect_stroke(x, y, 5.0, 10.5, 14.0, 10.0, 2.2)
                .min(if y <= 10.5 {
                    dist_circle_ring(x, y, 12.0, 9.0, 3.6)
                } else {
                    9.0
                })
                .min(dist_circle_fill(x, y, 12.0, 15.4, 1.2).max(0.0));
            (d, false)
        }
        CoreIcon::Unlock => {
            let body = dist_round_rect_stroke(x, y, 5.0, 10.5, 14.0, 10.0, 2.2);
            let shackle = if y <= 10.5 && !(x > 12.5 && y > 7.8) {
                dist_circle_ring(x, y, 12.0, 8.4, 3.6)
            } else {
                9.0
            };
            let leg = dist_seg(x, y, 8.4, 8.4, 8.4, 10.5);
            let keyhole = dist_circle_fill(x, y, 12.0, 15.4, 1.2).max(0.0);
            (body.min(shackle).min(leg).min(keyhole), false)
        }
        CoreIcon::Eye => {
            // Almond eye formed by two symmetric circular arcs + iris ring
            let top_arc = if y <= 12.0 && (3.4..=20.6).contains(&x) {
                dist_circle_ring(x, y, 12.0, 20.5, 13.8)
            } else {
                9.0
            };
            let bot_arc = if y >= 12.0 && (3.4..=20.6).contains(&x) {
                dist_circle_ring(x, y, 12.0, 3.5, 13.8)
            } else {
                9.0
            };
            let iris = dist_circle_ring(x, y, 12.0, 12.0, 2.9);
            (top_arc.min(bot_arc).min(iris), false)
        }
        CoreIcon::EyeOff => {
            let (d, _) = core_icon_sdf(CoreIcon::Eye, x, y);
            (d.min(dist_seg(x, y, 4.0, 4.0, 20.0, 20.0)), false)
        }
        CoreIcon::Copy => {
            let front_fill = dist_round_rect_fill(x, y, 8.5, 8.5, 11.0, 11.5, 2.0);
            let front = front_fill.abs();
            let back = dist_round_rect_stroke(x, y, 4.5, 4.5, 11.0, 11.5, 2.0)
                .max(-(front_fill - 0.6));
            (front.min(back), false)
        }
        CoreIcon::Paste => {
            let clip_fill = dist_round_rect_fill(x, y, 8.8, 3.2, 6.4, 3.2, 1.1);
            let clip_stroke = clip_fill.abs();
            let board = dist_round_rect_stroke(x, y, 5.2, 5.0, 13.6, 15.5, 2.2)
                .max(-(clip_fill - 0.5));
            let line1 = dist_seg(x, y, 8.5, 11.5, 15.5, 11.5);
            let line2 = dist_seg(x, y, 8.5, 15.5, 13.5, 15.5);
            (board.min(clip_stroke).min(line1).min(line2), false)
        }
        CoreIcon::Trash => {
            let d = dist_seg(x, y, 5.5, 7.0, 18.5, 7.0)
                .min(dist_polyline(
                    x,
                    y,
                    &[(9.5, 7.0), (9.5, 4.8), (14.5, 4.8), (14.5, 7.0)],
                ))
                .min(dist_polyline(
                    x,
                    y,
                    &[(7.2, 7.0), (8.2, 19.2), (15.8, 19.2), (16.8, 7.0)],
                ));
            (d, false)
        }
        CoreIcon::Edit => {
            let d = dist_polyline(
                x,
                y,
                &[
                    (14.5, 5.5),
                    (18.5, 9.5),
                    (8.5, 19.5),
                    (4.5, 19.5),
                    (4.5, 15.5),
                    (14.5, 5.5),
                ],
            )
            .min(dist_seg(x, y, 12.8, 7.2, 16.8, 11.2));
            (d, false)
        }
        CoreIcon::Send => {
            let tip = (20.2, 4.4);
            let top = (3.6, 10.6);
            let mid = (10.8, 13.2);
            let bot = (13.4, 20.4);
            let d1 = dist_triangle_fill(x, y, tip, top, mid);
            let d2 = dist_triangle_fill(x, y, tip, mid, bot);
            (d1.min(d2), true)
        }
        CoreIcon::Paperclip => {
            let d = dist_polyline(
                x,
                y,
                &[
                    (15.6, 8.2),
                    (9.4, 14.4),
                    (8.9, 15.6),
                    (9.4, 16.9),
                    (10.7, 17.4),
                    (12.0, 16.9),
                    (18.6, 10.3),
                    (19.3, 8.5),
                    (18.6, 6.4),
                    (16.7, 5.1),
                    (14.4, 5.0),
                    (12.3, 6.0),
                    (5.7, 12.6),
                    (4.8, 15.0),
                    (5.5, 17.7),
                    (7.6, 19.4),
                    (10.4, 19.8),
                    (13.0, 18.7),
                    (17.4, 14.3),
                ],
            );
            (d, false)
        }
        CoreIcon::Image => {
            let d = dist_round_rect_stroke(x, y, 3.5, 4.5, 17.0, 15.0, 2.4)
                .min(dist_circle_fill(x, y, 8.6, 9.2, 1.4).max(0.0))
                .min(dist_polyline(
                    x,
                    y,
                    &[
                        (4.6, 17.2),
                        (9.8, 12.2),
                        (13.6, 15.6),
                        (16.4, 12.8),
                        (19.6, 16.6),
                    ],
                ));
            (d, false)
        }
        CoreIcon::File => {
            let outer = dist_polyline(
                x,
                y,
                &[
                    (5.8, 3.8),
                    (13.8, 3.8),
                    (18.2, 8.2),
                    (18.2, 20.2),
                    (5.8, 20.2),
                    (5.8, 3.8),
                ],
            );
            let fold = dist_polyline(x, y, &[(13.8, 3.8), (13.8, 8.2), (18.2, 8.2)]);
            (outer.min(fold), false)
        }
        CoreIcon::Folder => {
            let d = dist_polyline(
                x,
                y,
                &[
                    (3.6, 6.0),
                    (9.6, 6.0),
                    (11.6, 8.4),
                    (20.4, 8.4),
                    (20.4, 18.8),
                    (3.6, 18.8),
                    (3.6, 6.0),
                ],
            );
            (d, false)
        }
        CoreIcon::Download => {
            let d = dist_seg(x, y, 12.0, 4.0, 12.0, 15.5)
                .min(dist_polyline(
                    x,
                    y,
                    &[(7.2, 10.6), (12.0, 15.5), (16.8, 10.6)],
                ))
                .min(dist_seg(x, y, 5.0, 19.8, 19.0, 19.8));
            (d, false)
        }
        CoreIcon::Upload => {
            let d = dist_seg(x, y, 12.0, 15.8, 12.0, 4.2)
                .min(dist_polyline(
                    x,
                    y,
                    &[(7.2, 9.0), (12.0, 4.2), (16.8, 9.0)],
                ))
                .min(dist_seg(x, y, 5.0, 19.8, 19.0, 19.8));
            (d, false)
        }
        CoreIcon::Refresh => {
            let d = (if y < 17.5 || x < 14.0 {
                dist_circle_ring(x, y, 12.0, 12.0, 7.5)
            } else {
                9.0
            })
            .min(dist_polyline(
                x,
                y,
                &[(19.5, 4.5), (19.5, 9.2), (14.8, 9.2)],
            ));
            (d, false)
        }
        CoreIcon::Play => (
            dist_triangle_fill(x, y, (8.0, 5.5), (19.0, 12.0), (8.0, 18.5)),
            true,
        ),
        CoreIcon::Pause => (
            dist_seg(x, y, 8.5, 5.5, 8.5, 18.5).min(dist_seg(x, y, 15.5, 5.5, 15.5, 18.5)),
            false,
        ),
        CoreIcon::Volume => {
            let d = dist_polyline(
                x,
                y,
                &[
                    (4.0, 9.2),
                    (6.8, 9.2),
                    (10.8, 5.5),
                    (10.8, 18.5),
                    (6.8, 14.8),
                    (4.0, 14.8),
                    (4.0, 9.2),
                ],
            )
            .min(if x > 12.5 {
                dist_circle_ring(x, y, 11.2, 12.0, 3.8)
            } else {
                9.0
            })
            .min(if x > 14.0 {
                dist_circle_ring(x, y, 11.2, 12.0, 7.2)
            } else {
                9.0
            });
            (d, false)
        }
        CoreIcon::VolumeMute => {
            let spk = dist_polyline(
                x,
                y,
                &[
                    (4.0, 9.2),
                    (6.8, 9.2),
                    (10.8, 5.5),
                    (10.8, 18.5),
                    (6.8, 14.8),
                    (4.0, 14.8),
                    (4.0, 9.2),
                ],
            );
            let x1 = dist_seg(x, y, 14.2, 9.2, 19.6, 14.8);
            let x2 = dist_seg(x, y, 19.6, 9.2, 14.2, 14.8);
            (spk.min(x1).min(x2), false)
        }
        CoreIcon::Mic => {
            let d = dist_round_rect_stroke(x, y, 9.0, 3.5, 6.0, 11.0, 3.0)
                .min(if y >= 11.5 {
                    dist_circle_ring(x, y, 12.0, 11.5, 5.5)
                } else {
                    9.0
                })
                .min(dist_seg(x, y, 12.0, 17.0, 12.0, 20.5))
                .min(dist_seg(x, y, 8.8, 20.5, 15.2, 20.5));
            (d, false)
        }
        CoreIcon::MicOff => {
            let (d, _) = core_icon_sdf(CoreIcon::Mic, x, y);
            (d.min(dist_seg(x, y, 4.0, 4.0, 20.0, 20.0)), false)
        }
        CoreIcon::Sun => {
            let mut d = dist_circle_ring(x, y, 12.0, 12.0, 4.2);
            for i in 0..8 {
                let ang = (i as f32) * std::f32::consts::FRAC_PI_4;
                d = d.min(dist_seg(
                    x,
                    y,
                    12.0 + ang.cos() * 7.2,
                    12.0 + ang.sin() * 7.2,
                    12.0 + ang.cos() * 9.8,
                    12.0 + ang.sin() * 9.8,
                ));
            }
            (d, false)
        }
        CoreIcon::Moon => {
            let d_outer = dist_circle_fill(x, y, 12.2, 12.2, 7.6);
            let d_cut = dist_circle_fill(x, y, 16.0, 8.6, 6.0);
            (d_outer.max(-d_cut).abs(), false)
        }
        CoreIcon::Star => {
            // 5-point star polyline (10 alternating outer/inner points + close)
            let mut pts = [(0.0f32, 0.0f32); 11];
            for (i, slot) in pts.iter_mut().enumerate().take(10) {
                let ang = -std::f32::consts::FRAC_PI_2 + (i as f32) * std::f32::consts::PI * 0.2;
                let r = if i % 2 == 0 { 8.8 } else { 3.9 };
                *slot = (12.0 + ang.cos() * r, 12.4 + ang.sin() * r);
            }
            pts[10] = pts[0];
            (dist_polyline(x, y, &pts), false)
        }
        CoreIcon::Heart => {
            let d_l = dist_circle_fill(x, y, 8.6, 9.2, 4.2);
            let d_r = dist_circle_fill(x, y, 15.4, 9.2, 4.2);
            let d_tri = dist_triangle_fill(x, y, (4.8, 11.2), (19.2, 11.2), (12.0, 19.6));
            (d_l.min(d_r).min(d_tri).abs(), false)
        }
        CoreIcon::Info => {
            let ring = dist_circle_ring(x, y, 12.0, 12.0, 8.5);
            let dot = dist_circle_fill(x, y, 12.0, 8.2, 0.7).max(0.0);
            let stem = dist_seg(x, y, 12.0, 11.2, 12.0, 16.4);
            (ring.min(dot).min(stem), false)
        }
        CoreIcon::Warning => {
            let tri = dist_polyline(
                x,
                y,
                &[(12.0, 4.0), (20.4, 19.2), (3.6, 19.2), (12.0, 4.0)],
            );
            let stem = dist_seg(x, y, 12.0, 9.5, 12.0, 13.8);
            let dot = dist_circle_fill(x, y, 12.0, 16.6, 0.65).max(0.0);
            (tri.min(stem).min(dot), false)
        }
        CoreIcon::Error => {
            let ring = dist_circle_ring(x, y, 12.0, 12.0, 8.5);
            let x1 = dist_seg(x, y, 8.8, 8.8, 15.2, 15.2);
            let x2 = dist_seg(x, y, 15.2, 8.8, 8.8, 15.2);
            (ring.min(x1).min(x2), false)
        }
        CoreIcon::Help => {
            let ring = dist_circle_ring(x, y, 12.0, 12.0, 8.5);
            let hook = dist_polyline(
                x,
                y,
                &[
                    (9.6, 9.4),
                    (10.6, 7.6),
                    (13.4, 7.6),
                    (14.5, 9.2),
                    (13.8, 11.0),
                    (12.0, 12.2),
                    (12.0, 13.8),
                ],
            );
            let dot = dist_circle_fill(x, y, 12.0, 16.6, 0.65).max(0.0);
            (ring.min(hook).min(dot), false)
        }
        CoreIcon::Filter => {
            let d = dist_polyline(
                x,
                y,
                &[
                    (3.8, 5.4),
                    (20.2, 5.4),
                    (13.8, 12.5),
                    (13.8, 19.0),
                    (10.2, 17.4),
                    (10.2, 12.5),
                    (3.8, 5.4),
                ],
            );
            (d, false)
        }
        CoreIcon::Sort => {
            let left = dist_seg(x, y, 8.2, 5.4, 8.2, 18.6)
                .min(dist_polyline(x, y, &[(5.2, 8.4), (8.2, 5.4), (11.2, 8.4)]));
            let right = dist_seg(x, y, 15.8, 5.4, 15.8, 18.6)
                .min(dist_polyline(x, y, &[(12.8, 15.6), (15.8, 18.6), (18.8, 15.6)]));
            (left.min(right), false)
        }
        CoreIcon::Maximize => {
            let tr = dist_polyline(x, y, &[(14.2, 4.8), (19.2, 4.8), (19.2, 9.8)])
                .min(dist_seg(x, y, 13.4, 10.6, 19.2, 4.8));
            let bl = dist_polyline(x, y, &[(9.8, 19.2), (4.8, 19.2), (4.8, 14.2)])
                .min(dist_seg(x, y, 10.6, 13.4, 4.8, 19.2));
            (tr.min(bl), false)
        }
        CoreIcon::Minimize => {
            let tr = dist_polyline(x, y, &[(14.2, 4.8), (14.2, 9.8), (19.2, 9.8)])
                .min(dist_seg(x, y, 19.4, 4.6, 14.2, 9.8));
            let bl = dist_polyline(x, y, &[(4.8, 14.2), (9.8, 14.2), (9.8, 19.2)])
                .min(dist_seg(x, y, 4.6, 19.4, 9.8, 14.2));
            (tr.min(bl), false)
        }
        CoreIcon::ExternalLink => {
            let box_open = dist_polyline(
                x,
                y,
                &[
                    (11.0, 5.4),
                    (5.0, 5.4),
                    (5.0, 19.0),
                    (18.6, 19.0),
                    (18.6, 13.0),
                ],
            );
            let arrow = dist_seg(x, y, 11.2, 12.8, 19.2, 4.8)
                .min(dist_polyline(x, y, &[(14.2, 4.8), (19.2, 4.8), (19.2, 9.8)]));
            (box_open.min(arrow), false)
        }
        CoreIcon::Pin => {
            let d = dist_polyline(
                x,
                y,
                &[
                    (14.2, 4.5),
                    (19.5, 9.8),
                    (17.2, 12.1),
                    (15.5, 11.6),
                    (11.5, 15.6),
                    (12.0, 17.2),
                    (10.2, 19.0),
                    (5.0, 13.8),
                    (6.8, 12.0),
                    (8.4, 12.5),
                    (12.4, 8.5),
                    (11.9, 6.8),
                    (14.2, 4.5),
                ],
            )
            .min(dist_seg(x, y, 7.6, 16.4, 4.0, 20.0));
            (d, false)
        }
        CoreIcon::Share => {
            let n1 = dist_circle_ring(x, y, 6.2, 12.0, 2.2);
            let n2 = dist_circle_ring(x, y, 17.5, 6.2, 2.2);
            let n3 = dist_circle_ring(x, y, 17.5, 17.8, 2.2);
            let l1 = dist_seg(x, y, 8.2, 10.9, 15.5, 7.2);
            let l2 = dist_seg(x, y, 8.2, 13.1, 15.5, 16.8);
            (n1.min(n2).min(n3).min(l1).min(l2), false)
        }
        CoreIcon::Sparkles => {
            let dx = (x - 10.8).abs() / 7.6;
            let dy = (y - 12.4).abs() / 7.6;
            let big = ((dx.powf(0.55) + dy.powf(0.55) - 1.0) * 4.6).abs();
            let sdx = (x - 18.2).abs() / 3.2;
            let sdy = (y - 6.0).abs() / 3.2;
            let small = ((sdx.powf(0.6) + sdy.powf(0.6) - 1.0) * 2.4).abs();
            (big.min(small), false)
        }
        CoreIcon::Sliders => {
            let r1 = dist_seg(x, y, 4.0, 6.5, 6.8, 6.5)
                .min(dist_seg(x, y, 11.2, 6.5, 20.0, 6.5))
                .min(dist_circle_ring(x, y, 9.0, 6.5, 2.1));
            let r2 = dist_seg(x, y, 4.0, 12.0, 13.2, 12.0)
                .min(dist_seg(x, y, 17.6, 12.0, 20.0, 12.0))
                .min(dist_circle_ring(x, y, 15.4, 12.0, 2.1));
            let r3 = dist_seg(x, y, 4.0, 17.5, 8.6, 17.5)
                .min(dist_seg(x, y, 13.0, 17.5, 20.0, 17.5))
                .min(dist_circle_ring(x, y, 10.8, 17.5, 2.1));
            (r1.min(r2).min(r3), false)
        }
        CoreIcon::Terminal => {
            let frame = dist_round_rect_stroke(x, y, 3.5, 4.5, 17.0, 15.0, 2.2);
            let prompt = dist_polyline(x, y, &[(7.2, 9.2), (10.6, 12.0), (7.2, 14.8)]);
            let cursor = dist_seg(x, y, 12.4, 14.8, 16.8, 14.8);
            (frame.min(prompt).min(cursor), false)
        }
        CoreIcon::Layers => {
            let top = dist_polyline(
                x,
                y,
                &[(12.0, 4.2), (20.2, 8.6), (12.0, 13.0), (3.8, 8.6), (12.0, 4.2)],
            );
            let mid = dist_polyline(x, y, &[(3.8, 12.4), (12.0, 16.8), (20.2, 12.4)]);
            let bot = dist_polyline(x, y, &[(3.8, 16.0), (12.0, 20.4), (20.2, 16.0)]);
            (top.min(mid).min(bot), false)
        }
        CoreIcon::Grid => {
            let d = dist_round_rect_stroke(x, y, 4.0, 4.0, 6.8, 6.8, 1.4)
                .min(dist_round_rect_stroke(x, y, 13.2, 4.0, 6.8, 6.8, 1.4))
                .min(dist_round_rect_stroke(x, y, 4.0, 13.2, 6.8, 6.8, 1.4))
                .min(dist_round_rect_stroke(x, y, 13.2, 13.2, 6.8, 6.8, 1.4));
            (d, false)
        }
        CoreIcon::List => {
            let r1 = dist_seg(x, y, 8.4, 6.5, 19.5, 6.5)
                .min(dist_circle_fill(x, y, 5.0, 6.5, 0.35).max(0.0));
            let r2 = dist_seg(x, y, 8.4, 12.0, 19.5, 12.0)
                .min(dist_circle_fill(x, y, 5.0, 12.0, 0.35).max(0.0));
            let r3 = dist_seg(x, y, 8.4, 17.5, 19.5, 17.5)
                .min(dist_circle_fill(x, y, 5.0, 17.5, 0.35).max(0.0));
            (r1.min(r2).min(r3), false)
        }
    }
}

/// Rasterizes an arbitrary 24×24 SDF closure to a `size_px × size_px` alpha mask with 2×2 supersampling.
pub fn rasterize_sdf(size_px: u32, filled: bool, sdf: impl Fn(f32, f32) -> f32) -> Vec<u8> {
    let size = size_px.max(1);
    let mut mask = vec![0u8; (size * size) as usize];
    let scale = 24.0 / size as f32;
    let stroke_half = 0.96;
    let aa = (scale * 0.72).max(0.22);
    const SUB: [f32; 2] = [0.25, 0.75];

    for py in 0..size {
        for px in 0..size {
            let mut acc = 0.0f32;
            for sy in SUB {
                let y = (py as f32 + sy) * scale;
                for sx in SUB {
                    let x = (px as f32 + sx) * scale;
                    let d = sdf(x, y);
                    let cov = if filled {
                        1.0 - smoothstep(-aa, aa, d)
                    } else {
                        1.0 - smoothstep(stroke_half - aa, stroke_half + aa, d)
                    };
                    acc += cov;
                }
            }
            mask[(py * size + px) as usize] =
                ((acc * 0.25).clamp(0.0, 1.0) * 255.0).round() as u8;
        }
    }
    mask
}

/// Rasterizes a built-in [`CoreIcon`] to an anti-aliased `size_px × size_px` alpha mask.
pub fn rasterize_core_icon(icon: CoreIcon, size_px: u32) -> Vec<u8> {
    let size = size_px.max(1);
    let mut mask = vec![0u8; (size * size) as usize];
    let scale = 24.0 / size as f32;
    let stroke_half = 0.96;
    let aa = (scale * 0.72).max(0.22);
    const SUB: [f32; 2] = [0.25, 0.75];

    for py in 0..size {
        for px in 0..size {
            let mut acc = 0.0f32;
            for sy in SUB {
                let y = (py as f32 + sy) * scale;
                for sx in SUB {
                    let x = (px as f32 + sx) * scale;
                    let (d, filled) = core_icon_sdf(icon, x, y);
                    let cov = if filled {
                        1.0 - smoothstep(-aa, aa, d)
                    } else {
                        1.0 - smoothstep(stroke_half - aa, stroke_half + aa, d)
                    };
                    acc += cov;
                }
            }
            mask[(py * size + px) as usize] =
                ((acc * 0.25).clamp(0.0, 1.0) * 255.0).round() as u8;
        }
    }
    mask
}
