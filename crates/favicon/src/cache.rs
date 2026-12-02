//! On-disk favicon cache, byte-compatible with GNOME Authenticator.
//!
//! Reproduces the contract of upstream `Provider::favicon`
//! (`src/models/provider.rs`) and `ProviderImage::on_provider_image_changed`
//! (`src/widgets/providers/image.rs`), GPL-3.0-or-later:
//!
//! * the cache directory is `<user cache dir>/authenticator/favicons`;
//! * a provider's cache name is GLib base64 (standard alphabet, `=` padding,
//!   no line breaks) of `"{id}_{name with ' ' replaced by '_'}"`;
//! * raster icons are written as `{cache_name}_32x32` and `{cache_name}_96x96`
//!   PNGs (exact bilinear scale, aspect ratio not preserved) and the
//!   intermediate `{cache_name}` original is deleted afterwards;
//! * SVG icons are kept as `{cache_name}` and both sized names are symlinks
//!   pointing at it (copies on platforms without unprivileged symlinks);
//! * the provider's `image_uri` column stores the cache name, or
//!   [`INVALID_IMAGE_URI`] when fetching failed (the caller writes that).

use std::path::{Component, Path, PathBuf};

use anyhow::Context;
use url::Url;

use crate::{Error, Favicon, Scrapper};

/// Flatpak application ID of GNOME Authenticator.
pub const FLATPAK_APP_ID: &str = "com.belmoussaoui.Authenticator";

/// Value upstream stores in `providers.image_uri` when no icon could be fetched.
pub const INVALID_IMAGE_URI: &str = "invalid";

/// Icon sizes upstream caches, in pixels (square).
pub const ICON_SIZES: [u32; 2] = [32, 96];

/// `<user cache dir>/authenticator/favicons`.
///
/// Linux: `$XDG_CACHE_HOME` or `~/.cache`; macOS: `~/Library/Caches`;
/// Windows: `%LOCALAPPDATA%`.
#[must_use]
pub fn default_cache_dir() -> Option<PathBuf> {
    dirs::cache_dir().map(|dir| dir.join("authenticator").join("favicons"))
}

/// Favicon cache of the Flatpak build of GNOME Authenticator:
/// `~/.var/app/com.belmoussaoui.Authenticator/cache/authenticator/favicons`.
#[must_use]
pub fn flatpak_cache_dir() -> Option<PathBuf> {
    dirs::home_dir().map(|home| {
        home.join(".var")
            .join("app")
            .join(FLATPAK_APP_ID)
            .join("cache")
            .join("authenticator")
            .join("favicons")
    })
}

/// Cache name upstream derives for a provider; also the value stored in
/// `providers.image_uri` after a successful fetch.
///
/// ```
/// assert_eq!(
///     authenticator_favicon::cache_name(12, "GitLab Inc"),
///     "MTJfR2l0TGFiX0luYw=="
/// );
/// ```
#[must_use]
pub fn cache_name(provider_id: i64, provider_name: &str) -> String {
    let raw = format!("{provider_id}_{}", provider_name.replace(' ', "_"));
    // `glib::base64_encode` == RFC 4648 standard alphabet with padding.
    data_encoding::BASE64.encode(raw.as_bytes())
}

fn variant_name(cache_name: &str, size: u32) -> String {
    format!("{cache_name}_{size}x{size}")
}

/// Scrape `website` for its best favicon and store it in `cache_dir` using
/// upstream's file layout. Returns the cache name to store in `image_uri`.
///
/// `cache_dir` is created if missing.
///
/// # Errors
///
/// If `website` is not a URL, the page or icon cannot be downloaded, no
/// icon is found, the image cannot be decoded, or the files cannot be written.
pub async fn fetch_and_cache(
    website: &str,
    provider_id: i64,
    provider_name: &str,
    cache_dir: &Path,
) -> anyhow::Result<String> {
    let website_url =
        Url::parse(website).with_context(|| format!("invalid website {website:?}"))?;
    let scrapper = Scrapper::from_url(&website_url).await?;
    tracing::debug!("Found the following icons {scrapper:#?} for {provider_name}");

    let name = cache_name(provider_id, provider_name);
    let best = scrapper.find_best().await.ok_or(Error::NoResults)?;
    tracing::debug!("Largest favicon found is {best:#?}");

    tokio::fs::create_dir_all(cache_dir)
        .await
        .with_context(|| format!("creating {}", cache_dir.display()))?;
    store(best, &name, cache_dir).await?;
    Ok(name)
}

