//! Decodes the pictures, and brings them to their size on the screen. The
//! screentones of manga turn into stripes when a picture is made smaller by the
//! graphics card: here, every pixel of the page counts.

use std::io::Cursor;

use fast_image_resize::images::Image;
use fast_image_resize::{IntoImageView, PixelType, ResizeAlg, ResizeOptions, Resizer};
use image::codecs::jpeg::JpegEncoder;
use image::{
    DynamicImage, ExtendedColorType, GrayImage, ImageDecoder, ImageFormat, ImageReader, Limits,
};
use zune_core::bytestream::ZCursor;
use zune_core::colorspace::ColorSpace;
use zune_core::options::DecoderOptions;
use zune_jpeg::JpegDecoder;

use crate::room::{Place, Room};
use crate::shelf::Size;

/// In pixels, for the covers that are kept.
const COVER_WIDTH: u32 = 720;
/// Out of 100.
const COVER_QUALITY: u8 = 85;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("no page is {0} by {1} pixels")]
    Size(u32, u32),
    #[error("a picture of {0} by {1} pixels takes too much memory")]
    TooLarge(u32, u32),
    #[error("the picture cannot be decoded: {0}")]
    Decode(#[from] image::ImageError),
    #[error("the picture cannot be read: {0}")]
    Read(#[from] std::io::Error),
    #[error("the picture cannot be resized: {0}")]
    Resize(#[from] fast_image_resize::ResizeError),
}

/// One byte for each pixel when it is grey, three in colour, and four when it is
/// not opaque.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
    pixel: PixelType,
}

impl Picture {
    /// A page of text: how much ink of this colour there is on each pixel.
    pub fn inked(width: u32, height: u32, ink: &[u8], [red, green, blue]: [u8; 3]) -> Self {
        let pixels = ink.iter().flat_map(|ink| [red, green, blue, *ink]);
        Self {
            width,
            height,
            pixels: pixels.collect(),
            pixel: PixelType::U8x4,
        }
    }

    /// Puts another over this one, which has an opacity, on the white ground that
    /// books are printed on: what is drawn in black shows on any paper.
    pub fn put(&mut self, other: &Self, (left, top): (u32, u32)) {
        let row = self.width as usize * 4;
        let start = left.min(self.width) as usize * 4;
        for y in 0..other.height.min(self.height.saturating_sub(top)) {
            let at = (top + y) as usize * row;
            let below = &mut self.pixels[at + start..at + row];
            let pixels = other.rows(y, 1);
            for (below, pixel) in below.as_chunks_mut().0.iter_mut().zip(pixels.as_chunks().0) {
                let [red, green, blue, opacity]: [u8; 4] = *pixel;
                let ground = u8::MAX - opacity;
                *below = [red + ground, green + ground, blue + ground, u8::MAX];
            }
        }
    }

    /// The rows from `top`, at most `height` of them, as the graphics card wants
    /// them: red, green, blue and opacity, which the others are multiplied by.
    pub fn rows(&self, top: u32, height: u32) -> Vec<u8> {
        let row = self.pixel.size() * self.width as usize;
        let start = (row * top as usize).min(self.pixels.len());
        let end = (start + row * height as usize).min(self.pixels.len());
        let rows = &self.pixels[start..end];
        let opaque = |[red, green, blue]: [u8; 3]| [red, green, blue, u8::MAX];
        match self.pixel {
            PixelType::U8 => rows.iter().flat_map(|&grey| opaque([grey; 3])).collect(),
            PixelType::U8x3 => {
                let pixels = rows.as_chunks().0.iter();
                pixels.flat_map(|&colour| opaque(colour)).collect()
            }
            _ => {
                let pixels = rows.as_chunks().0.iter();
                pixels.flat_map(|&pixel| multiplied(pixel)).collect()
            }
        }
    }
}

fn multiplied([red, green, blue, opacity]: [u8; 4]) -> [u8; 4] {
    let by_opacity = |colour: u8| {
        let whole = u16::from(colour) * u16::from(opacity);
        ((whole + 127) / 255) as u8
    };
    [
        by_opacity(red),
        by_opacity(green),
        by_opacity(blue),
        opacity,
    ]
}

/// The colours that a screen shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tones {
    Colours,
    /// The rest is not even decoded, where it can be left out.
    Greys,
}

