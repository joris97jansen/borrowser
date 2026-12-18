//! Check the full container before either permissive frame reader sees it.
//! The cursor only advances. Compressed PNG bytes and JPEG segment bodies
//! never participate in marker recognition.
use super::{
    COEFFICIENTS,
    DecodeError::{self, CorruptStructure as Bad, UnsupportedFeature},
    Feature, Frame, JPEG_NATIVE, MAX_IMAGE_BYTES, MIB, PNG_NATIVE, Result, Stage, bounded,
};

const MARKERS: usize = 4096;
const METADATA: usize = 2 * MIB;
const SCANS: usize = 32;
const RESTARTS: usize = 1 << 20;

fn take<'a>(input: &mut &'a [u8], n: usize) -> Result<&'a [u8]> {
    let (part, rest) = input.split_at_checked(n).ok_or(Bad)?;
    *input = rest;
    Ok(part)
}

fn byte(input: &mut &[u8]) -> Result<u8> {
    Ok(take(input, 1)?[0])
}

fn word(input: &mut &[u8]) -> Result<u16> {
    Ok(u16::from_be_bytes(
        take(input, 2)?.try_into().map_err(|_| Bad)?,
    ))
}

fn long(input: &mut &[u8]) -> Result<u32> {
    Ok(u32::from_be_bytes(
        take(input, 4)?.try_into().map_err(|_| Bad)?,
    ))
}

fn charge(total: &mut usize, amount: usize, max: usize, stage: Stage) -> Result<()> {
    *total = bounded(
        total.checked_add(amount).ok_or(DecodeError::Limit(stage))?,
        max,
        stage,
    )?;
    Ok(())
}

pub(super) fn png(bytes: &[u8]) -> Result<Frame> {
    let mut input = bytes.strip_prefix(b"\x89PNG\r\n\x1a\n").ok_or(Bad)?;
    let mut metadata = 0;
    let mut header = None;
    let mut palette = false;
    let mut profile = false;
    let mut started = false;
    let mut data = false;
    let mut ended = false;
    for index in 0..MARKERS {
        let n = long(&mut input)?;
        if n > i32::MAX as u32 {
            return Err(Bad);
        }
        let kind = take(&mut input, 4)?;
        let mut payload = take(&mut input, n as usize)?;
        let crc = long(&mut input)?;
        if !kind.iter().all(u8::is_ascii_alphabetic)
            || !kind[2].is_ascii_uppercase()
            || (index == 0) != (kind == b"IHDR")
        {
            return Err(Bad);
        }
        if kind != b"IDAT" {
            ended |= started;
            charge(&mut metadata, payload.len(), METADATA, Stage::Metadata)?;
        }
        match kind {
            b"IHDR" => {
                if n != 13 {
                    return Err(Bad);
                }
                let frame = Frame::new(long(&mut payload)?, long(&mut payload)?, PNG_NATIVE)?;
                let [depth, color, 0, 0, 0..=1] = *payload else {
                    return Err(Bad);
                };
                if !matches!(
                    (color, depth),
                    (0, 1 | 2 | 4 | 8 | 16) | (2 | 4 | 6, 8 | 16) | (3, 1 | 2 | 4 | 8)
                ) {
                    return Err(Bad);
                }
                // Even a full-depth filtered RGBA row is at most 65,537 bytes.
                bounded(frame.size[0] * 8 + 1, 65537, Stage::Scratch)?;
                header = Some((frame, color, depth));
            }
            b"PLTE" => {
                let (_, color, depth) = header.ok_or(Bad)?;
                if palette
                    || started
                    || matches!(color, 0 | 4)
                    || !(3..=768).contains(&n)
                    || !n.is_multiple_of(3)
                    || (color == 3 && n / 3 > 1 << depth)
                {
                    return Err(Bad);
                }
                palette = true;
            }
            b"IDAT" => {
                if ended || (header.ok_or(Bad)?.1 == 3 && !palette) {
                    return Err(Bad);
                }
                started = true;
                data |= n != 0;
            }
            b"IEND" => {
                if !data || n != 0 || crc != 0xae426082 || !input.is_empty() {
                    return Err(Bad);
                }
                return header.ok_or(Bad)?.0.budget(32 * MIB);
            }
            b"acTL" | b"fcTL" | b"fdAT" => return Err(DecodeError::Animation),
            b"iCCP" => {
                if profile {
                    return Err(Bad);
                }
                profile = true;
            }
            _ if kind[0].is_ascii_uppercase() => {
                return Err(UnsupportedFeature(Feature::UnknownCriticalChunk));
            }
            _ => {}
        }
    }
    Err(DecodeError::Limit(Stage::Markers))
}