/// Write `favicon` into `cache_dir` under `name`, following upstream's layout.
pub(crate) async fn store(favicon: &Favicon, name: &str, cache_dir: &Path) -> anyhow::Result<()> {
    let cache_path = cache_dir.join(name);
    favicon.save(cache_path.clone()).await?;

    if favicon.metadata().format().is_svg() {
        // Upstream does not scale SVGs: it links both sizes to the original.
        for size in ICON_SIZES {
            link_or_copy(&cache_path, &cache_dir.join(variant_name(name, size))).await?;
        }
        return Ok(());
    }

    let original = cache_path.clone();
    let dir = cache_dir.to_path_buf();
    let owned_name = name.to_owned();
    let scaled = tokio::task::spawn_blocking(move || write_scaled(&original, &owned_name, &dir))
        .await
        .context("favicon scaling task panicked")?;
    // Upstream always ends with the original removed; on a decode failure it
    // leaked it, here it is cleaned up as well.
    let removed = tokio::fs::remove_file(&cache_path).await;
    scaled?;
    removed.with_context(|| format!("removing {}", cache_path.display()))?;
    Ok(())
}

/// Blocking: decode `original` and write the 32x32 and 96x96 PNG variants.
fn write_scaled(original: &Path, name: &str, cache_dir: &Path) -> anyhow::Result<()> {
    tracing::debug!("Creating scaled down variants for {}", original.display());
    let image = image::ImageReader::open(original)?
        .with_guessed_format()?
        .decode()
        .with_context(|| format!("decoding favicon {}", original.display()))?;
    for size in ICON_SIZES {
        // gdk_pixbuf::Pixbuf::scale_simple(.., Bilinear) == exact resize, triangle filter.
        let scaled = image.resize_exact(size, size, image::imageops::FilterType::Triangle);
        let path = cache_dir.join(variant_name(name, size));
        scaled
            .save_with_format(&path, image::ImageFormat::Png)
            .with_context(|| format!("writing {}", path.display()))?;
    }
    Ok(())
}

/// Largest image file accepted by [`store_custom_image`].
pub const MAX_CUSTOM_IMAGE_BYTES: u64 = 20 * 1024 * 1024;

/// Cache name for a user-chosen provider image.
///
/// Upstream (`providers/page.rs::save`) uses `base64(basename of the chosen file)`. Any
/// name works for GNOME Authenticator as long as the `{name}_32x32` / `{name}_96x96`
/// files exist, so this encodes `seed` instead. Characters other than ASCII letters,
/// digits and `_` are dropped first: base64 of those can never contain `/` (which would
/// point into a sub-directory) because none of them has its low six bits all set.
#[must_use]
pub fn custom_image_name(seed: &str) -> String {
    let clean: String = seed.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
    let raw = if clean.is_empty() { "custom".to_owned() } else { clean };
    data_encoding::BASE64.encode(raw.as_bytes())
}

/// Blocking: decode the image file `src` (PNG, JPEG, WebP, GIF, BMP or ICO) and write
/// upstream's `{name}_32x32` and `{name}_96x96` PNG files into `cache_dir`.
///
/// Unlike upstream, which stretches the image, it is centre-cropped to a square first.
///
/// # Errors
///
/// If `src` is larger than [`MAX_CUSTOM_IMAGE_BYTES`], is not a supported image, or
/// the files cannot be written.
pub fn store_custom_image(src: &Path, name: &str, cache_dir: &Path) -> anyhow::Result<()> {
    let len = std::fs::metadata(src).with_context(|| format!("reading {}", src.display()))?.len();
    anyhow::ensure!(len <= MAX_CUSTOM_IMAGE_BYTES, "the image is larger than 20 MB");
    let image = image::ImageReader::open(src)?
        .with_guessed_format()?
        .decode()
        .map_err(|e| {
            tracing::debug!("decoding {}: {e}", src.display());
            anyhow::anyhow!("this file is not an image this app can read (PNG, JPEG, WebP, GIF, BMP or ICO)")
        })?;
    std::fs::create_dir_all(cache_dir).with_context(|| format!("creating {}", cache_dir.display()))?;
    for size in ICON_SIZES {
        let scaled = image.resize_to_fill(size, size, image::imageops::FilterType::Lanczos3);
        let path = cache_dir.join(variant_name(name, size));
        scaled
            .save_with_format(&path, image::ImageFormat::Png)
            .with_context(|| format!("writing {}", path.display()))?;
    }
    Ok(())
}

