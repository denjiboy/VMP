//! Skin engine.
//!
//! VMP can decorate its compact player with classic Windows Media Player
//! skins (`.wmz`) and with the native, JSON-based `.vmps` format. WMP skins are
//! ZIP archives that contain a `.wms` XML document plus bitmap assets. Only the
//! declarative subset of the WMP skin language that maps cleanly onto VMP is
//! implemented: views, subviews, images, button groups, transport buttons,
//! text, seek/volume/EQ sliders and the video/visualizer pane. Scripts are not
//! executed; known `onClick` commands are translated into native actions.
//!
//! `.vmps` is intentionally small and documented in `docs/SKINS.md`. It can be
//! either a JSON file or a ZIP archive containing `skin.json` and images.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};

use egui::{Color32, Context, Rect, TextureHandle, TextureOptions, Vec2, pos2, vec2};
use serde::Deserialize;

use crate::config::AppPaths;

/// Extensions recognised by the skin browser.
pub const SKIN_EXTENSIONS: &[&str] = &["wmz", "vmps"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkinFormat {
    Wmp,
    Vmps,
}

impl SkinFormat {
    pub fn label(self) -> &'static str {
        match self {
            Self::Wmp => "WMP",
            Self::Vmps => "VMPS",
        }
    }
}

#[derive(Debug, Clone)]
pub struct SkinEntry {
    pub path: PathBuf,
    pub name: String,
    pub format: SkinFormat,
}

/// The folder where users drop skins. It is created on first use.
pub fn skins_dir(paths: &AppPaths) -> PathBuf {
    paths.data_dir.join("skins")
}

pub fn ensure_skins_dir(paths: &AppPaths) -> PathBuf {
    let dir = skins_dir(paths);
    let _ = fs::create_dir_all(&dir);
    dir
}

/// Lists `.wmz` and `.vmps` files without opening them.
pub fn discover(paths: &AppPaths) -> Vec<SkinEntry> {
    let dir = ensure_skins_dir(paths);
    let mut entries = Vec::new();
    let Ok(read) = fs::read_dir(&dir) else {
        return entries;
    };
    for entry in read.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(format) = path
            .extension()
            .and_then(|ext| ext.to_str())
            .and_then(skin_format_for_extension)
        else {
            continue;
        };
        let name = path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or("Skin")
            .replace(['_', '-'], " ");
        entries.push(SkinEntry { path, name, format });
    }
    entries.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    entries
}

pub fn skin_format_for_extension(ext: &str) -> Option<SkinFormat> {
    match ext.to_ascii_lowercase().as_str() {
        "wmz" | "wms" => Some(SkinFormat::Wmp),
        "vmps" => Some(SkinFormat::Vmps),
        _ => None,
    }
}