#[derive(Default)]
struct Tables {
    quant: [bool; 4],
    dc: [bool; 4],
    ac: [bool; 4],
    // DHT can precede SOF. Defer process-specific restrictions until SOS.
    needs_progressive: bool,
}

impl Tables {
    fn quantization(&mut self, mut segment: &[u8]) -> Result<()> {
        if segment.is_empty() {
            return Err(Bad);
        }
        while !segment.is_empty() {
            let id = byte(&mut segment)?;
            if id >> 4 != 0 {
                return Err(UnsupportedFeature(Feature::JpegProfile));
            }
            if take(&mut segment, 64)?.contains(&0) {
                return Err(Bad);
            }
            *self.quant.get_mut(id as usize).ok_or(Bad)? = true;
        }
        Ok(())
    }

    fn huffman(&mut self, mut segment: &[u8]) -> Result<()> {
        if segment.is_empty() {
            return Err(Bad);
        }
        while !segment.is_empty() {
            let info = byte(&mut segment)?;
            let id = usize::from(info & 15);
            let class = info >> 4;
            if id >= 4 || class > 1 {
                return Err(Bad);
            }
            let mut space = 1u32;
            let mut count = 0usize;
            for &n in take(&mut segment, 16)? {
                // A code of all ones must remain unused at every length.
                space = (space * 2).checked_sub(n.into()).ok_or(Bad)?;
                if space == 0 {
                    return Err(Bad);
                }
                count += usize::from(n);
            }
            if !(1..=256).contains(&count) {
                return Err(Bad);
            }
            let symbols = take(&mut segment, count)?;
            self.needs_progressive |= id > 1;
            if class == 0 {
                if symbols.iter().any(|&v| v > 11) {
                    return Err(Bad);
                }
                self.dc[id] = true;
            } else {
                for &v in symbols {
                    if v & 15 > 10 {
                        return Err(Bad);
                    }
                    self.needs_progressive |= v & 15 == 0 && !matches!(v, 0 | 0xf0);
                }
                self.ac[id] = true;
            }
        }
        Ok(())
    }
}

struct Jpeg {
    frame: Frame,
    progressive: bool,
    components: usize,
    ids: [u8; 3],
    quant: [usize; 3],
    // None means no initial transmission for this coefficient.
    last: [[Option<u8>; 64]; 3],
    scans: usize,
    blocks: usize,
    work: usize,
}

fn padded_blocks(
    [w, h]: [usize; 2],
    horizontal: usize,
    vertical: usize,
    samples: usize,
) -> Result<usize> {
    let limit = DecodeError::Limit(Stage::Scratch);
    let blocks = (w as u64)
        .div_ceil(8 * horizontal as u64)
        .checked_mul((h as u64).div_ceil(8 * vertical as u64))
        .and_then(|v| v.checked_mul(samples as u64))
        .ok_or(limit)?;
    bounded(
        usize::try_from(blocks).map_err(|_| limit)?,
        COEFFICIENTS / 128,
        Stage::Scratch,
    )
}

impl Jpeg {
    fn new(mut segment: &[u8], progressive: bool, adobe: bool) -> Result<Self> {
        if byte(&mut segment)? != 8 {
            return Err(UnsupportedFeature(Feature::JpegProfile));
        }
        let height = word(&mut segment)?;
        let width = word(&mut segment)?;
        let frame = Frame::new(width.into(), height.into(), JPEG_NATIVE)?;
        let components = usize::from(byte(&mut segment)?);
        if segment.len() != 3 * components || components == 0 {
            return Err(Bad);
        }
        if !matches!(components, 1 | 3) || (adobe && components != 3) {
            return Err(UnsupportedFeature(Feature::JpegProfile));
        }
        let mut ids = [0; 3];
        let mut quant = [0; 3];
        for (i, c) in segment.chunks_exact(3).enumerate() {
            if ids[..i].contains(&c[0]) || c[2] > 3 {
                return Err(Bad);
            }
            let supported = if components == 3 && i == 0 {
                matches!(c[1], 0x11 | 0x12 | 0x21 | 0x22)
            } else {
                c[1] == 0x11
            };
            if !supported || (components == 3 && c[0] as usize != i + 1) {
                return Err(UnsupportedFeature(Feature::JpegProfile));
            }
            ids[i] = c[0];
            quant[i] = c[2] as usize;
        }
        let h = usize::from(segment[1] >> 4);
        let v = usize::from(segment[1] & 15);
        let blocks = padded_blocks(frame.size, h, v, h * v + components - 1)?;
        // One i16 per coefficient, 64 per padded block. Baseline uses
        // only rows for our all-component scan, but charge both alike.
        let frame = frame.budget(blocks * 128 + MAX_IMAGE_BYTES + 16 * MIB)?;
        Ok(Self {
            frame,
            progressive,
            components,
            ids,
            quant,
            last: [[None; 64]; 3],
            scans: 0,
            blocks,
            work: 0,
        })
    }