/// Remove the cached variants of `name` from `cache_dir` (missing files are fine).
pub fn remove_cached(name: &str, cache_dir: &Path) {
    if name.is_empty() || name.contains('/') || name == INVALID_IMAGE_URI {
        return;
    }
    for size in ICON_SIZES {
        let _ = std::fs::remove_file(cache_dir.join(variant_name(name, size)));
    }
}

async fn link_or_copy(target: &Path, link: &Path) -> anyhow::Result<()> {
    // Upstream fails here if the link already exists (EEXIST), which turns a
    // re-fetch of an SVG icon into "invalid"; replace it instead.
    match tokio::fs::symlink_metadata(link).await {
        Ok(_) => tokio::fs::remove_file(link).await?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e.into()),
    }
    #[cfg(unix)]
    tokio::fs::symlink(target, link)
        .await
        .with_context(|| format!("linking {} -> {}", link.display(), target.display()))?;
    #[cfg(not(unix))]
    tokio::fs::copy(target, link)
        .await
        .with_context(|| format!("copying {} -> {}", target.display(), link.display()))?;
    Ok(())
}

/// Find the cached `{image_uri}_{size}x{size}` file in the first of `dirs`
/// that has it (pass ours first, then [`flatpak_cache_dir`]).
///
/// Returns `None` for [`INVALID_IMAGE_URI`], an empty URI, a URI that is not
/// a plain relative path (e.g. contains `..`), a size other than 32 or 96, or
/// when no directory contains the file. Upstream re-fetches when *either*
/// size is missing; callers wanting that behaviour should query both sizes.
#[must_use]
pub fn cached_icon(image_uri: &str, size: u32, dirs: &[PathBuf]) -> Option<PathBuf> {
    if image_uri.is_empty() || image_uri == INVALID_IMAGE_URI || !ICON_SIZES.contains(&size) {
        return None;
    }
    // Base64 names may contain '/', so only reject paths that could escape `dir`.
    if !Path::new(image_uri)
        .components()
        .all(|c| matches!(c, Component::Normal(_)))
    {
        return None;
    }
    let file_name = variant_name(image_uri, size);
    dirs.iter()
        .map(|dir| dir.join(&file_name))
        // `is_file` follows symlinks, so dangling SVG links are skipped.
        .find(|path| path.is_file())
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::*;
    use crate::{Format, Metadata};

    #[test]
    fn cache_name_matches_glib_base64() {
        // "12_GitLab_Inc" = 31 32 5f 47 69 74 4c 61 62 5f 49 6e 63
        // 313 25f 476 974 4c6 162 5f4 96e 63 -> MTJf R2l0 TGFi X0lu Yw==
        // Cross-checked with GLib.base64_encode(b"12_GitLab_Inc") via PyGObject.
        assert_eq!(cache_name(12, "GitLab Inc"), "MTJfR2l0TGFiX0luYw==");
        // Every space is replaced, not only the first one.
        assert_eq!(
            cache_name(1, "a b c"),
            data_encoding::BASE64.encode(b"1_a_b_c")
        );
        // Standard alphabet (not URL-safe): GLib emits '+' and '/'.
        assert_eq!(data_encoding::BASE64.encode(b"\xfb\xff_x"), "+/9feA==");
    }

    #[test]
    fn cache_dirs_have_upstream_suffix() {
        if let Some(dir) = default_cache_dir() {
            assert!(dir.ends_with(Path::new("authenticator").join("favicons")));
        }
        if let Some(dir) = flatpak_cache_dir() {
            assert!(dir.ends_with(Path::new(
                ".var/app/com.belmoussaoui.Authenticator/cache/authenticator/favicons"
            )));
        }
    }

    #[test]
    fn cached_icon_prefers_first_dir_and_rejects_bad_input() {
        let ours = tempfile::tempdir().unwrap();
        let flatpak = tempfile::tempdir().unwrap();
        let dirs = [ours.path().to_path_buf(), flatpak.path().to_path_buf()];
        let name = cache_name(3, "Example");

        assert_eq!(cached_icon(&name, 32, &dirs), None);

        let fp32 = flatpak.path().join(variant_name(&name, 32));
        std::fs::write(&fp32, b"x").unwrap();
        assert_eq!(cached_icon(&name, 32, &dirs), Some(fp32));
        assert_eq!(cached_icon(&name, 96, &dirs), None);

        let ours32 = ours.path().join(variant_name(&name, 32));
        std::fs::write(&ours32, b"x").unwrap();
        assert_eq!(cached_icon(&name, 32, &dirs), Some(ours32));

        assert_eq!(cached_icon(&name, 64, &dirs), None);
        assert_eq!(cached_icon(INVALID_IMAGE_URI, 32, &dirs), None);
        assert_eq!(cached_icon("", 32, &dirs), None);
        assert_eq!(cached_icon("../x", 32, &dirs), None);
        assert_eq!(cached_icon("/etc/x", 32, &dirs), None);
    }

    fn png_bytes(w: u32, h: u32) -> Vec<u8> {
        let img = image::RgbaImage::from_pixel(w, h, image::Rgba([200, 10, 10, 255]));
        let mut out = Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(img)
            .write_to(&mut out, image::ImageFormat::Png)
            .unwrap();
        out.into_inner()
    }

    fn assert_png_size(path: &Path, size: u32) {
        // Cache files carry no extension, so decode as PNG explicitly.
        let bytes = std::fs::read(path).unwrap();
        assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n", "{}", path.display());
        let img = image::load_from_memory_with_format(&bytes, image::ImageFormat::Png).unwrap();
        assert_eq!(
            (img.width(), img.height()),
            (size, size),
            "{}",
            path.display()
        );
    }

    #[tokio::test]
    async fn store_png_writes_scaled_variants_and_drops_original() {
        let dir = tempfile::tempdir().unwrap();
        let name = cache_name(7, "Png Site");
        // Non-square on purpose: upstream scales to exact squares.
        let favicon = Favicon::for_data(png_bytes(64, 48), Metadata::new(Format::Png));
        store(&favicon, &name, dir.path()).await.unwrap();

        assert!(!dir.path().join(&name).exists());
        for size in ICON_SIZES {
            assert_png_size(&dir.path().join(variant_name(&name, size)), size);
        }
    }

    #[tokio::test]
    async fn store_ico_converts_to_png() {
        let dir = tempfile::tempdir().unwrap();
        let name = cache_name(8, "Ico");
        let img = image::DynamicImage::ImageRgba8(image::RgbaImage::new(16, 16));
        let mut ico = Cursor::new(Vec::new());
        img.write_to(&mut ico, image::ImageFormat::Ico).unwrap();
        let favicon = Favicon::for_data(ico.into_inner(), Metadata::new(Format::Ico));
        store(&favicon, &name, dir.path()).await.unwrap();

        assert!(!dir.path().join(&name).exists());
        for size in ICON_SIZES {
            assert_png_size(&dir.path().join(variant_name(&name, size)), size);
        }
    }

    #[tokio::test]
    async fn store_svg_keeps_original_and_links_sizes() {
        let dir = tempfile::tempdir().unwrap();
        let name = cache_name(9, "Svg");
        let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"/>"#;
        let favicon = Favicon::for_data(svg.to_vec(), Metadata::new(Format::Svg));
        // Twice: a re-fetch must replace the existing links.
        store(&favicon, &name, dir.path()).await.unwrap();
        store(&favicon, &name, dir.path()).await.unwrap();

        let original = dir.path().join(&name);
        assert_eq!(std::fs::read(&original).unwrap(), svg);
        for size in ICON_SIZES {
            let variant = dir.path().join(variant_name(&name, size));
            assert_eq!(std::fs::read(&variant).unwrap(), svg);
            #[cfg(unix)]
            assert_eq!(std::fs::read_link(&variant).unwrap(), original);
            assert_eq!(
                cached_icon(&name, size, &[dir.path().to_path_buf()]),
                Some(variant)
            );
        }
    }

    #[tokio::test]
    async fn store_undecodable_raster_fails_and_cleans_up() {
        let dir = tempfile::tempdir().unwrap();
        let favicon = Favicon::for_data(b"not an image".to_vec(), Metadata::new(Format::Png));
        assert!(store(&favicon, "x", dir.path()).await.is_err());
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
    }

    #[test]
    fn fetch_and_cache_future_is_send() {
        fn assert_send<T: Send>(_: &T) {}
        let fut = fetch_and_cache("https://example.com", 1, "x", Path::new("."));
        assert_send(&fut);
    }

    #[tokio::test]
    async fn fetch_and_cache_rejects_non_url() {
        let dir = tempfile::tempdir().unwrap();
        assert!(
            fetch_and_cache("not a url", 1, "x", dir.path())
                .await
                .is_err()
        );
    }

    /// Network: hits the real site. Run with `cargo test -p authenticator-favicon -- --ignored`.
    #[tokio::test]
    #[ignore = "requires network access"]
    async fn fetch_and_cache_gitlab_gnome() {
        let dir = tempfile::tempdir().unwrap();
        let name = fetch_and_cache("https://gitlab.gnome.org", 12, "GNOME GitLab", dir.path())
            .await
            .unwrap();
        assert_eq!(name, cache_name(12, "GNOME GitLab"));
        let files: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        eprintln!("cached files: {files:?}");
        for size in ICON_SIZES {
            let path = cached_icon(&name, size, &[dir.path().to_path_buf()]).unwrap();
            eprintln!(
                "{} = {} bytes",
                path.display(),
                std::fs::metadata(&path).unwrap().len()
            );
        }
    }

    #[test]
    fn custom_image_name_never_contains_a_slash() {
        // Every 1–3 character string over the kept alphabet, plus junk that gets dropped.
        let alphabet: Vec<char> = ('a'..='z').chain('A'..='Z').chain('0'..='9').chain(['_']).collect();
        for &a in &alphabet {
            for &b in &alphabet {
                for c in [None, Some('_'), Some('z'), Some('9')] {
                    let seed: String = [Some(a), Some(b), c].into_iter().flatten().collect();
                    let n = custom_image_name(&format!("?>\u{ff}{seed}"));
                    assert!(!n.contains('/') && n != INVALID_IMAGE_URI, "{seed} -> {n}");
                }
            }
        }
        assert_eq!(custom_image_name("custom_7_1"), data_encoding::BASE64.encode(b"custom_7_1"));
        assert!(!custom_image_name("???").is_empty());
    }

    #[test]
    fn store_custom_image_writes_square_pngs_found_by_cached_icon() {
        let dir = tempfile::tempdir().unwrap();
        // A wide 60x20 JPEG: cropped to a square, not stretched.
        let src = dir.path().join("logo.jpg");
        image::RgbImage::from_pixel(60, 20, image::Rgb([200, 30, 30]))
            .save_with_format(&src, image::ImageFormat::Jpeg)
            .unwrap();
        let cache = dir.path().join("favicons");
        let name = custom_image_name("custom_7_1");
        store_custom_image(&src, &name, &cache).unwrap();
        for size in ICON_SIZES {
            let path = cached_icon(&name, size, std::slice::from_ref(&cache)).expect("variant written");
            let img = image::ImageReader::open(&path).unwrap().with_guessed_format().unwrap().decode().unwrap();
            assert_eq!((img.width(), img.height()), (size, size));
            assert!(std::fs::read(&path).unwrap().starts_with(b"\x89PNG"));
        }
        remove_cached(&name, &cache);
        assert!(cached_icon(&name, 32, std::slice::from_ref(&cache)).is_none());
    }

    #[test]
    fn store_custom_image_rejects_non_images() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("notes.txt");
        std::fs::write(&src, "hello").unwrap();
        let err = store_custom_image(&src, "x", dir.path()).unwrap_err();
        assert!(format!("{err:#}").contains("not an image"), "{err:#}");
    }
}