// --------------------------------------------------------------------- model

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Orientation {
    Horizontal,
    Vertical,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SliderKind {
    Seek,
    Volume,
    Equalizer(usize),
    Generic,
}

#[derive(Debug, Clone)]
pub struct SliderElement {
    pub rect: Rect,
    pub id: String,
    pub orientation: Orientation,
    pub kind: SliderKind,
    pub background: Option<String>,
    pub fill: Option<String>,
    pub thumb: Option<String>,
    pub thumb_hover: Option<String>,
    pub thumb_down: Option<String>,
    pub border: f32,
    pub min: f32,
    pub max: f32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TextValue {
    Static(String),
    Metadata,
    Position,
    Duration,
    Status,
}

#[derive(Debug, Clone)]
pub struct TextElement {
    pub rect: Rect,
    pub value: TextValue,
    pub font_size: f32,
    pub color: Color32,
    pub bold: bool,
    pub align: egui::Align2,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaScope {
    Artwork,
    Visualizer,
    Video,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkinAction {
    None,
    Close,
    Minimize,
    Restore,
    TogglePlay,
    Play,
    Pause,
    Stop,
    Next,
    Previous,
    ToggleMute,
    NextVisualization,
    OpenLibrary,
    OpenEqualizer,
    ToggleFullscreen,
}

#[derive(Debug, Clone)]
pub struct GroupPart {
    pub hit: Rect,
    pub action: SkinAction,
    pub tooltip: String,
}

#[derive(Debug, Clone)]
pub enum ElementKind {
    Image {
        rect: Rect,
        image: String,
    },
    Shape {
        rect: Rect,
        color: Color32,
        radius: f32,
    },
    Button {
        rect: Rect,
        normal: String,
        hover: Option<String>,
        down: Option<String>,
        disabled: Option<String>,
        action: SkinAction,
        tooltip: String,
        enabled: bool,
    },
    ButtonGroup {
        rect: Rect,
        normal: String,
        hover: Option<String>,
        down: Option<String>,
        disabled: Option<String>,
        parts: Vec<GroupPart>,
    },
    Slider(SliderElement),
    Text(TextElement),
    Media {
        rect: Rect,
        scope: MediaScope,
    },
}

#[derive(Debug, Clone)]
pub struct Element {
    pub kind: ElementKind,
}

#[derive(Debug, Clone)]
pub struct VmpsSkin {
    pub name: String,
    pub author: String,
    pub width: f32,
    pub height: f32,
    pub background_color: Color32,
    pub background_gradient: Option<(Color32, Color32)>,
    pub background_image: Option<String>,
    pub accent: Color32,
    pub text_color: Color32,
    pub muted_color: Color32,
    pub art: Option<Rect>,
    pub art_radius: f32,
    pub visualizer: Option<Rect>,
    pub title: Option<Rect>,
    pub artist: Option<Rect>,
    pub seek: Option<Rect>,
    pub time: Option<Rect>,
    pub controls: Option<Rect>,
    pub volume: Option<Rect>,
}

/// A fully loaded skin: parsed geometry plus GPU textures for its assets.
pub struct ActiveSkin {
    pub name: String,
    pub author: String,
    pub source: PathBuf,
    pub format: SkinFormat,
    pub width: f32,
    pub height: f32,
    pub background_color: Color32,
    pub background_image: Option<String>,
    pub accent: Color32,
    pub text_color: Color32,
    pub elements: Vec<Element>,
    pub vmps: Option<VmpsSkin>,
    textures: HashMap<String, TextureHandle>,
    sizes: HashMap<String, Vec2>,
}

impl ActiveSkin {
    pub fn size(&self) -> Vec2 {
        vec2(self.width, self.height)
    }

    pub fn texture(&self, name: &str) -> Option<&TextureHandle> {
        self.textures.get(&name.to_ascii_lowercase())
    }

    pub fn image_size(&self, name: &str) -> Option<Vec2> {
        self.sizes.get(&name.to_ascii_lowercase()).copied()
    }

    pub fn background_texture(&self) -> Option<&TextureHandle> {
        self.background_image
            .as_deref()
            .and_then(|name| self.texture(name))
    }

    pub fn load(ctx: &Context, path: &Path) -> Result<Self, String> {
        let bytes = fs::read(path).map_err(|err| format!("could not read skin: {err}"))?;
        let archive = bytes.starts_with(b"PK");
        let mut files: HashMap<String, Vec<u8>> = HashMap::new();
        let mut xml: Option<String> = None;
        let mut json: Option<Vec<u8>> = None;

        if archive {
            let mut zip = zip::ZipArchive::new(Cursor::new(&bytes))
                .map_err(|err| format!("invalid skin archive: {err}"))?;
            for index in 0..zip.len() {
                let mut file = zip
                    .by_index(index)
                    .map_err(|err| format!("reading skin archive: {err}"))?;
                if file.is_dir() {
                    continue;
                }
                let name = file.name().to_string();
                let mut data = Vec::new();
                file.read_to_end(&mut data)
                    .map_err(|err| format!("reading {name}: {err}"))?;
                let lower = name.to_ascii_lowercase();
                let extension = lower.rsplit('.').next().unwrap_or("");
                match extension {
                    "wms" => {
                        xml = Some(String::from_utf8_lossy(&data).into_owned());
                    }
                    "json" if json.is_none() || lower == "skin.json" => {
                        json = Some(data.clone());
                    }
                    _ => {}
                }
                files.insert(lower, data);
            }
        } else {
            match path.extension().and_then(|ext| ext.to_str()) {
                Some(ext) if ext.eq_ignore_ascii_case("vmps") || ext.eq_ignore_ascii_case("json") => {
                    json = Some(bytes.clone());
                }
                _ => {
                    return Err("skins must be .wmz archives or .vmps files".into());
                }
            }
        }

        let stem = path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or("Skin")
            .replace(['_', '-'], " ");

        if let Some(text) = xml {
            let mut assets = Assets::new(files);
            let parsed = parse_wmp(&stem, &text, &mut assets)?;
            let (textures, sizes) = assets.into_textures(ctx);
            return Ok(Self {
                name: parsed.name,
                author: parsed.author,
                source: path.to_path_buf(),
                format: SkinFormat::Wmp,
                width: parsed.width,
                height: parsed.height,
                background_color: parsed.background_color,
                background_image: parsed.background_image,
                accent: parsed.accent,
                text_color: parsed.text_color,
                elements: parsed.elements,
                vmps: None,
                textures,
                sizes,
            });
        }

        let Some(json) = json else {
            return Err("the skin archive does not contain a .wms or skin.json file".into());
        };
        let document: VmpsDocument = serde_json::from_slice(&json)
            .map_err(|err| format!("invalid .vmps document: {err}"))?;
        let mut files = files;
        // Stand-alone .vmps files may reference images next to the JSON file.
        if !archive {
            if let Some(parent) = path.parent() {
                let mut referenced = Vec::new();
                if let Some(background) = &document.background {
                    if let Some(image) = &background.image {
                        referenced.push(image.clone());
                    }
                }
                for image in referenced {
                    let candidate = parent.join(&image);
                    if let Ok(data) = fs::read(&candidate) {
                        files.insert(image.to_ascii_lowercase(), data);
                    }
                }
            }
        }
        let mut assets = Assets::new(files);
        let vmps = document.into_skin(&stem, &mut assets)?;
        let accent = vmps.accent;
        let text_color = vmps.text_color;
        let (textures, sizes) = assets.into_textures(ctx);
        Ok(Self {
            name: vmps.name.clone(),
            author: vmps.author.clone(),
            source: path.to_path_buf(),
            format: SkinFormat::Vmps,
            width: vmps.width,
            height: vmps.height,
            background_color: vmps.background_color,
            background_image: vmps.background_image.clone(),
            accent,
            text_color,
            elements: Vec::new(),
            vmps: Some(vmps),
            textures,
            sizes,
        })
    }
}

/// Reads the declared skin size without decoding textures. Used to size the
/// native window before the first frame.
pub fn peek_size(path: &Path) -> Option<Vec2> {
    let bytes = fs::read(path).ok()?;
    if bytes.starts_with(b"PK") {
        let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).ok()?;
        for index in 0..zip.len() {
            let mut file = zip.by_index(index).ok()?;
            let name = file.name().to_ascii_lowercase();
            let mut data = Vec::new();
            file.read_to_end(&mut data).ok()?;
            if name.ends_with(".wms") {
                let text = String::from_utf8_lossy(&data);
                let sanitized = sanitize_xml(&text);
                let document = roxmltree::Document::parse(&sanitized).ok()?;
                let view = document.descendants().find(|n| n.has_tag_name("view"))?;
                let width = attr(view, "width").and_then(|v| v.parse().ok()).unwrap_or(300.0);
                let height = attr(view, "height").and_then(|v| v.parse().ok()).unwrap_or(300.0);
                return Some(vec2(width, height));
            }
            if name == "skin.json" || name.ends_with(".vmps.json") {
                let document: VmpsDocument = serde_json::from_slice(&data).ok()?;
                let size = document.size.unwrap_or([360.0, 200.0]);
                return Some(vec2(size[0], size[1]));
            }
        }
        None
    } else {
        let document: VmpsDocument = serde_json::from_slice(&bytes).ok()?;
        let size = document.size.unwrap_or([360.0, 200.0]);
        Some(vec2(size[0], size[1]))
    }
}

// ------------------------------------------------------------------- assets

struct Assets {
    files: HashMap<String, Vec<u8>>,
    cache: HashMap<String, image::RgbaImage>,
    keys: HashMap<String, Vec<Color32>>,
    used: HashSet<String>,
}

impl Assets {
    fn new(files: HashMap<String, Vec<u8>>) -> Self {
        Self {
            files,
            cache: HashMap::new(),
            keys: HashMap::new(),
            used: HashSet::new(),
        }
    }

    fn image(&mut self, name: &str) -> Option<&image::RgbaImage> {
        let key = name.to_ascii_lowercase();
        if !self.cache.contains_key(&key) {
            let bytes = self.files.get(&key)?;
            let decoded = image::load_from_memory(bytes).ok()?.to_rgba8();
            self.cache.insert(key.clone(), decoded);
        }
        self.cache.get(&key)
    }

    fn size(&mut self, name: &str) -> Option<Vec2> {
        let image = self.image(name)?;
        Some(vec2(image.width() as f32, image.height() as f32))
    }

    fn note(&mut self, name: &str, key: Option<Color32>) {
        let name = name.to_ascii_lowercase();
        self.used.insert(name.clone());
        let Some(key) = key else {
            return;
        };
        let keys = self.keys.entry(name).or_default();
        if !keys.contains(&key) {
            keys.push(key);
        }
    }

    /// Registers both colour keys used by a WMP element. `transparencyColor`
    /// removes the window colour and `clippingColor` removes the cut-out used
    /// by face/forehead subviews (e.g. Cerulean).
    fn note_keys(&mut self, node: roxmltree::Node, name: &str) {
        self.note(name, attr(node, "transparencyColor").and_then(parse_color));
        self.note(name, attr(node, "clippingColor").and_then(parse_color));
    }

    /// Bounding box of all pixels matching `color` in `mapping`, in image
    /// coordinates.
    fn bbox(&mut self, mapping: &str, color: Color32) -> Option<Rect> {
        let image = self.image(mapping)?;
        let mut min = (u32::MAX, u32::MAX);
        let mut max = (0u32, 0u32);
        let mut found = false;
        for (x, y, pixel) in image.enumerate_pixels() {
            if pixel[0] == color.r() && pixel[1] == color.g() && pixel[2] == color.b() {
                found = true;
                min.0 = min.0.min(x);
                min.1 = min.1.min(y);
                max.0 = max.0.max(x);
                max.1 = max.1.max(y);
            }
        }
        if !found {
            return None;
        }
        Some(Rect::from_min_max(
            pos2(min.0 as f32, min.1 as f32),
            pos2((max.0 + 1) as f32, (max.1 + 1) as f32),
        ))
    }

    fn into_textures(
        mut self,
        ctx: &Context,
    ) -> (HashMap<String, TextureHandle>, HashMap<String, Vec2>) {
        let mut textures = HashMap::new();
        let mut sizes = HashMap::new();
        let names: Vec<String> = self.used.iter().cloned().collect();
        for name in names {
            let Some(image) = self.image(&name) else {
                continue;
            };
            let size = vec2(image.width() as f32, image.height() as f32);
            let mut rgba = image.clone();
            if let Some(keys) = self.keys.get(&name) {
                if !keys.is_empty() {
                    for pixel in rgba.pixels_mut() {
                        if keys.iter().any(|key| {
                            pixel[0] == key.r() && pixel[1] == key.g() && pixel[2] == key.b()
                        }) {
                            pixel[3] = 0;
                        }
                    }
                }
            }
            let color_image = egui::ColorImage::from_rgba_unmultiplied(
                [rgba.width() as usize, rgba.height() as usize],
                rgba.as_raw(),
            );
            let handle = ctx.load_texture(
                format!("vmp-skin-{name}"),
                color_image,
                TextureOptions::NEAREST,
            );
            sizes.insert(name.clone(), size);
            textures.insert(name, handle);
        }
        (textures, sizes)
    }
}

// --------------------------------------------------------------- WMP parser

struct ParsedWmp {
    name: String,
    author: String,
    width: f32,
    height: f32,
    background_color: Color32,
    background_image: Option<String>,
    accent: Color32,
    text_color: Color32,
    elements: Vec<Element>,
}

struct WmpParser<'a> {
    assets: &'a mut Assets,
    metrics: HashMap<String, Metrics>,
    elements: Vec<Element>,
    view_w: f32,
    view_h: f32,
    text_color: Color32,
}

#[derive(Debug, Clone, Copy, Default)]
struct Metrics {
    left: f32,
    top: f32,
    width: f32,
    height: f32,
}

/// Some skins in the wild contain duplicate attributes in one start tag
/// (`<subview left="42" left="11">`). Windows' parser accepts them, roxmltree
/// does not, so keep the last occurrence and drop earlier duplicates.
fn sanitize_xml(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut cursor = 0;
    while let Some(relative) = text[cursor..].find('<') {
        let start = cursor + relative;
        out.push_str(&text[cursor..start]);
        let bytes = text.as_bytes();
        let mut end = start + 1;
        let mut quote = None;
        while end < text.len() {
            let byte = bytes[end];
            if let Some(q) = quote {
                if byte == q {
                    quote = None;
                }
            } else if byte == b'"' || byte == b'\'' {
                quote = Some(byte);
            } else if byte == b'>' {
                break;
            }
            end += 1;
        }
        if end >= text.len() {
            out.push_str(&text[start..]);
            break;
        }
        let tag = &text[start..=end];
        if tag.starts_with("</") || tag.starts_with("<!") || tag.starts_with("<?") {
            out.push_str(tag);
        } else {
            out.push_str(&sanitize_tag(tag));
        }
        cursor = end + 1;
    }
    out.push_str(&text[cursor..]);
    out
}

fn sanitize_tag(tag: &str) -> String {
    if tag.len() < 3 {
        return tag.to_string();
    }
    let body = &tag[1..tag.len() - 1];
    let bytes = body.as_bytes();
    let mut pos = 0;
    while pos < bytes.len() && !bytes[pos].is_ascii_whitespace() && bytes[pos] != b'/' {
        pos += 1;
    }
    let mut attributes: Vec<(String, usize, usize)> = Vec::new();
    while pos < bytes.len() {
        while pos < bytes.len() && bytes[pos].is_ascii_whitespace() {
            pos += 1;
        }
        if pos >= bytes.len() || bytes[pos] == b'/' {
            break;
        }
        let start = pos;
        while pos < bytes.len()
            && !bytes[pos].is_ascii_whitespace()
            && bytes[pos] != b'='
            && bytes[pos] != b'/'
        {
            pos += 1;
        }
        let name = body[start..pos].to_ascii_lowercase();
        if name.is_empty() {
            pos += 1;
            continue;
        }
        while pos < bytes.len() && bytes[pos].is_ascii_whitespace() {
            pos += 1;
        }
        if pos < bytes.len() && bytes[pos] == b'=' {
            pos += 1;
            while pos < bytes.len() && bytes[pos].is_ascii_whitespace() {
                pos += 1;
            }
            if pos < bytes.len() && (bytes[pos] == b'"' || bytes[pos] == b'\'') {
                let quote = bytes[pos];
                pos += 1;
                while pos < bytes.len() && bytes[pos] != quote {
                    pos += 1;
                }
                if pos < bytes.len() {
                    pos += 1;
                }
            } else {
                while pos < bytes.len() && !bytes[pos].is_ascii_whitespace() {
                    pos += 1;
                }
            }
        }
        attributes.push((name, start, pos));
    }
    if attributes.is_empty() {
        return tag.to_string();
    }
    let mut last: HashMap<String, usize> = HashMap::new();
    for (index, (name, _, _)) in attributes.iter().enumerate() {
        last.insert(name.clone(), index);
    }
    let mut remove = vec![false; body.len()];
    let mut changed = false;
    for (index, (name, start, end)) in attributes.iter().enumerate() {
        if last.get(name) != Some(&index) {
            changed = true;
            for slot in &mut remove[*start..*end] {
                *slot = true;
            }
        }
    }
    if !changed {
        return tag.to_string();
    }
    let mut rebuilt = String::with_capacity(tag.len());
    rebuilt.push('<');
    for (index, ch) in body.char_indices() {
        if !remove[index] {
            rebuilt.push(ch);
        }
    }
    rebuilt.push('>');
    rebuilt
}

fn parse_wmp(stem: &str, text: &str, assets: &mut Assets) -> Result<ParsedWmp, String> {
    let sanitized = sanitize_xml(text);
    let document = roxmltree::Document::parse(&sanitized)
        .map_err(|err| format!("invalid .wms document: {err}"))?;
    let theme = document
        .descendants()
        .find(|node| node.has_tag_name("theme"))
        .ok_or_else(|| "the skin has no <theme> element".to_string())?;
    let view = theme
        .descendants()
        .find(|node| node.has_tag_name("view"))
        .ok_or_else(|| "the skin has no <view> element".to_string())?;
    let width = float_attr(view, "width").unwrap_or(300.0).max(120.0);
    let height = float_attr(view, "height").unwrap_or(200.0).max(80.0);
    let author = attr(theme, "author").unwrap_or("Unknown author").to_string();
    let background_color = attr(view, "backgroundColor")
        .and_then(parse_color)
        .unwrap_or_else(|| Color32::from_rgb(14, 17, 24));
    let background_image = attr(view, "backgroundImage")
        .map(|name| name.to_ascii_lowercase())
        .filter(|name| {
            let known = assets.image(name).is_some();
            if known {
                assets.note_keys(view, name);
            }
            known
        });
    let mut parser = WmpParser {
        assets,
        metrics: HashMap::new(),
        elements: Vec::new(),
        view_w: width,
        view_h: height,
        text_color: Color32::from_rgb(0xD9, 0xF0, 0xFF),
    };
    let mut children: Vec<_> = view.children().filter(|node| node.is_element()).collect();
    children.sort_by_key(|node| int_attr(*node, "zIndex").unwrap_or(0));
    for child in children {
        parser.parse_node(child, vec2(0.0, 0.0));
    }
    Ok(ParsedWmp {
        name: stem.to_string(),
        author,
        width,
        height,
        background_color,
        background_image,
        accent: Color32::from_rgb(0x54, 0xB8, 0xF0),
        text_color: parser.text_color,
        elements: parser.elements,
    })
}

impl WmpParser<'_> {
    fn parse_node(&mut self, node: roxmltree::Node, origin: Vec2) {
        let tag = node.tag_name().name();
        let local_left = self.coord(node, "left", 0.0);
        let local_top = self.coord(node, "top", 0.0);
        let abs = origin + vec2(local_left, local_top);
        let id = attr(node, "id").map(|id| id.to_ascii_lowercase());
        let visible = attr(node, "visible").map(parse_bool).unwrap_or(true);

        if let Some(id) = &id {
            self.metrics.insert(
                id.clone(),
                Metrics {
                    left: local_left,
                    top: local_top,
                    width: float_attr(node, "width").unwrap_or(0.0),
                    height: float_attr(node, "height").unwrap_or(0.0),
                },
            );
        }

        if !visible {
            return;
        }

        match tag.to_ascii_lowercase().as_str() {
            "view" => {}
            "subview" => self.parse_subview(node, abs),
            "buttongroup" => self.parse_button_group(node, abs),
            "button" => self.parse_button(node, abs),
            "returnbutton" => self.parse_return_button(node, abs),
            "seekslider" => self.parse_slider(node, abs, SliderKind::Seek),
            "volumeslider" => self.parse_slider(node, abs, SliderKind::Volume),
            "balanceslider" => self.parse_slider(node, abs, SliderKind::Generic),
            "slider" => {
                let kind = attr(node, "value")
                    .and_then(equalizer_index)
                    .map(SliderKind::Equalizer)
                    .unwrap_or(SliderKind::Generic);
                self.parse_slider(node, abs, kind);
            }
            "text" => self.parse_text(node, abs),
            "currentpositiontext" => self.parse_dynamic_text(node, abs, TextValue::Position),
            "durationtext" => self.parse_dynamic_text(node, abs, TextValue::Duration),
            "statustext" => self.parse_dynamic_text(node, abs, TextValue::Status),
            "effects" => self.parse_media(node, abs, MediaScope::Visualizer),
            "video" => self.parse_media(node, abs, MediaScope::Video),
            "player" | "equalizersettings" | "itemsplaylist" => {}
            _ => {}
        }
    }

    fn parse_subview(&mut self, node: roxmltree::Node, abs: Vec2) {
        // Settings and playlist panes are driven by JavaScript in WMP. VMP
        // keeps its own library/EQ UI, so skip them unless a skin explicitly
        // wants them visible.
        let controlled = node.descendants().any(|child| {
            child.has_tag_name("equalizerSettings") || child.has_tag_name("itemsPlaylist")
        });
        let visible = attr(node, "visible").map(parse_bool).unwrap_or(false);
        if controlled && !visible {
            return;
        }

        let background_image = attr(node, "backgroundImage").map(|name| name.to_ascii_lowercase());
        let background_color = attr(node, "backgroundColor").and_then(parse_color);
        let mut width = float_attr(node, "width").unwrap_or(0.0);
        let mut height = float_attr(node, "height").unwrap_or(0.0);
        if width <= 0.0 || height <= 0.0 {
            if let Some(image) = &background_image {
                if let Some(size) = self.assets.size(image) {
                    if width <= 0.0 {
                        width = size.x;
                    }
                    if height <= 0.0 {
                        height = size.y;
                    }
                }
            }
        }

        if let Some(color) = background_color {
            if width > 0.0 && height > 0.0 {
                self.elements.push(Element {
                    kind: ElementKind::Shape {
                        rect: Rect::from_min_size(pos2(abs.x, abs.y), vec2(width, height)),
                        color,
                        radius: 0.0,
                    },
                });
            }
        }
        if let Some(image) = &background_image {
            if let Some(size) = self.assets.size(image) {
                self.assets.note_keys(node, image);
                let width = if width > 0.0 { width } else { size.x };
                let height = if height > 0.0 { height } else { size.y };
                self.elements.push(Element {
                    kind: ElementKind::Image {
                        rect: Rect::from_min_size(pos2(abs.x, abs.y), vec2(width, height)),
                        image: image.clone(),
                    },
                });
            }
        }

        let mut children: Vec<_> = node.children().filter(|child| child.is_element()).collect();
        children.sort_by_key(|child| int_attr(*child, "zIndex").unwrap_or(0));
        for child in children {
            self.parse_node(child, abs);
        }
    }

    fn parse_button_group(&mut self, node: roxmltree::Node, abs: Vec2) {
        let normal = attr(node, "image").map(|name| name.to_ascii_lowercase());
        let Some(normal) = normal else {
            return;
        };
        let Some(image_size) = self.assets.size(&normal) else {
            return;
        };
        let width = float_attr(node, "width").unwrap_or(image_size.x);
        let height = float_attr(node, "height").unwrap_or(image_size.y);
        let rect = Rect::from_min_size(pos2(abs.x, abs.y), vec2(width, height));
        self.assets.note_keys(node, &normal);
        let hover = attr(node, "hoverImage")
            .map(|name| name.to_ascii_lowercase())
            .filter(|name| self.assets.size(name).is_some());
        let down = attr(node, "downImage")
            .map(|name| name.to_ascii_lowercase())
            .filter(|name| self.assets.size(name).is_some());
        let disabled = attr(node, "disabledImage")
            .map(|name| name.to_ascii_lowercase())
            .filter(|name| self.assets.size(name).is_some());
        for image in [&hover, &down, &disabled].into_iter().flatten() {
            self.assets.note_keys(node, image);
        }

        let mapping = attr(node, "mappingImage").map(|name| name.to_ascii_lowercase());
        let mapping_size = mapping
            .as_deref()
            .and_then(|name| self.assets.size(name));
        let mut parts = Vec::new();
        for child in node.children().filter(|child| child.is_element()) {
            let action = group_action(child);
            let tooltip = attr(child, "upToolTip")
                .or_else(|| attr(child, "toolTip"))
                .unwrap_or("")
                .to_string();
            let hit = if let (Some(mapping), Some(mapping_size), Some(color)) = (
                mapping.as_deref(),
                mapping_size,
                attr(child, "mappingColor").and_then(parse_color),
            ) {
                self.assets.bbox(mapping, color).map(|bbox| {
                    let scale = vec2(
                        width / mapping_size.x.max(1.0),
                        height / mapping_size.y.max(1.0),
                    );
                    Rect::from_min_size(
                        rect.min + bbox.min.to_vec2() * scale,
                        bbox.size() * scale,
                    )
                })
            } else {
                None
            };
            if let Some(hit) = hit {
                parts.push(GroupPart {
                    hit,
                    action,
                    tooltip,
                });
            }
        }
        if parts.is_empty() {
            let action = node
                .children()
                .filter(|child| child.is_element())
                .map(group_action)
                .next()
                .unwrap_or(SkinAction::None);
            if action != SkinAction::None {
                parts.push(GroupPart {
                    hit: rect,
                    action,
                    tooltip: String::new(),
                });
            }
        }
        if parts.is_empty() {
            return;
        }
        self.elements.push(Element {
            kind: ElementKind::ButtonGroup {
                rect,
                normal,
                hover,
                down,
                disabled,
                parts,
            },
        });
    }

    fn parse_button(&mut self, node: roxmltree::Node, abs: Vec2) {
        let normal = attr(node, "image").map(|name| name.to_ascii_lowercase());
        let Some(normal) = normal else {
            return;
        };
        let Some(size) = self.assets.size(&normal) else {
            return;
        };
        self.assets.note_keys(node, &normal);
        let hover = attr(node, "hoverImage")
            .map(|name| name.to_ascii_lowercase())
            .filter(|name| self.assets.size(name).is_some());
        let down = attr(node, "downImage")
            .map(|name| name.to_ascii_lowercase())
            .filter(|name| self.assets.size(name).is_some());
        let disabled = attr(node, "disabledImage")
            .map(|name| name.to_ascii_lowercase())
            .filter(|name| self.assets.size(name).is_some());
        for image in [&hover, &down, &disabled].into_iter().flatten() {
            self.assets.note_keys(node, image);
        }
        let enabled = attr(node, "enabled").map(parse_bool).unwrap_or(true);
        let action = attr(node, "onClick")
            .map(parse_action)
            .unwrap_or(SkinAction::None);
        let tooltip = attr(node, "upToolTip")
            .or_else(|| attr(node, "toolTip"))
            .unwrap_or("")
            .to_string();
        self.elements.push(Element {
            kind: ElementKind::Button {
                rect: Rect::from_min_size(pos2(abs.x, abs.y), size),
                normal,
                hover,
                down,
                disabled,
                action,
                tooltip,
                enabled,
            },
        });
    }

    fn parse_return_button(&mut self, node: roxmltree::Node, abs: Vec2) {
        let normal = attr(node, "image").map(|name| name.to_ascii_lowercase());
        let Some(normal) = normal else {
            return;
        };
        let Some(size) = self.assets.size(&normal) else {
            return;
        };
        self.assets.note_keys(node, &normal);
        let hover = attr(node, "hoverImage")
            .map(|name| name.to_ascii_lowercase())
            .filter(|name| self.assets.size(name).is_some());
        let down = attr(node, "downImage")
            .map(|name| name.to_ascii_lowercase())
            .filter(|name| self.assets.size(name).is_some());
        self.elements.push(Element {
            kind: ElementKind::Button {
                rect: Rect::from_min_size(pos2(abs.x, abs.y), size),
                normal,
                hover,
                down,
                disabled: None,
                action: SkinAction::Restore,
                tooltip: "Return to the full player".into(),
                enabled: true,
            },
        });
    }

    fn parse_slider(&mut self, node: roxmltree::Node, abs: Vec2, kind: SliderKind) {
        let background = attr(node, "backgroundImage")
            .or_else(|| attr(node, "backgroundimage"))
            .map(|name| name.to_ascii_lowercase());
        let image_size = background.as_deref().and_then(|name| self.assets.size(name));
        let mut width = float_attr(node, "width").unwrap_or(0.0);
        let mut height = float_attr(node, "height").unwrap_or(0.0);
        if let Some(size) = image_size {
            if width <= 0.0 {
                width = size.x;
            }
            if height <= 0.0 {
                height = size.y;
            }
        }
        if width <= 0.0 || height <= 0.0 {
            return;
        }
        if let Some(background) = &background {
            self.assets.note_keys(node, background);
        }
        let fill = attr(node, "foregroundImage").map(|name| name.to_ascii_lowercase());
        if let Some(fill) = &fill {
            self.assets.note_keys(node, fill);
        }
        let thumb = attr(node, "thumbImage").map(|name| name.to_ascii_lowercase());
        let thumb_hover = attr(node, "thumbHoverImage").map(|name| name.to_ascii_lowercase());
        let thumb_down = attr(node, "thumbDownImage").map(|name| name.to_ascii_lowercase());
        for image in [&thumb, &thumb_hover, &thumb_down].into_iter().flatten() {
            if self.assets.size(image).is_some() {
                self.assets.note_keys(node, image);
            }
        }
        let orientation = match attr(node, "direction").map(|value| value.to_ascii_lowercase()) {
            Some(value) if value == "vertical" => Orientation::Vertical,
            Some(value) if value == "horizontal" => Orientation::Horizontal,
            _ => {
                if height > width * 1.4 {
                    Orientation::Vertical
                } else {
                    Orientation::Horizontal
                }
            }
        };
        let border = float_attr(node, "borderSize").unwrap_or(0.0).max(0.0);
        let min = float_attr(node, "min").unwrap_or(-12.0);
        let max = float_attr(node, "max").unwrap_or(12.0);
        let id = attr(node, "id").unwrap_or("").to_ascii_lowercase();
        self.elements.push(Element {
            kind: ElementKind::Slider(SliderElement {
                rect: Rect::from_min_size(pos2(abs.x, abs.y), vec2(width, height)),
                id,
                orientation,
                kind,
                background,
                fill,
                thumb,
                thumb_hover,
                thumb_down,
                border,
                min,
                max,
            }),
        });
    }

    fn parse_text(&mut self, node: roxmltree::Node, abs: Vec2) {
        let id = attr(node, "id").unwrap_or("").to_ascii_lowercase();
        let value = if id == "metadata" {
            TextValue::Metadata
        } else if let Some(value) = attr(node, "value") {
            if value.starts_with("jscript:") || value.starts_with("wmpprop:") {
                return;
            }
            TextValue::Static(unescape(value))
        } else {
            return;
        };
        self.push_text(node, abs, value);
    }

    fn parse_dynamic_text(&mut self, node: roxmltree::Node, abs: Vec2, value: TextValue) {
        self.push_text(node, abs, value);
    }

    fn push_text(&mut self, node: roxmltree::Node, abs: Vec2, value: TextValue) {
        let font_size = float_attr(node, "fontSize").unwrap_or(9.0).clamp(5.0, 48.0);
        let color = attr(node, "foregroundColor")
            .and_then(parse_color)
            .unwrap_or(self.text_color);
        let bold = attr(node, "fontWeight")
            .map(|weight| {
                weight.eq_ignore_ascii_case("bold") || weight.parse::<u32>().unwrap_or(0) >= 600
            })
            .unwrap_or(false);
        let align = match attr(node, "justification")
            .unwrap_or("Left")
            .to_ascii_lowercase()
            .as_str()
        {
            "right" => egui::Align2::RIGHT_CENTER,
            "center" => egui::Align2::CENTER_CENTER,
            _ => egui::Align2::LEFT_CENTER,
        };
        let width = float_attr(node, "width").unwrap_or((self.view_w - abs.x).max(40.0));
        let height = float_attr(node, "height").unwrap_or(font_size * 1.8);
        self.elements.push(Element {
            kind: ElementKind::Text(TextElement {
                rect: Rect::from_min_size(pos2(abs.x, abs.y), vec2(width, height)),
                value,
                font_size,
                color,
                bold,
                align,
            }),
        });
    }

    fn parse_media(&mut self, node: roxmltree::Node, abs: Vec2, scope: MediaScope) {
        let width = float_attr(node, "width").unwrap_or((self.view_w - abs.x).max(40.0));
        let height = float_attr(node, "height").unwrap_or((self.view_h - abs.y).max(40.0));
        self.elements.push(Element {
            kind: ElementKind::Media {
                rect: Rect::from_min_size(pos2(abs.x, abs.y), vec2(width, height)),
                scope,
            },
        });
    }

    fn coord(&self, node: roxmltree::Node, name: &str, default: f32) -> f32 {
        attr(node, name)
            .map(|value| eval_coord(value, &self.metrics))
            .flatten()
            .unwrap_or(default)
    }
}

fn group_action(node: roxmltree::Node) -> SkinAction {
    match node.tag_name().name().to_ascii_lowercase().as_str() {
        "prevelement" => SkinAction::Previous,
        "playelement" => SkinAction::Play,
        "pauseelement" => SkinAction::Pause,
        "stopelement" => SkinAction::Stop,
        "nextelement" => SkinAction::Next,
        _ => attr(node, "onClick")
            .map(parse_action)
            .unwrap_or(SkinAction::None),
    }
}

fn equalizer_index(value: &str) -> Option<usize> {
    let lower = value.to_ascii_lowercase();
    let index = lower.find("gainlevel")?;
    let number = lower[index + "gainlevel".len()..]
        .chars()
        .take_while(|ch| ch.is_ascii_digit())
        .collect::<String>()
        .parse::<usize>()
        .ok()?;
    (1..=10).contains(&number).then_some(number - 1)
}

fn parse_action(source: &str) -> SkinAction {
    let lower = source.to_ascii_lowercase();
    if lower.contains("view.close") {
        SkinAction::Close
    } else if lower.contains("view.minimize") {
        SkinAction::Minimize
    } else if lower.contains("view.fullscreen") || lower.contains("view.fullscreen") {
        SkinAction::ToggleFullscreen
    } else if lower.contains("player.pause") || lower.contains("pause()") {
        SkinAction::Pause
    } else if lower.contains("player.play") || lower.contains("play()") {
        SkinAction::Play
    } else if lower.contains("player.stop") || lower.contains("stop()") {
        SkinAction::Stop
    } else if lower.contains("player.next") || lower.contains("next()") {
        SkinAction::Next
    } else if lower.contains("player.previous") || lower.contains("previous()") {
        SkinAction::Previous
    } else if lower.contains("player.mute") {
        SkinAction::ToggleMute
    } else if lower.contains("visEffects.next") {
        SkinAction::NextVisualization
    } else if lower.contains("plpane") || lower.contains("playlist") {
        SkinAction::OpenLibrary
    } else if lower.contains("eqpane") || lower.contains("audpane") || lower.contains("eq.") {
        SkinAction::OpenEqualizer
    } else {
        SkinAction::None
    }
}

// ---------------------------------------------------------------- VMPS load

#[derive(Debug, Deserialize)]
struct VmpsDocument {
    #[serde(default)]
    format: Option<String>,
    #[serde(default)]
    version: Option<u32>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    author: Option<String>,
    #[serde(default)]
    size: Option<[f32; 2]>,
    #[serde(default)]
    background: Option<VmpsBackground>,
    #[serde(default)]
    accent: Option<String>,
    #[serde(default)]
    text_color: Option<String>,
    #[serde(default)]
    muted_color: Option<String>,
    #[serde(default)]
    art: Option<[f32; 4]>,
    #[serde(default)]
    art_radius: Option<f32>,
    #[serde(default)]
    visualizer: Option<[f32; 4]>,
    #[serde(default)]
    title: Option<[f32; 4]>,
    #[serde(default)]
    artist: Option<[f32; 4]>,
    #[serde(default)]
    seek: Option<[f32; 4]>,
    #[serde(default)]
    time: Option<[f32; 4]>,
    #[serde(default)]
    controls: Option<[f32; 4]>,
    #[serde(default)]
    volume: Option<[f32; 4]>,
}

#[derive(Debug, Deserialize)]
struct VmpsBackground {
    #[serde(default)]
    color: Option<String>,
    #[serde(default)]
    gradient: Option<[String; 2]>,
    #[serde(default)]
    image: Option<String>,
}

impl VmpsDocument {
    fn into_skin(self, stem: &str, assets: &mut Assets) -> Result<VmpsSkin, String> {
        if let Some(format) = &self.format {
            if !format.eq_ignore_ascii_case("vmps") {
                return Err(format!("unsupported skin format “{format}”"));
            }
        }
        if let Some(version) = self.version {
            if version > 1 {
                return Err(format!(
                    "this .vmps skin uses format version {version}, but VMP supports version 1"
                ));
            }
        }
        let size = self.size.unwrap_or([360.0, 200.0]);
        if size[0] < 120.0 || size[1] < 80.0 {
            return Err("the .vmps skin is too small (minimum 120 × 80)".into());
        }
        let mut background_image = None;
        let mut background_color = Color32::from_rgb(0x12, 0x15, 0x1C);
        let mut background_gradient = None;
        if let Some(background) = &self.background {
            if let Some(color) = background.color.as_deref().and_then(parse_color) {
                background_color = color;
            }
            if let Some(gradient) = &background.gradient {
                background_gradient = Some((
                    parse_color(&gradient[0]).unwrap_or(background_color),
                    parse_color(&gradient[1]).unwrap_or(Color32::BLACK),
                ));
            }
            if let Some(image) = &background.image {
                let key = image.to_ascii_lowercase();
                if assets.image(&key).is_some() {
                    assets.note(&key, None);
                    background_image = Some(key);
                }
            }
        }
        let rect = |array: [f32; 4]| {
            Rect::from_min_size(
                pos2(array[0], array[1]),
                vec2(array[2].max(1.0), array[3].max(1.0)),
            )
        };
        Ok(VmpsSkin {
            name: self.name.unwrap_or_else(|| stem.to_string()),
            author: self.author.unwrap_or_else(|| "Unknown author".into()),
            width: size[0],
            height: size[1],
            background_color,
            background_gradient,
            background_image,
            accent: self
                .accent
                .as_deref()
                .and_then(parse_color)
                .unwrap_or(Color32::from_rgb(0x4E, 0xA6, 0xFF)),
            text_color: self
                .text_color
                .as_deref()
                .and_then(parse_color)
                .unwrap_or(Color32::from_rgb(0xF2, 0xF6, 0xFF)),
            muted_color: self
                .muted_color
                .as_deref()
                .and_then(parse_color)
                .unwrap_or(Color32::from_rgb(0x9A, 0xA7, 0xB8)),
            art: self.art.map(rect),
            art_radius: self.art_radius.unwrap_or(6.0).max(0.0),
            visualizer: self.visualizer.map(rect),
            title: self.title.map(rect),
            artist: self.artist.map(rect),
            seek: self.seek.map(rect),
            time: self.time.map(rect),
            controls: self.controls.map(rect),
            volume: self.volume.map(rect),
        })
    }
}

// ------------------------------------------------------------------ helpers

fn attr<'a, 'input>(node: roxmltree::Node<'a, 'input>, name: &str) -> Option<&'a str> {
    node.attributes()
        .find(|attribute| attribute.name().eq_ignore_ascii_case(name))
        .map(|attribute| attribute.value())
}

