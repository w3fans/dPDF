//! Local visual-signature/stamp assets. These images are not cryptographic signatures.
use anyhow::{Context, Result, bail};
use image::{DynamicImage, ImageEncoder, Rgba, RgbaImage};
use serde::{Deserialize, Serialize};
use std::{
    collections::VecDeque,
    io::Read,
    path::{Path, PathBuf},
    sync::{Arc, Condvar, Mutex},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Crop {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Cleanup {
    pub crop: Option<Crop>,
    pub deskew_degrees: f32,
    pub remove_white: bool,
    pub white_level: u8,
    pub black_level: u8,
}

impl Default for Cleanup {
    fn default() -> Self {
        Self {
            crop: None,
            deskew_degrees: 0.0,
            remove_white: true,
            white_level: 245,
            black_level: 0,
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum MarkKind {
    Signature,
    Stamp,
    Initials,
    Other,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Asset {
    pub schema_version: u32,
    pub id: String,
    pub name: String,
    pub kind: MarkKind,
    pub notes: String,
    pub source_format: String,
    pub pixels: (u32, u32),
    pub preferred_width_mm: f32,
    pub preferred_height_mm: f32,
    pub aspect_locked: bool,
    pub cleanup: Cleanup,
    pub imported_at: u64,
    pub last_used_at: Option<u64>,
}

pub(crate) fn validate_size(width: f32, height: f32) -> Result<()> {
    if !width.is_finite()
        || !height.is_finite()
        || !(0.1..=300.0).contains(&width)
        || !(0.1..=300.0).contains(&height)
    {
        bail!("Mark dimensions must be between 0.1 and 300 mm");
    }
    Ok(())
}

fn validate_id(id: &str) -> Result<()> {
    if !id.starts_with("asset-")
        || id.len() > 64
        || !id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
    {
        bail!("Invalid local asset ID");
    }
    Ok(())
}

fn timestamp() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

/// The outer 5% of an image (at least one pixel per side) as four strips that do not overlap.
/// The top and bottom strips own the corners. Both dimensions must be at least 3 pixels.
fn border_strips(width: u32, height: u32) -> [Crop; 4] {
    let band_x = (width / 20).max(1);
    let band_y = (height / 20).max(1);
    let strip = |x, y, width, height| Crop {
        x,
        y,
        width,
        height,
    };
    let middle = height - 2 * band_y;
    [
        strip(0, 0, width, band_y),
        strip(0, height - band_y, width, band_y),
        strip(0, band_y, band_x, middle),
        strip(width - band_x, band_y, band_x, middle),
    ]
}

/// Suggest a white level for a newly imported photo or scan from the paper around the mark.
///
/// The outer 5% of the image is treated as paper. Its darker tail, minus a small
/// margin, becomes the white level, so shaded or grey phone-photo paper is removed while
/// ink in the middle is kept. Clean white scans and images that are already transparent
/// keep the 245 default. The result stays within 170..=245.
///
/// Only the border is copied and converted, but call this off the UI thread.
pub fn suggested_white_level(image: &DynamicImage) -> u8 {
    const DEFAULT: u8 = 245;
    let (width, height) = (image.width(), image.height());
    if width < 8 || height < 8 {
        return DEFAULT;
    }
    let mut histogram = [0u64; 256];
    let mut samples = 0u64;
    let mut border_pixels = 0u64;
    for strip in border_strips(width, height) {
        // Convert like `cleanup` does, so 16-bit and grey sources get the same 8-bit values.
        let rgba = image
            .crop_imm(strip.x, strip.y, strip.width, strip.height)
            .into_rgba8();
        border_pixels += u64::from(strip.width) * u64::from(strip.height);
        for pixel in rgba.pixels().filter(|pixel| pixel.0[3] >= 128) {
            histogram[pixel.0[..3].iter().copied().min().unwrap_or(255) as usize] += 1;
            samples += 1;
        }
    }
    // Mostly transparent edges mean the background was already removed.
    if samples * 2 < border_pixels {
        return DEFAULT;
    }
    let target = samples / 10;
    let mut seen = 0;
    let mut paper = 255;
    for (value, count) in histogram.iter().enumerate() {
        seen += count;
        if seen > target {
            paper = value;
            break;
        }
    }
    paper.saturating_sub(8).clamp(170, DEFAULT as usize) as u8
}

/// White-matte removal uses the darkest channel as opacity, preserving colored ink
/// and removing its white fringe. Existing source alpha is multiplied, never made opaque.
pub fn cleanup(source: &DynamicImage, settings: &Cleanup) -> Result<RgbaImage> {
    if !settings.deskew_degrees.is_finite() || settings.deskew_degrees.abs() > 15.0 {
        bail!("Deskew must be between -15 and 15 degrees");
    }
    if settings.white_level <= settings.black_level {
        bail!("White level must exceed black level");
    }
    let mut image = if let Some(crop) = settings.crop {
        if crop.width == 0
            || crop.height == 0
            || crop
                .x
                .checked_add(crop.width)
                .is_none_or(|end| end > source.width())
            || crop
                .y
                .checked_add(crop.height)
                .is_none_or(|end| end > source.height())
        {
            bail!("Crop must lie inside the source image");
        }
        source
            .crop_imm(crop.x, crop.y, crop.width, crop.height)
            .to_rgba8()
    } else {
        source.to_rgba8()
    };
    if settings.remove_white {
        let white = settings.white_level as f32;
        let span = (settings.white_level - settings.black_level) as f32;
        for pixel in image.pixels_mut() {
            let minimum = pixel.0[..3].iter().copied().min().unwrap_or(255) as f32;
            let alpha = ((white - minimum) / span).clamp(0.0, 1.0);
            if alpha == 0.0 {
                *pixel = Rgba([0, 0, 0, 0]);
                continue;
            }
            for channel in &mut pixel.0[..3] {
                *channel = ((*channel as f32 - 255.0 * (1.0 - alpha)) / alpha)
                    .round()
                    .clamp(0.0, 255.0) as u8;
            }
            pixel.0[3] = (pixel.0[3] as f32 * alpha).round() as u8;
            if pixel.0[3] == 0 {
                *pixel = Rgba([0, 0, 0, 0]);
            }
        }
    }
    if settings.deskew_degrees.abs() > 0.001 {
        image = deskew(&image, settings.deskew_degrees)?;
    }
    if !image.pixels().any(|p| p.0[3] != 0) {
        bail!("Cleanup removed all ink; adjust crop or white level");
    }
    Ok(image)
}

fn deskew(source: &RgbaImage, degrees: f32) -> Result<RgbaImage> {
    let radians = degrees.to_radians();
    let (sin, cos) = radians.sin_cos();
    let (width, height) = (source.width() as f32, source.height() as f32);
    let out_width = (width * cos.abs() + height * sin.abs()).ceil() as u32;
    let out_height = (width * sin.abs() + height * cos.abs()).ceil() as u32;
    if u64::from(out_width) * u64::from(out_height) > crate::imaging::MAX_PIXELS {
        bail!("Deskewed image exceeds 32 megapixels; crop or resize the source first");
    }
    let mut output = RgbaImage::new(out_width, out_height);
    for (x, y, pixel) in output.enumerate_pixels_mut() {
        let dx = x as f32 + 0.5 - out_width as f32 / 2.0;
        let dy = y as f32 + 0.5 - out_height as f32 / 2.0;
        let sx = cos * dx + sin * dy + width / 2.0 - 0.5;
        let sy = -sin * dx + cos * dy + height / 2.0 - 0.5;
        let (x0, y0) = (sx.floor() as i64, sy.floor() as i64);
        let (fx, fy) = (sx - sx.floor(), sy - sy.floor());
        let mut alpha = 0.0;
        let mut premultiplied = [0.0f32; 3];
        for (px, py, weight) in [
            (x0, y0, (1.0 - fx) * (1.0 - fy)),
            (x0 + 1, y0, fx * (1.0 - fy)),
            (x0, y0 + 1, (1.0 - fx) * fy),
            (x0 + 1, y0 + 1, fx * fy),
        ] {
            if px < 0 || py < 0 || px >= source.width() as i64 || py >= source.height() as i64 {
                continue;
            }
            let source = source.get_pixel(px as u32, py as u32);
            let contribution = source.0[3] as f32 / 255.0 * weight;
            alpha += contribution;
            for (channel, value) in premultiplied.iter_mut().zip(source.0[..3].iter()) {
                *channel += *value as f32 * contribution;
            }
        }
        if alpha > 0.0 {
            *pixel = Rgba([
                (premultiplied[0] / alpha).round() as u8,
                (premultiplied[1] / alpha).round() as u8,
                (premultiplied[2] / alpha).round() as u8,
                (alpha * 255.0).round() as u8,
            ]);
        }
    }
    Ok(output)
}

pub struct MarkSource {
    pub original: Vec<u8>,
    pub image: DynamicImage,
    pub format: String,
}

#[derive(Clone, Copy)]
pub struct PreferredSize {
    pub width_mm: f32,
    pub height_mm: f32,
    pub aspect_locked: bool,
}

impl PreferredSize {
    pub(crate) fn for_image(pixels: (u32, u32)) -> Self {
        let width_mm = 45.0f32.min(100.0 * pixels.0 as f32 / pixels.1 as f32);
        Self {
            width_mm,
            height_mm: width_mm * pixels.1 as f32 / pixels.0 as f32,
            aspect_locked: true,
        }
    }
}

pub struct ImportOptions {
    pub name: String,
    pub kind: MarkKind,
    pub notes: String,
    pub preferred_size: Option<PreferredSize>,
    pub cleanup: Cleanup,
}

pub fn source_from_rgba(width: u32, height: u32, bytes: Vec<u8>) -> Result<MarkSource> {
    if width == 0
        || height == 0
        || u64::from(width) * u64::from(height) > crate::imaging::MAX_PIXELS
    {
        bail!("Clipboard image must contain between 1 and 32 million pixels");
    }
    if bytes.len() as u64 != u64::from(width) * u64::from(height) * 4 {
        bail!("Clipboard image has invalid RGBA dimensions");
    }
    let image = RgbaImage::from_raw(width, height, bytes)
        .context("Clipboard image has invalid RGBA dimensions")?;
    let original = png_ref(&image)?;
    if original.len() as u64 > crate::imaging::MAX_INPUT {
        bail!("Clipboard PNG exceeds 64 MiB; crop or resize the source first");
    }
    Ok(MarkSource {
        original,
        image: DynamicImage::ImageRgba8(image),
        format: "PNG".into(),
    })
}

pub fn read_image(path: &Path) -> Result<MarkSource> {
    let mut bytes = Vec::new();
    let (file, _) = crate::storage::open_regular_input(path, "Mark input")?;
    file.take(crate::imaging::MAX_INPUT + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > crate::imaging::MAX_INPUT {
        bail!("Signature/stamp image exceeds 64 MiB");
    }
    let (image, _, format) = crate::imaging::decode(&bytes)?;
    Ok(MarkSource {
        original: bytes,
        image,
        format: format!("{format:?}"),
    })
}

fn png(image: RgbaImage) -> Result<Vec<u8>> {
    png_ref(&image)
}

pub fn png_ref(image: &RgbaImage) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    image::codecs::png::PngEncoder::new(&mut bytes).write_image(
        image.as_raw(),
        image.width(),
        image.height(),
        image::ExtendedColorType::Rgba8,
    )?;
    Ok(bytes)
}

pub fn clean_copy(source: &Path, destination: &Path, settings: &Cleanup) -> Result<()> {
    crate::storage::ensure_separate_output(destination, &[source])?;
    let source = read_image(source)?;
    crate::storage::atomic_write(&png(cleanup(&source.image, settings)?)?, destination)
}

pub fn import(
    root: &Path,
    source: &Path,
    name: String,
    kind: MarkKind,
    settings: Cleanup,
) -> Result<Asset> {
    import_snapshot(
        root,
        &read_image(source)?,
        ImportOptions {
            name,
            kind,
            notes: String::new(),
            preferred_size: None,
            cleanup: settings,
        },
    )
}

/// Preview and save share the same original snapshot, even if its disk file changes.
pub fn import_snapshot(root: &Path, source: &MarkSource, options: ImportOptions) -> Result<Asset> {
    if options.name.trim().is_empty() || options.name.len() > 256 {
        bail!("Enter an asset name of 1–256 bytes");
    }
    if options.notes.len() > 4096 {
        bail!("Asset notes must be at most 4096 bytes");
    }
    let cleaned = cleanup(&source.image, &options.cleanup)?;
    let pixels = cleaned.dimensions();
    let preferred = options
        .preferred_size
        .unwrap_or_else(|| PreferredSize::for_image(pixels));
    validate_preferred(pixels, preferred)?;
    std::fs::create_dir_all(root)?;
    let folder = tempfile::Builder::new()
        .prefix(".import-")
        .tempdir_in(root)?;
    let id = format!(
        "asset-{}",
        folder
            .path()
            .file_name()
            .context("Asset folder name")?
            .to_string_lossy()
            .trim_start_matches(".import-")
    );
    let asset = Asset {
        schema_version: 1,
        id,
        name: options.name.trim().into(),
        kind: options.kind,
        notes: options.notes,
        source_format: source.format.clone(),
        pixels,
        preferred_width_mm: preferred.width_mm,
        preferred_height_mm: preferred.height_mm,
        aspect_locked: preferred.aspect_locked,
        cleanup: options.cleanup,
        imported_at: timestamp(),
        last_used_at: None,
    };
    let cleaned = DynamicImage::ImageRgba8(cleaned);
    let thumbnail = cleaned.thumbnail(160, 100).to_rgba8();
    std::fs::write(folder.path().join("original"), &source.original)?;
    std::fs::write(
        folder.path().join("cleaned.png"),
        png(cleaned.into_rgba8())?,
    )?;
    std::fs::write(folder.path().join("thumbnail.png"), png(thumbnail)?)?;
    crate::storage::atomic_write(
        &serde_json::to_vec_pretty(&asset)?,
        &folder.path().join("metadata.json"),
    )?;
    // Publish a complete asset directory in one rename. In-progress imports are not listed.
    let destination = root.join(&asset.id);
    if destination.exists() {
        bail!("Asset ID collision; retry the import");
    }
    std::fs::rename(folder.path(), destination)?;
    let _ = folder.keep();
    Ok(asset)
}

const MAX_ASSET_METADATA: usize = 65_536;

pub fn load(root: &Path, id: &str) -> Result<Asset> {
    let (asset, _) = read_asset_metadata(root, id)?;
    Ok(asset)
}

fn read_asset_metadata(root: &Path, id: &str) -> Result<(Asset, Vec<u8>)> {
    validate_id(id)?;
    let path = root.join(id).join("metadata.json");
    let mut bytes = Vec::new();
    std::fs::File::open(path)?
        .take(MAX_ASSET_METADATA as u64 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > MAX_ASSET_METADATA {
        bail!("Asset metadata is too large");
    }
    let asset: Asset = serde_json::from_slice(&bytes)?;
    if asset.schema_version != 1
        || asset.id != id
        || asset.name.len() > 256
        || asset.notes.len() > 4096
        || asset.pixels.0 == 0
        || asset.pixels.1 == 0
        || u64::from(asset.pixels.0) * u64::from(asset.pixels.1) > crate::imaging::MAX_PIXELS
    {
        bail!("Unsupported or invalid asset metadata");
    }
    validate_size(asset.preferred_width_mm, asset.preferred_height_mm)?;
    Ok((asset, bytes))
}

fn write_asset_update(path: &Path, previous: &[u8], asset: &Asset, changed: &[&str]) -> Result<()> {
    let bytes = if previous.trim_ascii_start().starts_with(b"{") {
        use serde_json::value::{RawValue, to_raw_value};
        // Keep values dPDF didn't edit as raw JSON, including numeric tokens
        // that are too large to represent exactly as serde_json::Number.
        let mut metadata: std::collections::BTreeMap<String, Box<RawValue>> =
            serde_json::from_slice(previous)?;
        let updated = serde_json::to_value(asset)?;
        for &name in changed {
            metadata.insert(name.into(), to_raw_value(&updated[name])?);
        }
        encode_asset_metadata(&metadata)?
    } else {
        encode_asset_metadata(asset)?
    };
    crate::storage::atomic_write(&bytes, path)
}

fn encode_asset_metadata(metadata: &impl Serialize) -> Result<Vec<u8>> {
    let mut bytes = serde_json::to_vec_pretty(metadata)?;
    if bytes.len() > MAX_ASSET_METADATA {
        bytes = serde_json::to_vec(metadata)?;
    }
    if bytes.len() > MAX_ASSET_METADATA {
        bail!("Updated asset metadata would exceed 64 KiB");
    }
    Ok(bytes)
}

#[derive(Clone, Debug)]
pub struct AssetUse {
    pub root: PathBuf,
    pub id: String,
}

/// One bounded I/O worker; bookkeeping never blocks page input/rendering.
pub struct UsageWorker {
    requests: std::sync::mpsc::SyncSender<(AssetUse, u64)>,
    replies: std::sync::mpsc::Receiver<Result<(), String>>,
}
impl UsageWorker {
    pub fn start() -> Option<Self> {
        let (requests, pending) = std::sync::mpsc::sync_channel::<(AssetUse, u64)>(64);
        let (completed, replies) = std::sync::mpsc::sync_channel(64);
        std::thread::Builder::new()
            .name("dpdf-asset-use".into())
            .spawn(move || {
                while let Ok((asset, used_at)) = pending.recv() {
                    let result = record_use_at(&asset.root, &asset.id, used_at)
                        .map(|_| ())
                        .map_err(|error| format!("{error:#}"));
                    if completed.send(result).is_err() {
                        break;
                    }
                }
            })
            .ok()?;
        Some(Self { requests, replies })
    }

    pub fn record(&self, asset: AssetUse) -> Result<()> {
        self.requests
            .try_send((asset, timestamp()))
            .context("Asset usage worker is busy or unavailable")
    }

    pub fn poll_error(&self) -> Option<String> {
        while let Ok(result) = self.replies.try_recv() {
            if let Err(error) = result {
                return Some(error);
            }
        }
        None
    }
}

const METADATA_LOCK_WAIT: Duration = Duration::from_secs(5);
static METADATA_WRITERS: Mutex<VecDeque<(PathBuf, Arc<()>)>> = Mutex::new(VecDeque::new());
static METADATA_WRITERS_CHANGED: Condvar = Condvar::new();

struct MetadataTurn(Arc<()>);

impl MetadataTurn {
    fn acquire(asset: PathBuf, wait: Duration) -> Result<Self> {
        let turn = Self(Arc::new(()));
        let mut writers = METADATA_WRITERS.lock().unwrap();
        writers.push_back((asset.clone(), Arc::clone(&turn.0)));
        // A writer that has just finished cannot get ahead of an existing
        // waiter for this asset, even when it immediately starts another write.
        let (writers, timeout) = METADATA_WRITERS_CHANGED
            .wait_timeout_while(writers, wait, |writers| {
                writers
                    .iter()
                    .find(|(path, _)| path == &asset)
                    .is_some_and(|(_, next)| !Arc::ptr_eq(next, &turn.0))
            })
            .unwrap();
        drop(writers);
        if timeout.timed_out() {
            bail!("Asset metadata is locked or unavailable: timed out waiting for another writer");
        }
        Ok(turn)
    }
}

impl Drop for MetadataTurn {
    fn drop(&mut self) {
        METADATA_WRITERS
            .lock()
            .unwrap()
            .retain(|(_, queued)| !Arc::ptr_eq(queued, &self.0));
        METADATA_WRITERS_CHANGED.notify_all();
    }
}

struct MetadataLock {
    // Drop the file lock before admitting the next writer.
    _file: std::fs::File,
    _turn: MetadataTurn,
}

fn metadata_lock(root: &Path, id: &str) -> Result<MetadataLock> {
    validate_id(id)?;
    let asset = root.join(id);
    let key = asset
        .canonicalize()
        .context("Resolve asset metadata lock directory")?;
    let started = Instant::now();
    let turn = MetadataTurn::acquire(key, METADATA_LOCK_WAIT)?;
    let lock = std::fs::File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(asset.join("metadata.lock"))
        .context("Open asset metadata lock")?;
    // Metadata flushes may briefly contend on Windows. These writes run on I/O
    // workers; retain a bounded wait without rejecting a legitimate slow writer.
    loop {
        match lock.try_lock() {
            Ok(()) => {
                return Ok(MetadataLock {
                    _file: lock,
                    _turn: turn,
                });
            }
            Err(std::fs::TryLockError::WouldBlock) if started.elapsed() < METADATA_LOCK_WAIT => {
                std::thread::sleep(Duration::from_millis(5));
            }
            Err(error) => {
                #[cfg(test)]
                eprintln!(
                    "metadata lock failed after {} ms: {error:?}",
                    started.elapsed().as_millis()
                );
                return Err(anyhow::anyhow!(
                    "Asset metadata is locked or unavailable: {error}"
                ));
            }
        }
    }
}

fn record_use_at(root: &Path, id: &str, used_at: u64) -> Result<Asset> {
    let _lock = metadata_lock(root, id)?;
    let (mut asset, previous) = read_asset_metadata(root, id)?;
    // Concurrent/queued updates cannot move usage backwards or overwrite a new size.
    asset.last_used_at = Some(asset.last_used_at.unwrap_or(0).max(used_at));
    write_asset_update(
        &root.join(id).join("metadata.json"),
        &previous,
        &asset,
        &["last_used_at"],
    )?;
    Ok(asset)
}

pub fn save_size(
    root: &Path,
    id: &str,
    width: f32,
    height: f32,
    aspect_locked: bool,
) -> Result<Asset> {
    let _lock = metadata_lock(root, id)?;
    let (mut asset, previous) = read_asset_metadata(root, id)?;
    validate_preferred(
        asset.pixels,
        PreferredSize {
            width_mm: width,
            height_mm: height,
            aspect_locked,
        },
    )?;
    asset.preferred_width_mm = width;
    asset.preferred_height_mm = height;
    asset.aspect_locked = aspect_locked;
    write_asset_update(
        &root.join(id).join("metadata.json"),
        &previous,
        &asset,
        &["preferred_width_mm", "preferred_height_mm", "aspect_locked"],
    )?;
    Ok(asset)
}

fn validate_preferred(pixels: (u32, u32), size: PreferredSize) -> Result<()> {
    validate_size(size.width_mm, size.height_mm)?;
    if size.aspect_locked {
        let ratio = pixels.0 as f32 / pixels.1 as f32;
        if (size.width_mm / size.height_mm / ratio - 1.0).abs() > 0.01 {
            bail!("Preferred size must preserve the image aspect ratio while locked");
        }
    }
    Ok(())
}

pub struct LibraryScan {
    pub assets: Vec<Asset>,
    pub warnings: Vec<String>,
}

pub fn scan(root: &Path) -> Result<LibraryScan> {
    let entries = match std::fs::read_dir(root) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(LibraryScan {
                assets: vec![],
                warnings: vec![],
            });
        }
        entries => entries.with_context(|| format!("Read mark library {}", root.display()))?,
    };
    let mut assets = Vec::new();
    let mut warnings = Vec::new();
    for entry in entries {
        let entry = entry?;
        let id = entry.file_name().to_string_lossy().into_owned();
        if !entry.file_type()?.is_dir() || validate_id(&id).is_err() {
            continue;
        }
        // Broken or future-format assets must be reported, never silently overwritten.
        match load(root, &id) {
            Ok(asset) => assets.push(asset),
            Err(error) => warnings.push(format!("Read local asset {id}: {error:#}")),
        }
    }
    assets.sort_by(|a, b| {
        a.name
            .to_lowercase()
            .cmp(&b.name.to_lowercase())
            .then_with(|| a.id.cmp(&b.id))
    });
    Ok(LibraryScan { assets, warnings })
}

pub fn list(root: &Path) -> Result<Vec<Asset>> {
    let scan = scan(root)?;
    if !scan.warnings.is_empty() {
        bail!(
            "{}",
            scan.warnings
                .iter()
                .take(3)
                .cloned()
                .collect::<Vec<_>>()
                .join("; ")
        );
    }
    Ok(scan.assets)
}

pub fn default_root() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("DPDF_DATA_DIR") {
        return Some(PathBuf::from(path).join("marks"));
    }
    #[cfg(target_os = "windows")]
    let directory = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    #[cfg(not(target_os = "windows"))]
    let directory = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share")));
    directory.map(|p| p.join("dPDF/marks"))
}

/// Development interface for exercising assets before the cleanup/placement UI is complete.
pub fn run_cli(mut args: impl Iterator<Item = std::ffi::OsString>) -> Result<()> {
    let action = args.next().context("--marks list|import|size|clean")?;
    let mut next = || args.next().context("Missing mark argument");
    let result = match action.to_string_lossy().as_ref() {
        "clean" => {
            let source = PathBuf::from(next()?);
            let destination = PathBuf::from(next()?);
            let settings_path = args.next().map(PathBuf::from);
            if let Some(path) = &settings_path {
                crate::storage::ensure_separate_output(&destination, &[path])?;
            }
            let settings = read_settings(settings_path)?;
            clean_copy(&source, &destination, &settings)?;
            serde_json::json!({"cleaned": destination})
        }
        "list" => {
            let root = args
                .next()
                .map(PathBuf::from)
                .or_else(default_root)
                .context("Choose a local library directory")?;
            serde_json::to_value(list(&root)?)?
        }
        "import" => {
            let source = PathBuf::from(next()?);
            let name = next()?.to_string_lossy().into_owned();
            let kind = match next()?.to_string_lossy().as_ref() {
                "signature" => MarkKind::Signature,
                "stamp" => MarkKind::Stamp,
                "initials" => MarkKind::Initials,
                "other" => MarkKind::Other,
                _ => bail!("Mark type must be signature, stamp, initials or other"),
            };
            let root = args
                .next()
                .map(PathBuf::from)
                .or_else(default_root)
                .context("Choose a local library directory")?;
            let settings = read_settings(args.next().map(PathBuf::from))?;
            serde_json::to_value(import(&root, &source, name, kind, settings)?)?
        }
        "size" => {
            let id = next()?.to_string_lossy().into_owned();
            let width = next()?.to_string_lossy().parse()?;
            let height = next()?.to_string_lossy().parse()?;
            let root = args
                .next()
                .map(PathBuf::from)
                .or_else(default_root)
                .context("Choose a local library directory")?;
            let locked = match args.next().as_deref().and_then(|s| s.to_str()) {
                None | Some("locked") => true,
                Some("free") => false,
                _ => bail!("Aspect option must be locked or free"),
            };
            serde_json::to_value(save_size(&root, &id, width, height, locked)?)?
        }
        _ => bail!(
            "--marks list [LIBRARY] | import IMAGE NAME TYPE [LIBRARY] [SETTINGS.json] | size ID WIDTH_MM HEIGHT_MM [LIBRARY] [locked|free] | clean IMAGE OUTPUT.png [SETTINGS.json]"
        ),
    };
    println!("{}", serde_json::to_string_pretty(&result)?);
    Ok(())
}

fn read_settings(path: Option<PathBuf>) -> Result<Cleanup> {
    const MAX_SETTINGS: usize = 65_536;
    let Some(path) = path else {
        return Ok(Cleanup::default());
    };
    let mut bytes = Vec::new();
    let (file, _) = crate::storage::open_regular_input(&path, "Mark input")?;
    file.take(MAX_SETTINGS as u64 + 1).read_to_end(&mut bytes)?;
    if bytes.len() > MAX_SETTINGS {
        bail!("Cleanup settings are too large");
    }
    Ok(serde_json::from_slice(&bytes)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suggested_white_level_removes_shaded_photo_paper_but_keeps_ink() {
        // Off-white paper that darkens to the right, like a phone photo, with dark and pale ink.
        let mut photo = RgbaImage::new(400, 160);
        for (x, y, pixel) in photo.enumerate_pixels_mut() {
            let shade = 232 - (x * 20 / 400) as u8 - ((x * 7 + y * 13) % 5) as u8;
            *pixel = Rgba([shade, shade - 2, shade - 8, 255]);
            if (60..340).contains(&x) && (70..80).contains(&y) {
                *pixel = Rgba([20, 30, 120, 255]);
            }
            if (60..340).contains(&x) && (100..110).contains(&y) {
                *pixel = Rgba([120, 160, 230, 255]);
            }
        }
        let image = DynamicImage::ImageRgba8(photo);
        let white = suggested_white_level(&image);
        assert!((170..=200).contains(&white), "{white}");
        let settings = Cleanup {
            white_level: white,
            ..Cleanup::default()
        };
        let cleaned = cleanup(&image, &settings).unwrap();
        let paper = [
            (5, 5),
            (395, 5),
            (5, 155),
            (395, 155),
            (200, 40),
            (390, 130),
        ];
        assert!(
            paper
                .iter()
                .all(|&(x, y)| cleaned.get_pixel(x, y).0[3] == 0)
        );
        assert!(cleaned.get_pixel(200, 75).0[3] > 200);
        assert!(cleaned.get_pixel(200, 105).0[3] > 0);
        // The 245 default leaves that paper visible, which is why imports use the suggestion.
        let default = cleanup(&image, &Cleanup::default()).unwrap();
        assert!(paper.iter().all(|&(x, y)| default.get_pixel(x, y).0[3] > 0));
    }

    #[test]
    fn suggested_white_level_keeps_default_for_clean_or_transparent_images() {
        let mut scan = RgbaImage::from_pixel(300, 120, Rgba([255, 255, 255, 255]));
        for x in 40..260 {
            scan.put_pixel(x, 60, Rgba([0, 0, 0, 255]));
        }
        assert_eq!(suggested_white_level(&DynamicImage::ImageRgba8(scan)), 245);
        let mut cut_out = RgbaImage::from_pixel(300, 120, Rgba([200, 200, 200, 0]));
        for x in 40..260 {
            cut_out.put_pixel(x, 60, Rgba([0, 0, 0, 255]));
        }
        assert_eq!(
            suggested_white_level(&DynamicImage::ImageRgba8(cut_out)),
            245
        );
        // A large pale stamp must not be mistaken for paper.
        let mut stamp = RgbaImage::from_pixel(200, 200, Rgba([245, 245, 245, 255]));
        for (x, y, pixel) in stamp.enumerate_pixels_mut() {
            let distance = ((x as i32 - 100).pow(2) + (y as i32 - 100).pow(2)) as f32;
            if (60.0..90.0).contains(&distance.sqrt()) {
                *pixel = Rgba([120, 160, 230, 255]);
            }
        }
        assert!(suggested_white_level(&DynamicImage::ImageRgba8(stamp)) >= 235);
        assert_eq!(
            suggested_white_level(&DynamicImage::ImageRgba8(RgbaImage::new(4, 4))),
            245
        );
    }

    #[test]
    fn border_strips_cover_each_border_pixel_exactly_once() {
        for (width, height) in [(8, 8), (8, 200), (200, 8), (39, 41), (400, 163)] {
            let mut visits = vec![0u32; (width * height) as usize];
            for strip in border_strips(width, height) {
                for y in strip.y..strip.y + strip.height {
                    for x in strip.x..strip.x + strip.width {
                        visits[(y * width + x) as usize] += 1;
                    }
                }
            }
            let (band_x, band_y) = ((width / 20).max(1), (height / 20).max(1));
            for y in 0..height {
                for x in 0..width {
                    let border =
                        x < band_x || x >= width - band_x || y < band_y || y >= height - band_y;
                    assert_eq!(
                        visits[(y * width + x) as usize],
                        u32::from(border),
                        "{width}x{height} at {x},{y}"
                    );
                }
            }
        }
    }

    /// A 100x100 image with a black interior and 1,900 unique border pixels. The first
    /// `count` border pixels in row order, corners included, are `first`; the rest are `rest`.
    fn bordered(count: usize, first: Rgba<u8>, rest: Rgba<u8>) -> DynamicImage {
        let mut image = RgbaImage::from_pixel(100, 100, Rgba([0, 0, 0, 255]));
        image
            .enumerate_pixels_mut()
            .filter(|(x, y, _)| !(5..95).contains(x) || !(5..95).contains(y))
            .enumerate()
            .for_each(|(index, (_, _, pixel))| *pixel = if index < count { first } else { rest });
        DynamicImage::ImageRgba8(image)
    }

    #[test]
    fn suggested_white_level_thresholds_count_corners_once() {
        let paper = Rgba([210, 205, 200, 255]);
        let clear = Rgba([0, 0, 0, 0]);
        // Exactly half of the unique border is enough; one pixel less keeps the default.
        assert_eq!(suggested_white_level(&bordered(950, paper, clear)), 192);
        assert_eq!(suggested_white_level(&bordered(949, paper, clear)), 245);
        // Alpha 128 counts as paper, 127 does not.
        let alpha = |alpha| bordered(1900, Rgba([200, 200, 200, alpha]), clear);
        assert_eq!(suggested_white_level(&alpha(128)), 192);
        assert_eq!(suggested_white_level(&alpha(127)), 245);
        // The darkest tenth is ignored; one more dark pixel reaches the lower limit.
        let ink = Rgba([0, 0, 0, 255]);
        assert_eq!(suggested_white_level(&bordered(190, ink, paper)), 192);
        assert_eq!(suggested_white_level(&bordered(191, ink, paper)), 170);
    }

    #[test]
    fn suggested_white_level_respects_minimum_dimensions() {
        for (width, height, expected) in [
            (1, 1, 245),
            (7, 100, 245),
            (100, 7, 245),
            (8, 8, 192),
            (8, 100, 192),
            (100, 8, 192),
        ] {
            let image = RgbaImage::from_pixel(width, height, Rgba([200, 200, 200, 255]));
            assert_eq!(
                suggested_white_level(&DynamicImage::ImageRgba8(image)),
                expected,
                "{width}x{height}"
            );
        }
    }

    #[test]
    fn suggested_white_level_scales_every_channel_layout_like_a_full_conversion() {
        let deep = DynamicImage::ImageRgba16(image::ImageBuffer::from_fn(123, 87, |x, y| {
            let shade = (48_000 + x * 41 + y * 23) as u16;
            let alpha = if (x + y) % 3 == 0 { 32_000 } else { 65_535 };
            Rgba([shade, shade - 700, shade - 1_900, alpha])
        }));
        for image in [
            DynamicImage::ImageLuma8(deep.to_luma8()),
            DynamicImage::ImageLumaA8(deep.to_luma_alpha8()),
            DynamicImage::ImageRgb8(deep.to_rgb8()),
            DynamicImage::ImageLuma16(deep.to_luma16()),
            DynamicImage::ImageLumaA16(deep.to_luma_alpha16()),
            DynamicImage::ImageRgb16(deep.to_rgb16()),
            deep,
        ] {
            let white = suggested_white_level(&image);
            assert!((171..245).contains(&white), "{:?}: {white}", image.color());
            assert_eq!(
                white,
                suggested_white_level(&DynamicImage::ImageRgba8(image.to_rgba8())),
                "{:?}",
                image.color()
            );
        }
    }

    #[test]
    fn missing_mark_library_is_empty_but_unreadable_roots_are_errors() {
        let temporary = tempfile::tempdir().unwrap();
        let root = temporary.path().join("marks");
        let empty = scan(&root).unwrap();
        assert!(empty.assets.is_empty() && empty.warnings.is_empty());
        std::fs::write(&root, b"regular file").unwrap();
        assert!(
            scan(&root)
                .err()
                .unwrap()
                .to_string()
                .contains("Read mark library")
        );

        #[cfg(unix)]
        {
            let looped = temporary.path().join("loop");
            std::os::unix::fs::symlink("loop", &looped).unwrap();
            assert!(
                scan(&looped)
                    .err()
                    .unwrap()
                    .to_string()
                    .contains("Read mark library")
            );
        }
    }

    #[test]
    fn concurrent_usage_and_size_updates_preserve_assets_and_future_metadata() {
        use std::sync::{Arc, Barrier};
        let temporary = tempfile::tempdir().unwrap();
        let root = temporary.path().join("library");
        let source = source_from_rgba(8, 4, vec![80; 8 * 4 * 4]).unwrap();
        let asset = import_snapshot(
            &root,
            &source,
            ImportOptions {
                name: "Usage fixture".into(),
                kind: MarkKind::Stamp,
                notes: "Retained notes".into(),
                preferred_size: Some(PreferredSize {
                    width_mm: 30.0,
                    height_mm: 15.0,
                    aspect_locked: true,
                }),
                cleanup: Cleanup::default(),
            },
        )
        .unwrap();
        let files = ["original", "cleaned.png", "thumbnail.png"];
        let before: Vec<_> = files
            .iter()
            .map(|name| std::fs::read(root.join(&asset.id).join(name)).unwrap())
            .collect();
        assert!(load(&root, &asset.id).unwrap().last_used_at.is_none());
        let barrier = Arc::new(Barrier::new(2));
        let now = timestamp();
        let started = std::time::Instant::now();
        let size_thread = {
            let (root, id, barrier) = (root.clone(), asset.id.clone(), barrier.clone());
            std::thread::spawn(move || {
                barrier.wait();
                let mut trace = Vec::new();
                for step in 1..=16 {
                    let begin = std::time::Instant::now();
                    let width = 30.0 + step as f32;
                    let result = save_size(&root, &id, width, width / 2.0, true);
                    trace.push((
                        step,
                        begin.duration_since(started).as_millis(),
                        begin.elapsed().as_millis(),
                    ));
                    if let Err(error) = result {
                        return (trace, Err(format!("{error:#}")));
                    }
                }
                (trace, Ok(()))
            })
        };
        let usage_thread = {
            let (root, id) = (root.clone(), asset.id.clone());
            std::thread::spawn(move || {
                barrier.wait();
                let mut trace = Vec::new();
                for step in 1..=16 {
                    let begin = std::time::Instant::now();
                    let result = record_use_at(&root, &id, now + step);
                    trace.push((
                        step,
                        begin.duration_since(started).as_millis(),
                        begin.elapsed().as_millis(),
                    ));
                    if let Err(error) = result {
                        return (trace, Err(format!("{error:#}")));
                    }
                }
                (trace, Ok(()))
            })
        };
        let size = size_thread.join().unwrap();
        let usage = usage_thread.join().unwrap();
        eprintln!("metadata writers (step, start_ms, duration_ms): size={size:?}; usage={usage:?}");
        assert!(
            size.1.is_ok() && usage.1.is_ok(),
            "metadata writers (step, start_ms, duration_ms): size={size:?}; usage={usage:?}"
        );
        // An older queued event cannot roll back a newer usage time.
        record_use_at(&root, &asset.id, now + 1).unwrap();
        let stored = load(&root, &asset.id).unwrap();
        assert_eq!(stored.last_used_at, Some(now + 16));
        assert_eq!(
            (stored.preferred_width_mm, stored.preferred_height_mm),
            (46.0, 23.0)
        );
        assert_eq!(stored.notes, "Retained notes");
        for (name, bytes) in files.iter().zip(before) {
            assert_eq!(
                std::fs::read(root.join(&asset.id).join(name)).unwrap(),
                bytes
            );
        }
        let metadata = root.join(&asset.id).join("metadata.json");
        let mut future: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&metadata).unwrap()).unwrap();
        future["schema_version"] = 999.into();
        let bytes = serde_json::to_vec(&future).unwrap();
        std::fs::write(&metadata, &bytes).unwrap();
        assert!(record_use_at(&root, &asset.id, now + 100).is_err());
        assert_eq!(std::fs::read(metadata).unwrap(), bytes);
    }

    #[test]
    fn metadata_timeout_releases_its_place_without_blocking_other_assets() {
        let temp = tempfile::tempdir().unwrap();
        let asset = temp.path().join("first");
        let held = MetadataTurn::acquire(asset.clone(), METADATA_LOCK_WAIT).unwrap();
        assert!(MetadataTurn::acquire(asset.clone(), Duration::ZERO).is_err());
        let other = MetadataTurn::acquire(temp.path().join("second"), Duration::ZERO).unwrap();
        drop(held);
        let next = MetadataTurn::acquire(asset, Duration::ZERO).unwrap();
        drop((next, other));
    }

    #[test]
    fn metadata_writers_acquire_the_same_asset_in_arrival_order() {
        let temporary = tempfile::tempdir().unwrap();
        let root = temporary.path();
        let id = "asset-ordered-writers";
        std::fs::create_dir(root.join(id)).unwrap();
        let key = root.join(id).canonicalize().unwrap();
        let held = metadata_lock(root, id).unwrap();
        let (arrivals, order) = std::sync::mpsc::channel();
        std::thread::scope(|scope| {
            for position in 1..=2 {
                let arrivals = arrivals.clone();
                scope.spawn(move || {
                    let _held = metadata_lock(root, id).unwrap();
                    arrivals.send(position).unwrap();
                });
                let started = Instant::now();
                while METADATA_WRITERS
                    .lock()
                    .unwrap()
                    .iter()
                    .filter(|(path, _)| path == &key)
                    .count()
                    <= position
                {
                    assert!(started.elapsed() < METADATA_LOCK_WAIT);
                    std::thread::sleep(Duration::from_millis(1));
                }
            }
            drop(held);
            let _held = metadata_lock(root, id).unwrap();
            arrivals.send(3).unwrap();
        });
        drop(arrivals);
        assert_eq!(order.into_iter().collect::<Vec<_>>(), [1, 2, 3]);
    }

    #[test]
    fn metadata_lock_waits_for_brief_contention_and_refuses_persistent_locks() {
        let temporary = tempfile::tempdir().unwrap();
        let root = temporary.path();
        let id = "asset-lock-fixture";
        std::fs::create_dir(root.join(id)).unwrap();
        let held = std::fs::File::create(root.join(id).join("metadata.lock")).unwrap();
        held.try_lock().unwrap();
        let (ready, waiting) = std::sync::mpsc::channel();
        let waiter_root = root.to_path_buf();
        let waiter = std::thread::spawn(move || {
            ready.send(()).unwrap();
            metadata_lock(&waiter_root, id)
        });
        waiting.recv().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(1300));
        drop(held);
        let acquired = waiter.join().unwrap().unwrap();
        // The lock is still held: a second writer must eventually return an error.
        assert!(metadata_lock(root, id).is_err());
        drop(acquired);
        assert!(metadata_lock(root, id).is_ok());
    }

    #[test]
    fn clipboard_snapshot_is_lossless_rgba_and_rejects_invalid_buffer_dimensions() {
        let pixels = vec![0, 0, 255, 128, 255, 0, 0, 255];
        let source = source_from_rgba(2, 1, pixels.clone()).unwrap();
        assert_eq!(source.image.to_rgba8().as_raw(), &pixels);
        assert_eq!(
            crate::imaging::decode(&source.original)
                .unwrap()
                .0
                .to_rgba8()
                .into_raw(),
            pixels
        );
        assert!(source_from_rgba(0, 1, vec![]).is_err());
        assert!(source_from_rgba(1, 1, vec![0; 5]).is_err());
        assert!(source_from_rgba(10_000, 10_000, vec![]).is_err());
    }

    #[test]
    fn preview_snapshot_survives_disk_changes_and_imports_its_selected_physical_size() {
        let temporary = tempfile::tempdir().unwrap();
        let path = temporary.path().join("source.png");
        let original = png(RgbaImage::from_pixel(8, 4, Rgba([10, 30, 150, 255]))).unwrap();
        std::fs::write(&path, &original).unwrap();
        let snapshot = read_image(&path).unwrap();
        std::fs::write(&path, b"changed after preview").unwrap();
        let root = temporary.path().join("library");
        let asset = import_snapshot(
            &root,
            &snapshot,
            ImportOptions {
                name: "Snapshot stamp".into(),
                kind: MarkKind::Stamp,
                notes: "Fixture notes".into(),
                preferred_size: Some(PreferredSize {
                    width_mm: 30.0,
                    height_mm: 15.0,
                    aspect_locked: true,
                }),
                cleanup: Cleanup::default(),
            },
        )
        .unwrap();
        assert_eq!(
            std::fs::read(root.join(&asset.id).join("original")).unwrap(),
            original
        );
        let restored = load(&root, &asset.id).unwrap();
        assert_eq!(restored.preferred_width_mm, 30.0);
        assert_eq!(restored.preferred_height_mm, 15.0);
        assert_eq!(restored.notes, "Fixture notes");
        assert_eq!(std::fs::read(path).unwrap(), b"changed after preview");
    }

    #[test]
    fn white_cleanup_preserves_color_and_existing_alpha_without_a_white_fringe() {
        let image = RgbaImage::from_fn(4, 1, |x, _| {
            Rgba(match x {
                0 => [255, 255, 255, 255],
                1 => [0, 0, 0, 80],
                2 => [128, 128, 255, 255],
                _ => [200, 40, 40, 255],
            })
        });
        let result = cleanup(
            &DynamicImage::ImageRgba8(image.clone()),
            &Cleanup {
                white_level: 255,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(result.get_pixel(0, 0).0, [0, 0, 0, 0]);
        assert_eq!(result.get_pixel(1, 0).0, [0, 0, 0, 80]);
        assert_eq!(result.get_pixel(2, 0).0, [0, 0, 255, 127]);
        for x in 2..4 {
            let alpha = result.get_pixel(x, 0).0[3] as f32 / 255.0;
            for channel in 0..3 {
                let recomposited =
                    result.get_pixel(x, 0).0[channel] as f32 * alpha + 255.0 * (1.0 - alpha);
                assert!((recomposited - image.get_pixel(x, 0).0[channel] as f32).abs() <= 1.0);
            }
        }
    }

    #[test]
    fn crop_and_deskew_validate_bounds_and_keep_color_on_transparent_edges() {
        let source = DynamicImage::ImageRgba8(RgbaImage::from_pixel(10, 6, Rgba([255, 0, 0, 255])));
        let output = cleanup(
            &source,
            &Cleanup {
                deskew_degrees: 10.0,
                ..Default::default()
            },
        )
        .unwrap();
        assert!(output.width() > 10 && output.height() > 6);
        assert!(output.pixels().any(|p| p.0[3] > 0 && p.0[3] < 255));
        for pixel in output.pixels().filter(|p| p.0[3] > 0) {
            assert_eq!(&pixel.0[..3], &[255, 0, 0]);
        }
        assert!(
            cleanup(
                &source,
                &Cleanup {
                    crop: Some(Crop {
                        x: u32::MAX,
                        y: 0,
                        width: 2,
                        height: 1
                    }),
                    ..Default::default()
                }
            )
            .is_err()
        );
        assert!(
            cleanup(
                &source,
                &Cleanup {
                    deskew_degrees: f32::NAN,
                    ..Default::default()
                }
            )
            .is_err()
        );
        let white =
            DynamicImage::ImageRgba8(RgbaImage::from_pixel(2, 2, Rgba([255, 255, 255, 255])));
        assert!(cleanup(&white, &Cleanup::default()).is_err());
    }

    #[test]
    fn tall_marks_default_to_a_valid_proportional_size() {
        let pixels = (50, 400);
        let size = PreferredSize::for_image(pixels);
        assert!(size.aspect_locked);
        assert_eq!(size.width_mm, 12.5);
        assert_eq!(size.height_mm, 100.0);
        validate_preferred(pixels, size).unwrap();
    }

    #[test]
    fn size_and_usage_updates_preserve_additional_asset_metadata() {
        let temporary = tempfile::tempdir().unwrap();
        let root = temporary.path();
        let source = source_from_rgba(8, 4, vec![80; 8 * 4 * 4]).unwrap();
        let asset = import_snapshot(
            root,
            &source,
            ImportOptions {
                name: "Metadata fixture".into(),
                kind: MarkKind::Stamp,
                notes: String::new(),
                preferred_size: None,
                cleanup: Cleanup::default(),
            },
        )
        .unwrap();
        let path = root.join(&asset.id).join("metadata.json");
        let mut metadata = serde_json::to_value(&asset).unwrap();
        metadata["extra"] = serde_json::json!({
            "labels": ["archive", "original"], "padding": "", "serial": "large numeric serial"
        });
        metadata["cleanup"]["profile"] = serde_json::json!("gray stamp");
        let compact_length = serde_json::to_vec(&metadata).unwrap().len();
        metadata["extra"]["padding"] = "x".repeat(MAX_ASSET_METADATA - compact_length - 32).into();
        let serial = "18446744073709551617";
        let original = serde_json::to_string(&metadata)
            .unwrap()
            .replace("\"large numeric serial\"", serial);
        std::fs::write(&path, &original).unwrap();

        save_size(root, &asset.id, 30.0, 15.0, false).unwrap();
        record_use_at(root, &asset.id, 123).unwrap();

        let stored = load(root, &asset.id).unwrap();
        assert_eq!(
            (stored.preferred_width_mm, stored.preferred_height_mm),
            (30.0, 15.0)
        );
        assert!(!stored.aspect_locked);
        assert_eq!(stored.last_used_at, Some(123));
        let current = std::fs::read_to_string(path).unwrap();
        assert!(current.contains(serial));
        let original: serde_json::Value = serde_json::from_str(&original).unwrap();
        let current: serde_json::Value = serde_json::from_str(&current).unwrap();
        assert_eq!(current["extra"], original["extra"]);
        assert_eq!(current["cleanup"], original["cleanup"]);
    }

    #[test]
    fn library_preserves_original_and_persists_physical_size_without_pixel_assumptions() {
        let temporary = tempfile::tempdir().unwrap();
        let source = temporary.path().join("source.png");
        let bytes = png(RgbaImage::from_pixel(8, 4, Rgba([10, 30, 150, 255]))).unwrap();
        std::fs::write(&source, &bytes).unwrap();
        let root = temporary.path().join("library");
        let asset = import(
            &root,
            &source,
            "Test stamp".into(),
            MarkKind::Stamp,
            Cleanup::default(),
        )
        .unwrap();
        assert_eq!(
            std::fs::read(root.join(&asset.id).join("original")).unwrap(),
            bytes
        );
        assert_eq!(std::fs::read(&source).unwrap(), bytes);
        assert_eq!(asset.preferred_width_mm, 45.0);
        assert_eq!(asset.preferred_height_mm, 22.5);
        save_size(&root, &asset.id, 30.0, 15.0, true).unwrap();
        assert_eq!(load(&root, &asset.id).unwrap().preferred_width_mm, 30.0);
        assert_eq!(list(&root).unwrap().len(), 1);
        assert!(save_size(&root, &asset.id, f32::INFINITY, 15.0, true).is_err());
        assert!(load(&root, "asset-../escape").is_err());
        assert!(clean_copy(&source, &source, &Cleanup::default()).is_err());
        let metadata = root.join(&asset.id).join("metadata.json");
        assert!(save_size(&root, &asset.id, 30.0, 30.0, true).is_err());
        let mut future = serde_json::to_value(&asset).unwrap();
        future["schema_version"] = serde_json::json!(99);
        let future = serde_json::to_vec(&future).unwrap();
        std::fs::write(&metadata, &future).unwrap();
        assert!(load(&root, &asset.id).is_err());
        assert_eq!(std::fs::read(&metadata).unwrap(), future);
        let good = import(
            &root,
            &source,
            "Valid alongside future asset".into(),
            MarkKind::Other,
            Cleanup::default(),
        )
        .unwrap();
        let scan = scan(&root).unwrap();
        assert_eq!(scan.assets.len(), 1);
        assert_eq!(scan.assets[0].id, good.id);
        assert_eq!(scan.warnings.len(), 1);
        assert!(list(&root).is_err());
        assert_eq!(std::fs::read(metadata).unwrap(), future);
    }
}