    fn scan(&mut self, mut segment: &[u8], tables: &Tables) -> Result<()> {
        let n = usize::from(byte(&mut segment)?);
        if n == 0 || n > self.components || segment.len() != 2 * n + 3 {
            return Err(Bad);
        }
        let selectors = take(&mut segment, 2 * n)?;
        let [start, end, approx] = *segment else {
            return Err(Bad);
        };
        let (high, low) = (approx >> 4, approx & 15);
        if high > 13 || low > 13 || start > end || end > 63 {
            return Err(Bad);
        }
        if !self.progressive {
            if self.scans != 0 || n != self.components || (start, end, approx) != (0, 63, 0) {
                return Err(UnsupportedFeature(Feature::ScanLayout));
            }
            if tables.needs_progressive {
                return Err(Bad);
            }
        } else if self.scans == 0 && (n != self.components || start != 0 || high != 0) {
            return Err(UnsupportedFeature(Feature::ScanLayout));
        } else if (start == 0 && end != 0) || (start != 0 && n != 1) {
            return Err(Bad);
        }
        let mut previous = None;
        for pair in selectors.chunks_exact(2) {
            let i = self.ids[..self.components]
                .iter()
                .position(|&id| id == pair[0])
                .ok_or(Bad)?;
            if previous.is_some_and(|p| p >= i) || !tables.quant[self.quant[i]] {
                return Err(Bad);
            }
            previous = Some(i);
            let dc = usize::from(pair[1] >> 4);
            let ac = usize::from(pair[1] & 15);
            if start == 0 && tables.dc.get(dc) != Some(&true) {
                return Err(Bad);
            }
            if end != 0 && tables.ac.get(ac) != Some(&true) {
                return Err(Bad);
            }
            if self.progressive {
                if (start == 0 && ac != 0) || ((start != 0 || high != 0) && dc != 0) {
                    return Err(Bad);
                }
                if start != 0 && self.last[i][0].is_none() {
                    return Err(Bad);
                }
                for bit in &mut self.last[i][start as usize..=end as usize] {
                    match *bit {
                        None if high == 0 => {}
                        Some(prev) if prev == high && high == low + 1 => {}
                        _ => return Err(Bad),
                    }
                    *bit = Some(low);
                }
            }
        }
        charge(&mut self.scans, 1, SCANS, Stage::Scans)?;
        charge(
            &mut self.work,
            self.blocks,
            SCANS * (COEFFICIENTS / 128),
            Stage::Scans,
        )
    }
}

// Return the first non-stuffed, non-restart marker after a nonempty scan.
fn entropy(input: &mut &[u8], restart: bool, total: &mut usize) -> Result<u8> {
    let mut next = 0;
    let mut data = false;
    loop {
        let n = input.iter().position(|&v| v == 255).ok_or(Bad)?;
        data |= n != 0;
        take(input, n + 1)?;
        let mut tag = byte(input)?;
        if tag == 0 {
            data = true;
            continue;
        }
        while tag == 255 {
            tag = byte(input)?;
        }
        if !data || tag == 0 {
            return Err(Bad);
        }
        if !(0xd0..=0xd7).contains(&tag) {
            return Ok(tag);
        }
        if !restart || tag != 0xd0 + next {
            return Err(Bad);
        }
        charge(total, 1, RESTARTS, Stage::Restarts)?;
        next = (next + 1) % 8;
        data = false;
    }
}