fn float_attr(node: roxmltree::Node, name: &str) -> Option<f32> {
    attr(node, name).and_then(parse_float)
}

fn int_attr(node: roxmltree::Node, name: &str) -> Option<i32> {
    attr(node, name).and_then(|value| value.trim().parse().ok())
}

fn parse_float(value: &str) -> Option<f32> {
    let value = value.trim().trim_end_matches(';');
    if let Some(expression) = value.strip_prefix("jscript:") {
        return eval_jscript(expression, &HashMap::new());
    }
    value.parse().ok()
}

fn eval_coord(value: &str, metrics: &HashMap<String, Metrics>) -> Option<f32> {
    let value = value.trim().trim_end_matches(';');
    if let Some(expression) = value.strip_prefix("jscript:") {
        return eval_jscript(expression, metrics);
    }
    value.parse().ok()
}

fn eval_jscript(expression: &str, metrics: &HashMap<String, Metrics>) -> Option<f32> {
    let expression = expression.trim().trim_end_matches(';');
    if let Ok(number) = expression.parse::<f32>() {
        return Some(number);
    }
    let (id, rest) = expression.split_once('.')?;
    let metrics = metrics.get(&id.to_ascii_lowercase())?;
    let mut chars = rest.chars();
    let mut property = String::new();
    while let Some(ch) = chars.next() {
        if ch.is_ascii_alphabetic() {
            property.push(ch.to_ascii_lowercase());
        } else {
            let mut number = String::new();
            number.push(ch);
            number.extend(chars);
            let offset = number.parse::<f32>().unwrap_or(0.0);
            return Some(base_property(metrics, &property)? + offset);
        }
    }
    base_property(metrics, &property)
}