/// Reads a file, whatever its name says it is, once there is room for it. The
/// place is to be held as long as the picture is worked on.
pub fn decode<'a>(file: &[u8], room: &'a Room) -> Result<(DynamicImage, Place<'a>), Error> {
    let coded = Coded::read(file, room.largest)?;
    let place = room.enter(coded.bytes(Tones::Colours));
    Ok((coded.decode(Tones::Colours)?, place))
}

/// A file whose picture is not decoded yet.
pub struct Coded<'a> {
    file: &'a [u8],
    decoder: Box<dyn ImageDecoder + 'a>,
    is_jpeg: bool,
}

impl<'a> Coded<'a> {
    pub fn read(file: &'a [u8], largest: u64) -> Result<Self, Error> {
        let mut reader = ImageReader::new(Cursor::new(file)).with_guessed_format()?;
        let mut limits = Limits::default();
        limits.max_alloc = Some(largest);
        reader.limits(limits);
        let is_jpeg = reader.format() == Some(ImageFormat::Jpeg);
        let decoder = reader.into_decoder()?;
        let (width, height) = decoder.dimensions();
        Size::new(width, height).ok_or(Error::Size(width, height))?;
        if decoder.total_bytes() > largest {
            return Err(Error::TooLarge(width, height));
        }
        Ok(Self {
            file,
            decoder: Box::new(decoder),
            is_jpeg,
        })
    }

    /// What it takes in memory.
    pub fn bytes(&self, tones: Tones) -> u64 {
        if self.is_jpeg && tones == Tones::Greys {
            let (width, height) = self.decoder.dimensions();
            u64::from(width) * u64::from(height)
        } else {
            self.decoder.total_bytes()
        }
    }

    pub fn decode(self, tones: Tones) -> Result<DynamicImage, Error> {
        if self.is_jpeg
            && tones == Tones::Greys
            && let Some(greys) = greys(self.file)
        {
            return Ok(greys.into());
        }
        // The library only resizes these.
        Ok(match DynamicImage::from_decoder(self.decoder)? {
            picture if picture.color().has_alpha() => picture.into_rgba8().into(),
            picture if picture.color().has_color() && tones == Tones::Colours => {
                picture.into_rgb8().into()
            }
            picture => picture.into_luma8().into(),
        })
    }
}

/// The greys of a photograph, which its file holds apart from its colours. `None` when
/// it does not, or when it is damaged.
fn greys(file: &[u8]) -> Option<GrayImage> {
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
    let greys = has_greys.then(|| decoder.decode().ok())??;
    let (width, height) = decoder.dimensions()?;
    GrayImage::from_raw(width.try_into().ok()?, height.try_into().ok()?, greys)
}

/// The picture `width` pixels wide, or as it is when it is not wider: the
/// graphics card enlarges it as well.
pub fn fit(picture: &DynamicImage, width: u32) -> Result<Picture, Error> {
    let (own_width, own_height) = (picture.width(), picture.height());
    let pixel = picture.pixel_type().unwrap_or(PixelType::U8x4);
    if width == 0 || own_width <= width {
        return Ok(Picture {
            width: own_width,
            height: own_height,
            pixels: picture.as_bytes().to_vec(),
            pixel,
        });
    }
    let ratio = f64::from(width) / f64::from(own_width);
    let height = ((f64::from(own_height) * ratio).round() as u32).max(1);
    resized(picture, (width, height))
}