pub(super) fn jpeg(bytes: &[u8]) -> Result<Frame> {
    let mut input = bytes.strip_prefix(&[255, 216]).ok_or(Bad)?;
    let mut image: Option<Jpeg> = None;
    let mut tables = Tables::default();
    let mut metadata = 0;
    let mut adobe = false;
    let mut interval = None;
    let mut restarts = 0;
    let mut pending = None;
    for _ in 1..MARKERS {
        let marker = if let Some(tag) = pending.take() {
            tag
        } else {
            if byte(&mut input)? != 255 {
                return Err(Bad);
            }
            let mut tag = byte(&mut input)?;
            while tag == 255 {
                tag = byte(&mut input)?;
            }
            tag
        };
        if marker == 0xd9 {
            let image = image.ok_or(Bad)?;
            if !input.is_empty()
                || image.scans == 0
                || (image.progressive
                    && image.last[..image.components]
                        .iter()
                        .any(|c| c[0].is_none()))
            {
                return Err(Bad);
            }
            return Ok(image.frame);
        }
        if matches!(marker, 0 | 1 | 0xd0..=0xd8) {
            return Err(Bad);
        }
        let scanned = image.as_ref().is_some_and(|i| i.scans != 0);
        if scanned && !matches!(marker, 0xc4 | 0xda) {
            return Err(UnsupportedFeature(Feature::ScanLayout));
        }
        let len = word(&mut input)?.checked_sub(2).ok_or(Bad)?;
        let mut segment = take(&mut input, len.into())?;
        charge(&mut metadata, segment.len(), METADATA, Stage::Metadata)?;
        match marker {
            0xc0 | 0xc2 => {
                if image.is_some() {
                    return Err(Bad);
                }
                image = Some(Jpeg::new(segment, marker == 0xc2, adobe)?);
            }
            0xc4 => {
                if scanned && image.as_ref().is_some_and(|i| !i.progressive) {
                    return Err(UnsupportedFeature(Feature::ScanLayout));
                }
                tables.huffman(segment)?;
            }
            0xdb => tables.quantization(segment)?,
            0xdd => {
                if interval.is_some() || len != 2 {
                    return Err(Bad);
                }
                interval = Some(word(&mut segment)?);
            }
            0xda => {
                image.as_mut().ok_or(Bad)?.scan(segment, &tables)?;
                pending = Some(entropy(
                    &mut input,
                    interval.is_some_and(|n| n != 0),
                    &mut restarts,
                )?);
            }
            0xe0 => {
                if segment.len() < 5 {
                    return Err(Bad);
                }
                if segment.starts_with(b"AVI1\0") {
                    return Err(UnsupportedFeature(Feature::JpegProfile));
                }
            }
            0xee => {
                if adobe
                    || image.is_some()
                    || segment.len() != 12
                    || !segment.starts_with(b"Adobe")
                    || segment[11] != 1
                {
                    return Err(UnsupportedFeature(Feature::ColorTransform));
                }
                adobe = true;
            }
            0xe1..=0xed | 0xef | 0xfe => {}
            _ => return Err(UnsupportedFeature(Feature::JpegProfile)),
        }
    }
    Err(DecodeError::Limit(Stage::Markers))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ak5_jpeg_coefficient_ceiling_in_padded_blocks() {
        // Isolate scratch accounting from the independent side/area gates.
        // A single row of grayscale MCUs needs 128 bytes per padded block.
        let limit = COEFFICIENTS / 128;
        assert_eq!(limit * 128, 112 * MIB);
        let row = |blocks: usize| padded_blocks([blocks * 8 - 1, 8], 1, 1, 1);
        assert_eq!(row(limit - 1), Ok(limit - 1));
        assert_eq!(row(limit), Ok(limit));
        assert_eq!(row(limit + 1), Err(DecodeError::Limit(Stage::Scratch)));
    }

    #[test]
    fn ak5_jpeg_structural_and_padded_work_limits() {
        assert_eq!(padded_blocks([17, 9], 2, 2, 6).unwrap(), 12);
        assert_eq!(
            padded_blocks([4096, 4096], 1, 1, 3).unwrap() * 128,
            96 * MIB
        );
        assert_eq!(
            padded_blocks([8192, 8192], 1, 1, 3),
            Err(DecodeError::Limit(Stage::Scratch))
        );
        assert!(padded_blocks([usize::MAX, usize::MAX], 1, 1, 3).is_err());
        for (limit, stage) in [
            (SCANS, Stage::Scans),
            (RESTARTS, Stage::Restarts),
            (METADATA, Stage::Metadata),
        ] {
            let mut used = limit - 2;
            charge(&mut used, 1, limit, stage).unwrap();
            charge(&mut used, 1, limit, stage).unwrap();
            assert_eq!(
                charge(&mut used, 1, limit, stage),
                Err(DecodeError::Limit(stage))
            );
            assert_eq!(
                charge(&mut used, usize::MAX, limit, stage),
                Err(DecodeError::Limit(stage))
            );
        }
        let mut count = RESTARTS - 1;
        let bytes = &[255, 0, 255, 0xd0, 3, 255, 0xd9][..];
        let mut input = bytes;
        assert_eq!(entropy(&mut input, true, &mut count), Ok(0xd9));
        assert!(input.is_empty());
        let mut input = bytes;
        assert_eq!(
            entropy(&mut input, true, &mut count),
            Err(DecodeError::Limit(Stage::Restarts))
        );
        let mut input = &[1, 255, 0xd1, 2, 255, 0xd9][..];
        assert_eq!(entropy(&mut input, true, &mut 0), Err(Bad));
    }
}