fn base_property(metrics: &Metrics, property: &str) -> Option<f32> {
    match property {
        "left" => Some(metrics.left),
        "top" => Some(metrics.top),
        "width" => Some(metrics.width),
        "height" => Some(metrics.height),
        _ => None,
    }
}

fn parse_bool(value: &str) -> bool {
    matches!(
        value.trim().to_ascii_lowercase().as_str(),
        "true" | "1" | "yes" | "on"
    )
}

pub fn parse_color(value: &str) -> Option<Color32> {
    let value = value.trim();
    if value.is_empty() || value.eq_ignore_ascii_case("none") || value.eq_ignore_ascii_case("transparent") {
        return None;
    }
    if let Some(hex) = value.strip_prefix('#') {
        return match hex.len() {
            6 => {
                let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
                let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
                let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
                Some(Color32::from_rgb(r, g, b))
            }
            8 => {
                // Windows Media Player stores colours as #AARRGGBB.
                let a = u8::from_str_radix(&hex[0..2], 16).ok()?;
                let r = u8::from_str_radix(&hex[2..4], 16).ok()?;
                let g = u8::from_str_radix(&hex[4..6], 16).ok()?;
                let b = u8::from_str_radix(&hex[6..8], 16).ok()?;
                Some(Color32::from_rgba_unmultiplied(r, g, b, a))
            }
            3 => {
                let r = u8::from_str_radix(&hex[0..1], 16).ok()? * 17;
                let g = u8::from_str_radix(&hex[1..2], 16).ok()? * 17;
                let b = u8::from_str_radix(&hex[2..3], 16).ok()? * 17;
                Some(Color32::from_rgb(r, g, b))
            }
            _ => None,
        };
    }
    match value.to_ascii_lowercase().as_str() {
        "white" => Some(Color32::WHITE),
        "black" => Some(Color32::BLACK),
        "red" => Some(Color32::from_rgb(220, 40, 40)),
        "green" => Some(Color32::from_rgb(40, 180, 80)),
        "blue" => Some(Color32::from_rgb(60, 110, 240)),
        "gray" | "grey" => Some(Color32::from_rgb(128, 128, 128)),
        "silver" => Some(Color32::from_rgb(192, 192, 192)),
        "yellow" => Some(Color32::from_rgb(240, 220, 60)),
        "magenta" => Some(Color32::from_rgb(255, 0, 255)),
        "cyan" => Some(Color32::from_rgb(0, 255, 255)),
        _ => None,
    }
}