/// The file of a cover, about as large as the largest screens show it, to be kept. None
/// for a picture that is not opaque.
pub fn lighter(file: &[u8], room: &Room) -> Result<Option<Vec<u8>>, Error> {
    let (picture, _place) = decode(file, room)?;
    if let DynamicImage::ImageRgba8(pixels) = &picture
        && pixels.pixels().any(|pixel| pixel.0[3] < u8::MAX)
    {
        return Ok(None);
    }
    let mut small = fit(&picture, COVER_WIDTH)?;
    let mut colour = picture.color().into();
    if small.pixel == PixelType::U8x4 {
        let pixels = small.pixels.as_chunks::<4>().0.iter();
        small.pixels = pixels
            .flat_map(|&[red, green, blue, _]| [red, green, blue])
            .collect();
        colour = ExtendedColorType::Rgb8;
    }
    let mut light = Vec::new();
    JpegEncoder::new_with_quality(&mut light, COVER_QUALITY).encode(
        &small.pixels,
        small.width,
        small.height,
        colour,
    )?;
    Ok(Some(light))
}

/// The picture at this size, whatever its own is.
pub fn resized(picture: &DynamicImage, (width, height): (u32, u32)) -> Result<Picture, Error> {
    let pixel = picture.pixel_type().unwrap_or(PixelType::U8x4);
    let mut resized = Image::new(width, height, pixel);
    let filter = ResizeAlg::Convolution(fast_image_resize::FilterType::Lanczos3);
    Resizer::new().resize(
        picture,
        &mut resized,
        &ResizeOptions::new().resize_alg(filter),
    )?;
    Ok(Picture {
        width,
        height,
        pixels: resized.into_vec(),
        pixel,
    })
}

#[cfg(test)]
mod tests {
    use image::{Luma, Rgb, RgbImage, Rgba, RgbaImage};

    use super::*;

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    #[test]
    fn a_screentone_becomes_an_even_grey() -> TestResult {
        // One dot out of four, as a printer makes a light grey.
        let tone = GrayImage::from_fn(600, 900, |x, y| {
            Luma([if x % 2 == 0 && y % 2 == 0 { 0 } else { 255 }])
        });
        let mut file = Cursor::new(Vec::new());
        tone.write_to(&mut file, ImageFormat::Png)?;
        let small = fit(&decode(file.get_ref(), &Room::new(0, 1, 1 << 20))?.0, 170)?;
        assert_eq!((small.width, small.height), (170, 255));
        let row = small.rows(100, 1);
        let middle: Vec<u8> = row.as_chunks::<4>().0[10..160]
            .iter()
            .map(|it| it[0])
            .collect();
        let (darkest, lightest) = (middle.iter().min(), middle.iter().max());
        assert!(darkest > Some(&181) && lightest < Some(&201), "{middle:?}");
        Ok(())
    }

    #[test]
    fn a_screen_without_colours_has_the_greys_of_all_files() -> TestResult {
        let colours = RgbImage::from_pixel(64, 48, Rgb([200, 10, 20]));
        for format in [ImageFormat::Jpeg, ImageFormat::Png] {
            let mut file = Cursor::new(Vec::new());
            colours.write_to(&mut file, format)?;
            let coded = Coded::read(file.get_ref(), 1 << 20)?;
            let greys = coded.decode(Tones::Greys)?;
            assert_eq!((greys.width(), greys.height()), (64, 48));
            let DynamicImage::ImageLuma8(greys) = greys else {
                return Err("it has colours".into());
            };
            // The two formats do not weigh the red the same.
            assert!(greys.pixels().all(|it| (48..=70).contains(&it.0[0])));
        }
        Ok(())
    }

    #[test]
    fn colours_and_opacity_are_kept() -> TestResult {
        let red = DynamicImage::from(RgbImage::from_pixel(40, 40, Rgb([200, 10, 20])));
        assert_eq!(fit(&red, 10)?.rows(5, 1)[..4], [200, 10, 20, 255]);
        assert_eq!(fit(&red, 80)?.width, 40);
        let half = Rgba([200, 10, 20, 128]);
        let clear = DynamicImage::from(RgbaImage::from_pixel(40, 40, half));
        assert_eq!(fit(&clear, 10)?.rows(0, 1)[..4], [100, 5, 10, 128]);
        Ok(())
    }

