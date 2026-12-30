//! Takes the greys alone out of the files that hold them apart from the colours: a
//! screen without colours waits for nothing else, and is often on a slow processor.

// The decoder of WebP is written in C.
#![allow(unsafe_code)]

use std::ptr;
use std::slice;

use image::GrayImage;
use libwebp_sys::{
    VP8StatusCode, WEBP_CSP_MODE, WebPDecoderConfig, WebPFreeDecBuffer, WebPGetFeatures,
    WebPIDecode, WebPIDecoder, WebPIDelete, WebPIUpdate,
};
use zune_core::bytestream::ZCursor;
use zune_core::colorspace::ColorSpace;
use zune_core::options::DecoderOptions;
use zune_jpeg::JpegDecoder;

/// How many bytes of a file are read before asking again whether it is wanted.
const STEP: usize = 64 << 10;

/// A lossy file, what `WebPGetFeatures` calls it.
const LOSSY: i32 = 1;

/// A file that has its greys apart.
pub enum Greys<'a> {
    Jpeg(Box<JpegDecoder<ZCursor<&'a [u8]>>>),
    Webp(&'a [u8]),
}

impl<'a> Greys<'a> {
    pub fn of_jpeg(file: &'a [u8]) -> Option<Self> {
        let options = DecoderOptions::default()
            .set_strict_mode(false)
            .set_max_width(usize::MAX)
            .set_max_height(usize::MAX)
            .jpeg_set_out_colorspace(ColorSpace::Luma);
        let mut decoder = JpegDecoder::new_with_options(ZCursor::new(file), options);
        decoder.decode_headers().ok()?;
        let has_greys = matches!(
            decoder.input_colorspace(),
            Some(ColorSpace::YCbCr | ColorSpace::Luma)
        );
        has_greys.then(|| Self::Jpeg(Box::new(decoder)))
    }

    pub fn of_webp(file: &'a [u8]) -> Option<Self> {
        let mut features = WebPDecoderConfig::new().ok()?.input;
        // SAFETY: the pointer and the length are those of the file.
        let status = unsafe { WebPGetFeatures(file.as_ptr(), file.len(), &raw mut features) };
        let has_greys = status == VP8StatusCode::VP8_STATUS_OK
            && features.format == LOSSY
            && features.has_alpha == 0
            && features.has_animation == 0;
        has_greys.then_some(Self::Webp(file))
    }

    /// What they take in memory for a picture of so many pixels.
    pub fn bytes(&self, pixels: u64) -> u64 {
        match self {
            Self::Jpeg(_) => pixels,
            // The decoder has the colours as well, at half the size, before the greys
            // are taken from it.
            Self::Webp(_) => pixels * 5 / 2,
        }
    }

    /// `None` when the file is damaged, or not wanted any more.
    pub fn decode(self, is_wanted: &dyn Fn() -> bool) -> Option<GrayImage> {
        match self {
            Self::Jpeg(mut decoder) => {
                let greys = decoder.decode().ok()?;
                let (width, height) = decoder.dimensions()?;
                GrayImage::from_raw(width.try_into().ok()?, height.try_into().ok()?, greys)
            }
            Self::Webp(file) => Webp::open()?.decode(file, is_wanted),
        }
    }
}

/// A decoder of WebP, with the picture that it makes.
struct Webp {
    /// The decoder writes there: it does not move.
    config: Box<WebPDecoderConfig>,
    decoder: *mut WebPIDecoder,
}

impl Webp {
    fn open() -> Option<Self> {
        let mut config = Box::new(WebPDecoderConfig::new().ok()?);
        config.output.colorspace = WEBP_CSP_MODE::MODE_YUV;
        config.options.use_threads = 1;
        // SAFETY: there is no file yet, and the settings live as long as the decoder.
        let decoder = unsafe { WebPIDecode(ptr::null(), 0, &raw mut *config) };
        (!decoder.is_null()).then_some(Self { config, decoder })
    }

    fn decode(&mut self, file: &[u8], is_wanted: &dyn Fn() -> bool) -> Option<GrayImage> {
        let mut end = 0;
        loop {
            if !is_wanted() {
                return None;
            }
            end = file.len().min(end + STEP);
            // SAFETY: the decoder is given the same file each time, and more of it.
            match unsafe { WebPIUpdate(self.decoder, file.as_ptr(), end) } {
                VP8StatusCode::VP8_STATUS_OK => return self.greys(),
                VP8StatusCode::VP8_STATUS_SUSPENDED if end < file.len() => {}
                _ => return None,
            }
        }
    }

    fn greys(&self) -> Option<GrayImage> {
        let output = &self.config.output;
        let (width, height) = (
            u32::try_from(output.width).ok()?,
            u32::try_from(output.height).ok()?,
        );
        // SAFETY: the picture is whole, and in the layout that was asked for.
        let (greys, stride) = unsafe {
            let planes = output.u.YUVA;
            (
                slice::from_raw_parts(planes.y, planes.y_size),
                planes.y_stride,
            )
        };
        let rows = greys.chunks(usize::try_from(stride).ok()?);
        let rows = rows.flat_map(|row| &row[..width as usize]);
        GrayImage::from_raw(width, height, rows.map(|grey| whole(*grey)).collect())
    }
}

impl Drop for Webp {
    fn drop(&mut self) {
        // SAFETY: both were made with it, and nothing uses them after it.
        unsafe {
            WebPIDelete(self.decoder);
            WebPFreeDecBuffer(&raw mut self.config.output);
        }
    }
}

/// The greys of a film go from 16 to 235, and those of WebP with them.
fn whole(grey: u8) -> u8 {
    let above = u32::from(grey.saturating_sub(16));
    ((above * 255 + 109) / 219).min(255) as u8
}

#[cfg(test)]
mod tests {
    use image::{Rgb, RgbImage};
    use libwebp_sys::{WebPEncodeRGB, WebPFree};

    use super::*;

    fn webp(picture: &RgbImage) -> Vec<u8> {
        let (width, height) = (picture.width() as i32, picture.height() as i32);
        let mut file = ptr::null_mut();
        // SAFETY: the picture has three bytes for each pixel, and what is made of it is
        // copied before it is freed.
        unsafe {
            let pixels = picture.as_raw().as_ptr();
            let length = WebPEncodeRGB(pixels, width, height, 3 * width, 90.0, &raw mut file);
            let copy = slice::from_raw_parts(file, length).to_vec();
            WebPFree(file.cast());
            copy
        }
    }

    #[test]
    fn a_webp_page_has_its_greys_from_black_to_white() {
        let shade = |x: u32| (x / 32 * 85) as u8;
        let page = RgbImage::from_fn(127, 65, |x, _| Rgb([shade(x); 3]));
        let greys = Greys::of_webp(&webp(&page)).and_then(|it| it.decode(&|| true));
        let greys = greys.unwrap_or_default();
        assert_eq!(greys.dimensions(), (127, 65));
        for (x, _, pixel) in greys.enumerate_pixels() {
            // Where the shade changes, it is a little blurred.
            if (4..28).contains(&(x % 32)) {
                assert!(pixel.0[0].abs_diff(shade(x)) < 4, "{x}: {pixel:?}");
            }
        }
    }

    #[test]
    fn a_page_that_is_cut_or_that_nobody_wants_is_not_decoded() {
        let file = webp(&RgbImage::new(64, 64));
        let decode = |file: &[u8], is_wanted: bool| {
            Greys::of_webp(file).and_then(|it| it.decode(&|| is_wanted))
        };
        assert!(decode(&file, true).is_some());
        assert!(decode(&file[..file.len() - 9], true).is_none());
        assert!(decode(&file, false).is_none());
    }
}