fn unescape(value: &str) -> String {
    value
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_wmp_colours() {
        assert_eq!(parse_color("#FF00FF"), Some(Color32::from_rgb(255, 0, 255)));
        assert_eq!(parse_color("#80FFFFFF").map(|c| c.a()), Some(128));
        assert_eq!(parse_color("none"), None);
        assert_eq!(parse_color("white"), Some(Color32::WHITE));
    }

    #[test]
    fn resolves_jscript_offsets() {
        let mut metrics = HashMap::new();
        metrics.insert(
            "eq1".into(),
            Metrics {
                left: 10.0,
                top: 50.0,
                width: 10.0,
                height: 40.0,
            },
        );
        assert_eq!(eval_coord("jscript:eq1.left+14;", &metrics), Some(24.0));
        assert_eq!(eval_coord("jscript:eq1.top;", &metrics), Some(50.0));
    }

    #[test]
    fn extracts_eq_band() {
        assert_eq!(equalizer_index("wmpprop:eq.gainLevel10"), Some(9));
        assert_eq!(equalizer_index("wmpprop:eq.gainLevel1"), Some(0));
    }

    #[test]
    fn repairs_duplicate_attributes() {
        let broken = r#"<subview left="42" top="145" left="11" top="0" visible="false" />"#;
        let fixed = sanitize_xml(broken);
        assert!(fixed.contains("left=\"11\""));
        assert!(fixed.contains("top=\"0\""));
        assert!(!fixed.contains("left=\"42\""));
        assert!(!fixed.contains("top=\"145\""));
        assert_eq!(
            sanitize_xml("<theme author=\"VMP\"><view width=\"200\" /></theme>"),
            "<theme author=\"VMP\"><view width=\"200\" /></theme>"
        );
    }

    #[test]
    fn tiny_vmps_document_parses() {
        let document: VmpsDocument = serde_json::from_str(
            r##"{
                "format": "vmps",
                "version": 1,
                "name": "Test",
                "size": [320.0, 180.0],
                "background": { "gradient": ["#101820", "#000000"] },
                "accent": "#ffaa00"
            }"##,
        )
        .unwrap();
        let mut assets = Assets::new(HashMap::new());
        let skin = document.into_skin("test", &mut assets).unwrap();
        assert_eq!(skin.name, "Test");
        assert_eq!(skin.width, 320.0);
        assert_eq!(skin.accent, Color32::from_rgb(255, 170, 0));
    }
}