    #[test]
    fn a_cover_is_kept_small_and_in_its_colours() -> TestResult {
        let room = Room::new(0, 1, 1 << 30);
        let light = |picture: DynamicImage| -> Result<_, Box<dyn std::error::Error>> {
            let mut file = Cursor::new(Vec::new());
            picture.write_to(&mut file, ImageFormat::Png)?;
            let Some(light) = lighter(file.get_ref(), &room)? else {
                return Ok(None);
            };
            let (light, _place) = decode(&light, &room)?;
            Ok(Some((light.width(), fit(&light, 1)?.rows(0, 1))))
        };
        let near = |pixel: &[u8], wanted: [u8; 3]| {
            let mut both = pixel.iter().zip(wanted);
            both.all(|(is, wanted)| is.abs_diff(wanted) < 4)
        };
        let red = Rgba([200, 10, 20, 255]);
        let (width, pixel) = light(RgbaImage::from_pixel(1440, 90, red).into())?.ok_or("red")?;
        assert!(width == 720 && near(&pixel, [200, 10, 20]));
        let (width, pixel) =
            light(GrayImage::from_pixel(300, 90, Luma([90])).into())?.ok_or("grey")?;
        assert!(width == 300 && near(&pixel, [90; 3]));
        let clear = Rgba([200, 10, 20, 100]);
        assert_eq!(light(RgbaImage::from_pixel(90, 90, clear).into())?, None);
        Ok(())
    }

    #[test]
    fn a_picture_among_text_is_on_white() -> TestResult {
        let mut page = Picture::inked(4, 3, &[0; 12], [255; 3]);
        let ink = |opacity| {
            let pixel = Rgba([0, 0, 0, opacity]);
            resized(&RgbaImage::from_pixel(1, 1, pixel).into(), (2, 2))
        };
        page.put(&ink(0)?, (0, 0));
        // Those that go over the edges are cut.
        page.put(&ink(128)?, (3, 2));
        let white = [255; 4];
        assert_eq!(
            page.rows(0, 1).as_chunks().0,
            [white, white, [0; 4], [0; 4]]
        );
        assert_eq!(page.rows(2, 1).as_chunks().0[3], [127, 127, 127, 255]);
        Ok(())
    }

    #[test]
    fn a_picture_that_takes_too_much_is_not_decoded() -> TestResult {
        let mut file = Cursor::new(Vec::new());
        GrayImage::new(20, 10).write_to(&mut file, ImageFormat::Png)?;
        assert!(decode(file.get_ref(), &Room::new(0, 1, 200)).is_ok());
        let room = Room::new(0, 1, 199);
        let decoded = decode(file.get_ref(), &room);
        assert!(matches!(decoded, Err(Error::TooLarge(20, 10))));
        Ok(())
    }

    #[test]
    fn a_picture_that_is_no_page_is_not_decoded() -> TestResult {
        let mut file = Cursor::new(Vec::new());
        GrayImage::new(70_000, 1).write_to(&mut file, ImageFormat::Png)?;
        let room = Room::new(0, 1, 1 << 20);
        let decoded = decode(file.get_ref(), &room);
        assert!(matches!(decoded, Err(Error::Size(70_000, 1))));
        Ok(())
    }

    #[test]
    fn the_rows_of_a_picture_stop_at_its_end() -> TestResult {
        let grey = DynamicImage::from(GrayImage::new(8, 10));
        let picture = fit(&grey, 0)?;
        assert_eq!(picture.rows(8, 4).len(), 2 * 8 * 4);
        assert!(picture.rows(12, 4).is_empty());
        Ok(())
    }
}
