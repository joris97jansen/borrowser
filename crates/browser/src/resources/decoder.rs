//! Browser's static raster boundary. Codec errors may contain input bytes.
mod envelope;
#[cfg(test)]
mod tests;

use image::{
    ColorType, ImageDecoder as NativeDecoder, Limits,
    codecs::{jpeg::JpegDecoder, png::PngDecoder},
};
use net::ResponseContentType;
use std::io::Cursor;
use tools::common::MAX_IMAGE_BYTES;

const MIB: usize = 1024 * 1024;
const SIDE: u32 = 8192;
pub(super) const MAX_RGBA: usize = 64 * MIB;
const PNG_NATIVE: usize = 128 * MIB;
const JPEG_NATIVE: usize = 48 * MIB;
const PNG_LIMIT: usize = 8 * MIB;
const COEFFICIENTS: usize = 112 * MIB;
const WORK: usize = 288 * MIB;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Declaration {
    Missing,
    Empty,
    Unusable,
    Png,
    Jpeg,
    Xml,
    Other,
}

impl From<&ResponseContentType> for Declaration {
    fn from(value: &ResponseContentType) -> Self {
        match value {
            ResponseContentType::Missing => Self::Missing,
            ResponseContentType::Empty => Self::Empty,
            ResponseContentType::Unusable => Self::Unusable,
            ResponseContentType::Parsed(m) => {
                let mime = m.mime_type();
                match mime
                    .split_once('/')
                    .and_then(|(kind, subtype)| EncodedFormat::from_mime_essence(kind, subtype))
                {
                    Some(EncodedFormat::Png) => Self::Png,
                    Some(EncodedFormat::Jpeg) => Self::Jpeg,
                    _ if mime == "application/xml"
                        || mime == "text/xml"
                        || mime.ends_with("+xml") =>
                    {
                        Self::Xml
                    }
                    _ => Self::Other,
                }
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum EncodedFormat {
    Png,
    Jpeg,
    Gif,
    WebP,
    Bmp,
    Icon,
    Tiff,
}

impl EncodedFormat {
    pub(crate) fn from_mime_essence(kind: &str, subtype: &str) -> Option<Self> {
        if !kind.eq_ignore_ascii_case("image") {
            return None;
        }
        if subtype.eq_ignore_ascii_case("png") {
            Some(Self::Png)
        } else if subtype.eq_ignore_ascii_case("jpeg") {
            Some(Self::Jpeg)
        } else {
            None
        }
    }
}

fn signature(bytes: &[u8]) -> Option<EncodedFormat> {
    use EncodedFormat::*;
    Some(match bytes {
        [137, 80, 78, 71, 13, 10, 26, 10, ..] => Png,
        [255, 216, 255, ..] => Jpeg,
        [0, 0, 1 | 2, 0, ..] => Icon,
        _ if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") => Gif,
        _ if bytes.starts_with(b"RIFF") && bytes.get(8..14) == Some(b"WEBPVP") => WebP,
        _ if bytes.starts_with(b"BM") => Bmp,
        _ if bytes.starts_with(b"II*\0") || bytes.starts_with(b"MM\0*") => Tiff,
        _ => return None,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Stage {
    Input,
    Dimensions,
    Metadata,
    Markers,
    Scans,
    Restarts,
    Scratch,
    Native,
    Codec,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Feature {
    UnknownCriticalChunk,
    JpegProfile,
    ScanLayout,
    ColorTransform,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DecodeError {
    Empty,
    UnsupportedFormat,
    Animation,
    UnsupportedFeature(Feature),
    BadSignature,
    CorruptStructure,
    CorruptFrame,
    InvalidDimensions,
    Limit(Stage),
    Allocation,
    InconsistentOutput,
}

impl From<image::ImageError> for DecodeError {
    fn from(error: image::ImageError) -> Self {
        match error {
            image::ImageError::Limits(_) => Self::Limit(Stage::Codec),
            _ => Self::CorruptFrame,
        }
    }
}

type Result<T> = std::result::Result<T, DecodeError>;

#[derive(Debug)]
pub(super) struct DecodedImage {
    pub(super) size_px: [usize; 2],
    pub(super) rgba: Vec<u8>,
}

#[derive(Clone, Copy)]
pub(super) struct DecodeInput<'a> {
    pub(super) bytes: &'a [u8],
    pub(super) declared: Declaration,
}
#[derive(Clone, Copy, Debug)]
pub(super) struct Selection {
    pub(super) declared: Declaration,
    pub(super) signature: Option<EncodedFormat>,
    pub(super) selected: Option<EncodedFormat>,
    pub(super) mismatch: Option<bool>,
}

impl DecodeInput<'_> {
    pub(super) fn selection(self) -> Selection {
        let signature = signature(self.bytes);
        let declared = self.declared;
        let selected = match (declared, signature) {
            (Declaration::Xml, _) => None,
            (_, Some(f @ (EncodedFormat::Png | EncodedFormat::Jpeg))) => Some(f),
            (Declaration::Png, None) => Some(EncodedFormat::Png),
            (Declaration::Jpeg, None) => Some(EncodedFormat::Jpeg),
            _ => None,
        };
        let mismatch = match (declared, signature) {
            (Declaration::Png, Some(f)) => Some(f != EncodedFormat::Png),
            (Declaration::Jpeg, Some(f)) => Some(f != EncodedFormat::Jpeg),
            (
                Declaration::Other | Declaration::Xml,
                Some(EncodedFormat::Png | EncodedFormat::Jpeg),
            ) => Some(true),
            _ => None,
        };
        Selection {
            declared,
            signature,
            selected,
            mismatch,
        }
    }
}

pub(super) struct DecodeOutcome {
    pub(super) selection: Selection,
    pub(super) decoded: Result<DecodedImage>,
}

pub(super) trait ImageDecoder {
    fn decode(&self, input: DecodeInput<'_>) -> DecodeOutcome;
}
pub(super) struct RasterDecoder;

impl ImageDecoder for RasterDecoder {
    fn decode(&self, input: DecodeInput<'_>) -> DecodeOutcome {
        let selection = input.selection();
        DecodeOutcome {
            selection,
            decoded: decode(input.bytes, selection),
        }
    }
}

fn bounded(value: usize, max: usize, stage: Stage) -> Result<usize> {
    if value > max {
        Err(DecodeError::Limit(stage))
    } else {
        Ok(value)
    }
}

pub(super) fn rgba_len([w, h]: [usize; 2]) -> Result<usize> {
    if w == 0 || h == 0 {
        return Err(DecodeError::InvalidDimensions);
    }
    let limit = DecodeError::Limit(Stage::Dimensions);
    if w > SIDE as usize || h > SIDE as usize {
        return Err(limit);
    }
    let len = (w as u64)
        .checked_mul(h as u64)
        .and_then(|v| v.checked_mul(4))
        .ok_or(limit)?;
    bounded(
        usize::try_from(len).map_err(|_| limit)?,
        MAX_RGBA,
        Stage::Dimensions,
    )
}

#[derive(Debug, Clone, Copy)]
struct Frame {
    size: [usize; 2],
    rgba: usize,
    native_max: usize,
}
impl Frame {
    fn new(w: u32, h: u32, native_max: usize) -> Result<Self> {
        let size = [w as usize, h as usize];
        Ok(Self {
            size,
            rgba: rgba_len(size)?,
            native_max,
        })
    }

    fn budget(self, scratch: usize) -> Result<Self> {
        let peak = self
            .native_max
            .checked_add(self.rgba)
            .and_then(|v| v.checked_add(scratch))
            .ok_or(DecodeError::Limit(Stage::Scratch))?;
        bounded(peak, WORK, Stage::Scratch)?;
        Ok(self)
    }
}

#[cfg(test)]
thread_local! { static CODEC_ENTRIES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) }; }

fn decode(bytes: &[u8], selection: Selection) -> Result<DecodedImage> {
    if bytes.is_empty() {
        return Err(DecodeError::Empty);
    }
    bounded(bytes.len(), MAX_IMAGE_BYTES, Stage::Input)?;
    let format = selection.selected.ok_or(DecodeError::UnsupportedFormat)?;
    if selection.signature != Some(format) {
        return Err(DecodeError::BadSignature);
    }
    let mut limits = Limits::no_limits();
    limits.max_image_width = Some(SIDE);
    limits.max_image_height = Some(SIDE);
    let cursor = Cursor::new(bytes);
    match format {
        EncodedFormat::Png => {
            let frame = envelope::png(bytes)?;
            limits.max_alloc = Some(PNG_LIMIT as u64);
            #[cfg(test)]
            CODEC_ENTRIES.with(|n| n.set(n.get() + 1));
            let decoder = PngDecoder::with_limits(cursor, limits)?;
            if decoder.is_apng()? {
                return Err(DecodeError::Animation);
            }
            read_frame(decoder, frame)
        }
        EncodedFormat::Jpeg => {
            let frame = envelope::jpeg(bytes)?;
            #[cfg(test)]
            CODEC_ENTRIES.with(|n| n.set(n.get() + 1));
            let mut decoder = JpegDecoder::new(cursor)?;
            decoder.set_limits(limits)?;
            if !matches!(decoder.color_type(), ColorType::L8 | ColorType::Rgb8) {
                return Err(DecodeError::InconsistentOutput);
            }
            read_frame(decoder, frame)
        }
        _ => Err(DecodeError::UnsupportedFormat),
    }
}

fn buffer(len: usize) -> Result<Vec<u8>> {
    let mut data = Vec::new();
    data.try_reserve_exact(len)
        .map_err(|_| DecodeError::Allocation)?;
    if data.capacity() > len {
        return Err(DecodeError::Allocation);
    }
    data.resize(len, 0);
    Ok(data)
}

fn read_frame(decoder: impl NativeDecoder, frame: Frame) -> Result<DecodedImage> {
    let (w, h) = decoder.dimensions();
    let size_px = [w as usize, h as usize];
    if size_px != frame.size || rgba_len(size_px)? != frame.rgba {
        return Err(DecodeError::InconsistentOutput);
    }
    let color = decoder.color_type();
    let channels = match color {
        ColorType::L8 | ColorType::L16 => 1,
        ColorType::La8 | ColorType::La16 => 2,
        ColorType::Rgb8 | ColorType::Rgb16 => 3,
        ColorType::Rgba8 | ColorType::Rgba16 => 4,
        _ => return Err(DecodeError::InconsistentOutput),
    };
    let stride = usize::from(color.bytes_per_pixel());
    let len = (frame.rgba / 4)
        .checked_mul(stride)
        .ok_or(DecodeError::Limit(Stage::Native))?;
    bounded(len, frame.native_max, Stage::Native)?;
    if decoder.total_bytes() != len as u64 {
        return Err(DecodeError::InconsistentOutput);
    }
    let mut native = buffer(len)?;
    decoder.read_image(&mut native)?;
    let rgba = if color == ColorType::Rgba8 {
        native
    } else {
        let mut out = buffer(frame.rgba)?;
        for (src, dst) in native.chunks_exact(stride).zip(out.chunks_exact_mut(4)) {
            let sample = |i: usize| {
                if stride == channels {
                    src[i]
                } else {
                    let v = u16::from_ne_bytes([src[i * 2], src[i * 2 + 1]]);
                    ((u32::from(v) + 128) / 257) as u8
                }
            };
            let r = sample(0);
            let (g, b) = if channels < 3 {
                (r, r)
            } else {
                (sample(1), sample(2))
            };
            let a = if channels == 2 || channels == 4 {
                sample(channels - 1)
            } else {
                255
            };
            dst.copy_from_slice(&[r, g, b, a]);
        }
        out
    };
    Ok(DecodedImage { size_px, rgba })
}
