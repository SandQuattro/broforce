//! Synchronous PNG loading with stable, hot-reloadable image handles.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use bevy::asset::RenderAssetUsages;
use bevy::image::{CompressedImageFormats, ImageFormat, ImageSampler, ImageType};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

/// Returns a cache key for `path` that does not change when the file appears.
///
/// The longest existing ancestor directory is canonicalized and the remaining
/// components are appended to it, so symlinked roots such as macOS `/var` resolve
/// the same way before and after the file is created. A file name is never
/// resolved, so retargeting a symlinked file keeps its key.
pub fn normalize_asset_path(path: &Path) -> PathBuf {
    for ancestor in path.ancestors() {
        // The last ancestor of a relative path is empty and means the working directory.
        let probe = if ancestor.as_os_str().is_empty() {
            Path::new(".")
        } else {
            ancestor
        };
        if !probe.is_dir() {
            continue;
        }
        let (Ok(mut resolved), Ok(rest)) = (probe.canonicalize(), path.strip_prefix(ancestor))
        else {
            continue;
        };
        resolved.extend(rest.components());
        return resolved;
    }
    path.to_path_buf()
}

/// Decodes PNG bytes into a nearest-sampled sRGB image.
pub fn decode_png_bytes(bytes: &[u8]) -> Result<Image, String> {
    Image::from_buffer(
        bytes,
        ImageType::Format(ImageFormat::Png),
        CompressedImageFormats::NONE,
        true,
        ImageSampler::nearest(),
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    )
    .map_err(|err| err.to_string())
}

fn read_png(path: &Path) -> Result<Image, String> {
    let bytes = std::fs::read(path).map_err(|err| err.to_string())?;
    decode_png_bytes(&bytes)
}

/// The 2x2 magenta placeholder of a failed load.
fn fallback_image() -> Image {
    Image::new_fill(
        Extent3d {
            width: 2,
            height: 2,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        &[255, 0, 255, 255],
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    )
}

/// A cached image. `is_fallback` marks the placeholder of a failed load.
#[derive(Debug, Clone)]
pub struct CachedImage {
    pub handle: Handle<Image>,
    pub size: UVec2,
    pub is_fallback: bool,
}

/// PNG images keyed by normalized path. Each path owns exactly one handle.
#[derive(Resource, Default, Debug)]
pub struct PngAssetCache {
    entries: HashMap<PathBuf, CachedImage>,
}

impl PngAssetCache {
    /// Returns the cached image, decoding the file on first use. A missing or
    /// corrupt file yields a magenta placeholder owned by this path.
    pub fn load_png(&mut self, path: &Path, images: &mut Assets<Image>) -> CachedImage {
        let key = normalize_asset_path(path);
        if let Some(cached) = self.entries.get(&key) {
            return cached.clone();
        }
        let (image, is_fallback) = match read_png(&key) {
            Ok(image) => (image, false),
            Err(err) => {
                warn!("using a placeholder for {}: {err}", key.display());
                (fallback_image(), true)
            }
        };
        let cached = CachedImage {
            size: image.size(),
            handle: images.add(image),
            is_fallback,
        };
        self.entries.insert(key, cached.clone());
        cached
    }

    /// Re-decodes an already loaded file into its existing handle and returns the
    /// new size. The live texture stays untouched on error.
    pub fn reload_png(&mut self, path: &Path, images: &mut Assets<Image>) -> Result<UVec2, String> {
        let key = normalize_asset_path(path);
        let cached = self
            .entries
            .get_mut(&key)
            .ok_or_else(|| format!("{} was never loaded", key.display()))?;
        let decoded = read_png(&key)?;
        let size = decoded.size();
        let Some(mut image) = images.get_mut(&cached.handle) else {
            return Err(format!("the image of {} was removed", key.display()));
        };
        *image = decoded;
        cached.size = size;
        cached.is_fallback = false;
        Ok(size)
    }

    pub fn get(&self, path: &Path) -> Option<&CachedImage> {
        self.entries.get(&normalize_asset_path(path))
    }
}

/// A uniform grid of frames without margin or spacing, counted from the top left.
#[derive(Debug, Clone)]
pub struct SpriteSheet {
    pub image: Handle<Image>,
    pub tile_size: UVec2,
    pub columns: u32,
    pub rows: u32,
}

impl SpriteSheet {
    /// Pixel rectangle of a frame, suitable for `Sprite::rect`.
    pub fn frame_rect(&self, col: u32, row: u32) -> Rect {
        let min = (UVec2::new(col, row) * self.tile_size).as_vec2();
        Rect::from_corners(min, min + self.tile_size.as_vec2())
    }

    /// Pixel rectangle of the `idx`-th frame in row-major order.
    pub fn frame_rect_index(&self, idx: u32) -> Rect {
        let columns = self.columns.max(1);
        self.frame_rect(idx % columns, idx / columns)
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use bevy::image::ImageFilterMode;

    use super::*;

    const RED_1X1: &[u8] = &[
        0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44,
        0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1f,
        0x15, 0xc4, 0x89, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x44, 0x41, 0x54, 0x78, 0xda, 0x63, 0xf8,
        0xcf, 0xc0, 0xf0, 0x1f, 0x00, 0x05, 0x00, 0x01, 0xff, 0x56, 0xc7, 0x2f, 0x0d, 0x00, 0x00,
        0x00, 0x00, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
    ];
    const GREEN_3X2: &[u8] = &[
        0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44,
        0x52, 0x00, 0x00, 0x00, 0x03, 0x00, 0x00, 0x00, 0x02, 0x08, 0x06, 0x00, 0x00, 0x00, 0x9d,
        0x74, 0x66, 0x1a, 0x00, 0x00, 0x00, 0x0e, 0x49, 0x44, 0x41, 0x54, 0x78, 0xda, 0x63, 0x60,
        0xf8, 0x8f, 0x04, 0x91, 0x39, 0x00, 0x95, 0x84, 0x0b, 0xf5, 0xdc, 0xcf, 0xa9, 0x44, 0x00,
        0x00, 0x00, 0x00, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
    ];

    /// A per-test directory path under the system temp dir, removed on drop.
    /// It is not created up front.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> Self {
            let dir =
                std::env::temp_dir().join(format!("platformer-core-{}-{name}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            Self(dir)
        }

        fn write(&self, file: &str, bytes: &[u8]) -> PathBuf {
            fs::create_dir_all(&self.0).unwrap();
            let path = self.0.join(file);
            fs::write(&path, bytes).unwrap();
            path
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn pixels<'a>(images: &'a Assets<Image>, cached: &CachedImage) -> &'a [u8] {
        images
            .get(&cached.handle)
            .and_then(|image| image.data.as_deref())
            .expect("cached image has CPU data")
    }

    #[test]
    fn decode_png_bytes_keeps_pixels_and_samples_nearest() {
        let image = decode_png_bytes(RED_1X1).unwrap();
        assert_eq!(image.size(), UVec2::ONE);
        assert_eq!(image.data.as_deref(), Some(&[255, 0, 0, 255][..]));
        let ImageSampler::Descriptor(sampler) = &image.sampler else {
            panic!("expected an explicit sampler");
        };
        assert!(matches!(sampler.mag_filter, ImageFilterMode::Nearest));
        assert!(matches!(sampler.min_filter, ImageFilterMode::Nearest));
        assert_eq!(
            image.asset_usage,
            RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD
        );
    }

    #[test]
    fn decode_png_bytes_rejects_corrupt_input() {
        assert!(decode_png_bytes(b"not a png").is_err());
        assert!(decode_png_bytes(&RED_1X1[..40]).is_err());
    }

    #[test]
    fn load_png_caches_one_handle_per_path() {
        let dir = TempDir::new("cache");
        let path = dir.write("a.png", GREEN_3X2);
        let mut images = Assets::<Image>::default();
        let mut cache = PngAssetCache::default();
        assert!(cache.get(&path).is_none());

        let first = cache.load_png(&path, &mut images);
        let second = cache.load_png(&path, &mut images);

        assert_eq!(first.handle, second.handle);
        assert_eq!(first.size, UVec2::new(3, 2));
        assert!(!first.is_fallback);
        assert_eq!(images.len(), 1);
        assert_eq!(cache.get(&path).map(|c| &c.handle), Some(&first.handle));
    }

    #[test]
    fn missing_and_corrupt_files_get_their_own_magenta_fallback() {
        let dir = TempDir::new("fallback");
        let corrupt = dir.write("corrupt.png", b"garbage");
        let mut images = Assets::<Image>::default();
        let mut cache = PngAssetCache::default();

        let missing = cache.load_png(&dir.0.join("missing.png"), &mut images);
        let broken = cache.load_png(&corrupt, &mut images);

        assert_ne!(missing.handle, broken.handle);
        for fallback in [&missing, &broken] {
            assert!(fallback.is_fallback);
            assert_eq!(fallback.size, UVec2::splat(2));
            assert_eq!(pixels(&images, fallback), [255, 0, 255, 255].repeat(4));
        }
    }

    #[test]
    fn reload_png_replaces_pixels_behind_the_same_handle() {
        let dir = TempDir::new("reload");
        let path = dir.write("a.png", RED_1X1);
        let mut images = Assets::<Image>::default();
        let mut cache = PngAssetCache::default();
        let before = cache.load_png(&path, &mut images);

        dir.write("a.png", GREEN_3X2);
        assert_eq!(cache.reload_png(&path, &mut images), Ok(UVec2::new(3, 2)));

        let after = cache.get(&path).unwrap();
        assert_eq!(after.handle, before.handle);
        assert_eq!(after.size, UVec2::new(3, 2));
        assert_eq!(pixels(&images, after), [0, 255, 0, 255].repeat(6));
        assert_eq!(images.len(), 1);
    }

    #[test]
    fn missing_temp_file_recovers_in_place_and_survives_corrupt_reload() {
        // The directory does not exist yet: on macOS the path still has to
        // match after creation, when `/var` resolves to `/private/var`.
        let dir = TempDir::new("recover");
        let path = dir.0.join("late.png");
        let mut images = Assets::<Image>::default();
        let mut cache = PngAssetCache::default();
        let fallback = cache.load_png(&path, &mut images);
        assert!(fallback.is_fallback);

        dir.write("late.png", RED_1X1);
        let canonical = path.canonicalize().unwrap();
        assert_eq!(cache.reload_png(&canonical, &mut images), Ok(UVec2::ONE));

        let live = cache.get(&path).unwrap().clone();
        assert_eq!(live.handle, fallback.handle);
        assert!(!live.is_fallback);

        dir.write("late.png", b"half-written");
        assert!(cache.reload_png(&path, &mut images).is_err());
        let kept = cache.get(&path).unwrap();
        assert_eq!(kept.handle, live.handle);
        assert_eq!(kept.size, UVec2::ONE);
        assert!(!kept.is_fallback);
        assert_eq!(pixels(&images, kept), [255, 0, 0, 255]);
    }

    #[test]
    fn reload_png_rejects_a_path_that_was_never_loaded() {
        let dir = TempDir::new("unknown");
        let path = dir.write("a.png", RED_1X1);
        let mut images = Assets::<Image>::default();

        assert!(
            PngAssetCache::default()
                .reload_png(&path, &mut images)
                .is_err()
        );
        assert_eq!(images.len(), 0);
    }

    #[test]
    fn normalize_asset_path_is_stable_across_file_creation() {
        let dir = TempDir::new("normalize");
        let path = dir.0.join("nested").join("a.png");
        let before = normalize_asset_path(&path);

        fs::create_dir_all(dir.0.join("nested")).unwrap();
        fs::write(&path, RED_1X1).unwrap();

        assert_eq!(before, path.canonicalize().unwrap());
        assert_eq!(normalize_asset_path(&path), before);
    }

    #[cfg(unix)]
    #[test]
    fn retargeted_symlink_reloads_into_the_same_handle() {
        use std::os::unix::fs::symlink;

        let dir = TempDir::new("symlink");
        let red = dir.write("red.png", RED_1X1);
        let green = dir.write("green.png", GREEN_3X2);
        let link = dir.0.join("live.png");
        symlink(&red, &link).unwrap();
        let mut images = Assets::<Image>::default();
        let mut cache = PngAssetCache::default();
        let before = cache.load_png(&link, &mut images);

        fs::remove_file(&link).unwrap();
        symlink(&green, &link).unwrap();

        assert_eq!(cache.reload_png(&link, &mut images), Ok(UVec2::new(3, 2)));
        assert_eq!(cache.get(&link).unwrap().handle, before.handle);
    }

    #[test]
    fn normalize_asset_path_anchors_relative_paths_to_the_working_directory() {
        let cwd = std::env::current_dir().unwrap().canonicalize().unwrap();
        assert_eq!(
            normalize_asset_path(Path::new("no-such-dir/a.png")),
            cwd.join("no-such-dir/a.png")
        );
    }

    #[test]
    fn sprite_sheet_frame_rects_are_row_major_from_the_top_left() {
        let sheet = SpriteSheet {
            image: Handle::default(),
            tile_size: UVec2::new(16, 24),
            columns: 4,
            rows: 3,
        };
        assert_eq!(sheet.frame_rect(0, 0), Rect::new(0.0, 0.0, 16.0, 24.0));
        assert_eq!(sheet.frame_rect(2, 1), Rect::new(32.0, 24.0, 48.0, 48.0));
        assert_eq!(sheet.frame_rect_index(6), sheet.frame_rect(2, 1));
        assert_eq!(sheet.frame_rect_index(3), sheet.frame_rect(3, 0));
    }
}
