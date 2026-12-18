use super::*;
use DecodeError::{CorruptStructure as Bad, UnsupportedFeature};

fn run(bytes: &[u8], declared: Declaration) -> DecodeOutcome {
    RasterDecoder.decode(DecodeInput { bytes, declared })
}

fn pixels(bytes: &[u8]) -> DecodedImage {
    run(bytes, Declaration::Missing).decoded.unwrap()
}

fn rejected(bytes: &[u8]) -> DecodeError {
    let count = CODEC_ENTRIES.with(|n| n.get());
    let error = run(bytes, Declaration::Missing).decoded.unwrap_err();
    CODEC_ENTRIES.with(|n| assert_eq!(n.get(), count, "unexpected backend entry"));
    error
}

fn chunk(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut out = (data.len() as u32).to_be_bytes().to_vec();
    out.extend(kind);
    out.extend(data);
    let mut crc = !0u32;
    for &byte in &out[4..] {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = (crc >> 1) ^ if crc & 1 == 1 { 0xedb88320 } else { 0 };
        }
    }
    out.extend((!crc).to_be_bytes());
    out
}

fn header(width: u32, height: u32, depth: u8, color: u8) -> Vec<u8> {
    let mut data = width.to_be_bytes().to_vec();
    data.extend(height.to_be_bytes());
    data.extend([depth, color, 0, 0, 0]);
    let mut bytes = b"\x89PNG\r\n\x1a\n".to_vec();
    bytes.extend(chunk(b"IHDR", &data));
    bytes
}

// One stored DEFLATE block, independent of the decoder and PNG encoder.
fn row(samples: &[u8]) -> Vec<u8> {
    let n = 1 + samples.len() as u16;
    let mut data = vec![0x78, 1, 1];
    data.extend(n.to_le_bytes());
    data.extend((!n).to_le_bytes());
    data.push(0);
    data.extend(samples);
    let (mut a, mut b) = (1u32, 0u32);
    for &v in &data[7..] {
        a = (a + u32::from(v)) % 65521;
        b = (b + a) % 65521;
    }
    data.extend(((b << 16) | a).to_be_bytes());
    chunk(b"IDAT", &data)
}
fn end() -> Vec<u8> {
    chunk(b"IEND", &[])
}
fn png() -> Vec<u8> {
    [
        header(2, 1, 8, 6),
        row(&[251, 17, 1, 0, 4, 91, 36, 128]),
        end(),
    ]
    .concat()
}

#[test]
fn ak5_png_pixels_depth_palette_and_transparency() {
    let p = pixels(&png());
    assert_eq!(p.size_px, [2, 1]);
    assert_eq!(p.rgba, [251, 17, 1, 0, 4, 91, 36, 128]);
    for (depth, color, samples, expected) in [
        (8, 0, vec![42], [42, 42, 42, 255]),
        (8, 4, vec![127, 9], [127, 127, 127, 9]),
        (16, 6, vec![0, 0, 128, 0, 255, 255, 1, 1], [0, 128, 255, 1]),
        (8, 2, b"acT".to_vec(), [97, 99, 84, 255]),
    ] {
        assert_eq!(
            pixels(&[header(1, 1, depth, color), row(&samples), end()].concat()).rgba,
            expected
        );
    }
    let palette = [
        header(2, 1, 1, 3),
        chunk(b"PLTE", &[1, 2, 3, 7, 8, 9]),
        chunk(b"tRNS", &[0, 55]),
        row(&[0x40]),
        end(),
    ]
    .concat();
    assert_eq!(pixels(&palette).rgba, [1, 2, 3, 0, 7, 8, 9, 55]);
    let literal = [
        header(1, 1, 8, 6),
        row(b"acTL"),
        chunk(b"vpAg", b"fcTL"),
        end(),
    ]
    .concat();
    assert_eq!(pixels(&literal).rgba.as_slice(), b"acTL");
}

#[test]
fn ak5_png_complete_critical_envelope() {
    let h = header(1, 1, 8, 0);
    let idat = row(&[75]);
    let private = chunk(b"PRIV", &[]);
    let ancillary = chunk(b"vpAg", &[]);
    for (before, after) in [(private.clone(), vec![]), (vec![], private)] {
        let bytes = [h.clone(), before, idat.clone(), after, end()].concat();
        assert_eq!(
            rejected(&bytes),
            UnsupportedFeature(Feature::UnknownCriticalChunk)
        );
    }
    let empty = chunk(b"IDAT", &[]);
    let plte = chunk(b"PLTE", &[1, 2, 3]);
    let indexed = header(1, 1, 1, 3);
    for bytes in [
        [h[..8].to_vec(), idat.clone(), end()].concat(),
        [h.clone(), h[8..].to_vec(), idat.clone(), end()].concat(),
        [h.clone(), idat.clone()].concat(),
        [h.clone(), idat.clone(), end(), end()].concat(),
        [h.clone(), idat.clone(), chunk(b"IEND", &[0])].concat(),
        [h.clone(), idat.clone(), end(), vec![1]].concat(),
        [h.clone(), idat.clone(), ancillary, empty.clone(), end()].concat(),
        [h.clone(), empty.clone(), end()].concat(),
        [h.clone(), end()].concat(),
        [h.clone(), plte.clone(), idat.clone(), end()].concat(),
        [indexed.clone(), idat.clone(), end()].concat(),
        [
            indexed.clone(),
            chunk(b"PLTE", &[0, 0]),
            idat.clone(),
            end(),
        ]
        .concat(),
        [
            indexed.clone(),
            chunk(b"PLTE", &[0; 9]),
            idat.clone(),
            end(),
        ]
        .concat(),
        [indexed, plte.clone(), plte.clone(), idat.clone(), end()].concat(),
        [header(1, 1, 8, 2), idat.clone(), plte, end()].concat(),
        [header(1, 1, 3, 6), idat.clone(), end()].concat(),
        [h.clone(), chunk(b"b!AD", &[]), idat.clone(), end()].concat(),
    ] {
        assert_eq!(rejected(&bytes), Bad);
    }
    let valid = [h, empty, idat, end()].concat();
    assert_eq!(pixels(&valid).rgba, [75, 75, 75, 255]);
    for n in 8..valid.len() {
        assert_eq!(rejected(&valid[..n]), Bad);
    }
    let broken = [header(1, 1, 8, 0), chunk(b"IDAT", b"invalid zlib"), end()].concat();
    assert_eq!(
        run(&broken, Declaration::Png).decoded.unwrap_err(),
        DecodeError::CorruptFrame
    );
}

#[test]
fn ak5_animation_controls_and_default_image_are_unsupported() {
    let mut frame = [0; 26];
    frame[7] = 1;
    frame[11] = 1;
    let control = chunk(b"acTL", &[0, 0, 0, 1, 0, 0, 0, 0]);
    let fc = chunk(b"fcTL", &frame);
    let idat = row(&[64]);
    let fd = chunk(
        b"fdAT",
        &[&[0, 0, 0, 1][..], &idat[8..idat.len() - 4]].concat(),
    );
    for parts in [
        vec![control.clone(), fc.clone(), idat.clone()],
        vec![control, idat.clone(), fc.clone(), fd.clone()],
        vec![fc, idat.clone()],
        vec![idat, fd],
    ] {
        assert_eq!(
            rejected(&[header(1, 1, 8, 0), parts.concat(), end()].concat()),
            DecodeError::Animation
        );
    }
}

fn baseline() -> Vec<u8> {
    let mut bytes = Vec::new();
    let rgb = image::RgbImage::from_fn(16, 8, |x, _| {
        if x < 8 {
            image::Rgb([240, 15, 12])
        } else {
            image::Rgb([10, 15, 245])
        }
    });
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, 95)
        .encode_image(&rgb)
        .unwrap();
    bytes
}

fn segment(tag: u8, payload: &[u8]) -> Vec<u8> {
    let mut out = vec![255, tag];
    out.extend(((payload.len() + 2) as u16).to_be_bytes());
    out.extend(payload);
    out
}
fn table(class: u8, symbol: u8) -> Vec<u8> {
    let mut t = vec![class, 1];
    t.extend([0; 15]);
    t.push(symbol);
    t
}
fn progressive() -> Vec<u8> {
    // Two gray blocks. Quantizer 8, DC differences +64 and -96,
    // a one-bit code for category 7, then an EOB per AC block.
    let mut q = vec![0];
    q.extend([8; 64]);
    [
        vec![255, 216],
        segment(0xdb, &q),
        segment(0xc2, &[8, 0, 8, 0, 16, 1, 1, 0x11, 0]),
        segment(0xc4, &[table(0, 7), table(16, 0)].concat()),
        segment(0xda, &[1, 1, 0, 0, 0, 0]),
        vec![0x40, 0x1f],
        segment(0xda, &[1, 1, 0, 1, 63, 0]),
        vec![0x3f, 255, 217],
    ]
    .concat()
}
fn marker(bytes: &[u8], tag: u8) -> usize {
    bytes.windows(2).position(|w| w == [255, tag]).unwrap()
}

#[test]
fn ak5_jpeg_baseline_color_and_progressive_dc_ac() {
    let jpeg = baseline();
    let p = pixels(&jpeg);
    assert_eq!(p.size_px, [16, 8]);
    for (i, pixel) in p.rgba.chunks_exact(4).enumerate() {
        let [r, g, b, a] = pixel else { unreachable!() };
        assert_eq!(*a, 255);
        assert!(*g < 40);
        assert!(if i % 16 < 8 {
            *r > 215 && *b < 40
        } else {
            *b > 215 && *r < 40
        });
    }
    let mut bytes = progressive();
    let second = marker(&bytes, 0xda) + 12;
    for redefine in [false, true] {
        if redefine {
            bytes.splice(second..second, segment(0xc4, &table(16, 0)));
        }
        let p = pixels(&bytes);
        assert_eq!(p.size_px, [16, 8]);
        assert_eq!(p.rgba.len(), 16 * 8 * 4);
        for (i, pixel) in p.rgba.chunks_exact(4).enumerate() {
            let v = if i % 16 < 8 { 192 } else { 96 };
            assert_eq!(pixel, [v, v, v, 255]);
        }
    }
}

#[test]
fn ak5_selection_is_explicit_and_xml_preserving() {
    use Declaration::*;
    for (bytes, expected, matching, wrong) in [
        (png(), EncodedFormat::Png, Png, Jpeg),
        (baseline(), EncodedFormat::Jpeg, Jpeg, Png),
    ] {
        for declared in [Missing, Empty, Unusable, matching, wrong, Other, Xml] {
            let out = run(&bytes, declared);
            assert_eq!(out.selection.signature, Some(expected));
            assert_eq!(
                out.selection.mismatch,
                if matches!(declared, Missing | Empty | Unusable) {
                    None
                } else {
                    Some(declared != matching)
                }
            );
            if declared == Xml {
                assert_eq!(out.selection.selected, None);
                assert_eq!(out.decoded.unwrap_err(), DecodeError::UnsupportedFormat);
            } else {
                assert_eq!(out.selection.selected, Some(expected));
                assert!(out.decoded.is_ok());
            }
        }
    }
    assert_eq!(rejected(&[]), DecodeError::Empty);
    for bytes in [
        b"GIF87a".as_slice(),
        b"GIF89aNETSCAPE2.0",
        b"RIFF1234WEBPVP8 ",
        b"BM",
        b"II*\0",
        b"MM\0*",
        b"\0\0\x01\0",
        b"\0\0\x02\0",
    ] {
        assert_eq!(
            run(bytes, Png).decoded.unwrap_err(),
            DecodeError::UnsupportedFormat
        );
    }
    for bytes in [b"<svg/>".as_slice(), b"garbage", b"\xff\xd8"] {
        assert_eq!(rejected(bytes), DecodeError::UnsupportedFormat);
        assert_eq!(
            run(bytes, Jpeg).decoded.unwrap_err(),
            DecodeError::BadSignature
        );
    }
}

#[test]
fn ak5_jpeg_headers_tables_and_color_state() {
    let jpeg = progressive();
    let sof = marker(&jpeg, 0xc2);
    let dht = marker(&jpeg, 0xc4);
    let sos = marker(&jpeg, 0xda);
    for (at, value) in [
        (4, 0xff),
        (6, 4),
        (7, 0),
        (sof + 4, 12),
        (sof + 11, 0x21),
        (sof + 12, 1),
        (dht + 4, 0x20),
        (dht + 5, 2),
        (dht + 5, 0),
        (dht + 21, 12),
        (dht + 39, 11),
        (sos + 3, 7),
        (sos + 4, 0),
        (sos + 5, 2),
        (sos + 6, 0x10),
        (sos + 6, 0xf0),
    ] {
        let mut bad = jpeg.clone();
        bad[at] = value;
        rejected(&bad);
    }
    for prefix in [
        segment(0xe0, b"1234"),
        segment(0xe0, b"AVI1\0"),
        segment(0xee, b"Adobe123456\0"),
        segment(0xc4, &[0; 17]),
        segment(0xdb, &[0; 64]),
    ] {
        rejected(&[jpeg[..2].to_vec(), prefix, jpeg[2..].to_vec()].concat());
    }
    let color = baseline();
    let adobe = segment(0xee, b"Adobe123456\x01");
    assert!(
        envelope::jpeg(&[color[..2].to_vec(), adobe.clone(), color[2..].to_vec()].concat()).is_ok()
    );
    for at in [marker(&color, 0xda), color.len() - 2] {
        rejected(&[color[..at].to_vec(), adobe.clone(), color[at..].to_vec()].concat());
    }
    for n in 3..jpeg.len() {
        rejected(&jpeg[..n]);
    }
}

#[test]
fn ak5_jpeg_scan_coverage_and_table_changes() {
    let color = baseline();
    let sos = marker(&color, 0xda);
    let partial = segment(0xda, &[1, 1, 0, 0, 63, 0]);
    let later = segment(0xda, &[1, 2, 0x33, 0, 63, 0]);
    for bytes in [
        [
            color[..sos].to_vec(),
            partial,
            vec![1],
            later.clone(),
            vec![1, 255, 217],
        ]
        .concat(),
        [color[..color.len() - 2].to_vec(), later, vec![1, 255, 217]].concat(),
    ] {
        assert_eq!(rejected(&bytes), UnsupportedFeature(Feature::ScanLayout));
    }
    for (offset, value) in [(6, 0x22), (7, 1), (9, 9), (11, 1), (12, 62), (13, 1)] {
        let mut bad = color.clone();
        bad[sos + offset] = value;
        rejected(&bad);
    }
    let jpeg = progressive();
    let first = marker(&jpeg, 0xda);
    let second = first + 12;
    for (offset, value) in [
        (7, 1),
        (8, 1),
        (9, 0x10),
        (9, 14),
        (6, 1),
        (18, 1),
        (18, 0x10),
        (19, 0),
        (20, 64),
        (21, 0x10),
    ] {
        let mut bad = jpeg.clone();
        bad[first + offset] = value;
        rejected(&bad);
    }
    for middle in [
        vec![],
        vec![255, 0xd0],
        vec![255, 255, 0],
        vec![0, 255, 0xd1, 1],
    ] {
        rejected(&[jpeg[..first + 10].to_vec(), middle, jpeg[second..].to_vec()].concat());
    }
    for extra in [
        segment(0xda, &[1, 1, 0, 1, 63, 0]),
        segment(0xda, &[1, 1, 0, 0, 0, 0x21]),
        segment(0xfe, b"late"),
        segment(0xdd, &[0, 1]),
    ] {
        rejected(&[jpeg[..jpeg.len() - 2].to_vec(), extra, vec![1, 255, 217]].concat());
    }
    // A nonempty entropy span with valid delimiters is not a proof of
    // MCU completeness. Leave entropy decoding to the pinned codec.
    let short = [&jpeg[..first + 11], &jpeg[second..]].concat();
    assert!(envelope::jpeg(&short).is_ok());
    let mut refined = jpeg.clone();
    refined[first + 9] = 1;
    refined.splice(
        second..second,
        [segment(0xda, &[1, 1, 0, 0, 0, 0x10]), vec![0x3f]].concat(),
    );
    assert!(envelope::jpeg(&refined).is_ok());
}

#[test]
fn ak5_dimensions_and_allocation_admission_precede_decoding() {
    for size in [[1, 1], [8191, 1], [8192, 1], [4096, 4096], [8192, 2048]] {
        assert_eq!(rgba_len(size).unwrap(), size[0] * size[1] * 4);
    }
    for size in [
        [0, 1],
        [1, 0],
        [8193, 1],
        [1, 8193],
        [4096, 4097],
        [usize::MAX, usize::MAX],
    ] {
        assert!(rgba_len(size).is_err());
    }
    for (w, h) in [(0, 1), (8193, 1), (4096, 4097)] {
        let bytes = [header(w, h, 8, 6), row(&[1, 2, 3, 4]), end()].concat();
        assert!(matches!(
            rejected(&bytes),
            DecodeError::InvalidDimensions | DecodeError::Limit(Stage::Dimensions)
        ));
    }
    let mut jpeg = progressive();
    let sof = marker(&jpeg, 0xc2);
    jpeg[sof + 7..sof + 9].copy_from_slice(&8193u16.to_be_bytes());
    assert_eq!(rejected(&jpeg), DecodeError::Limit(Stage::Dimensions));
    for (max, stage) in [
        (MAX_IMAGE_BYTES, Stage::Input),
        (PNG_NATIVE, Stage::Native),
        (JPEG_NATIVE, Stage::Native),
        (WORK, Stage::Scratch),
    ] {
        assert!(bounded(max - 1, max, stage).is_ok());
        assert!(bounded(max, max, stage).is_ok());
        assert_eq!(bounded(max + 1, max, stage), Err(DecodeError::Limit(stage)));
    }
    assert_eq!(
        rejected(&vec![0; MAX_IMAGE_BYTES + 1]),
        DecodeError::Limit(Stage::Input)
    );
    let frame = Frame::new(4096, 4096, PNG_NATIVE).unwrap();
    assert!(frame.budget(32 * MIB).is_ok());
    assert!(frame.budget(usize::MAX).is_err());
}

#[test]
fn ak5_png_metadata_and_chunk_saturation() {
    let h = header(1, 1, 8, 0);
    for count in [4092, 4093, 4094] {
        let bytes = [
            h.clone(),
            chunk(b"vpAg", &[]).repeat(count),
            row(&[1]),
            end(),
        ]
        .concat();
        assert_eq!(envelope::png(&bytes).is_ok(), count <= 4093);
    }
    for n in [2 * MIB - 14, 2 * MIB - 13, 2 * MIB - 12] {
        let bytes = [h.clone(), chunk(b"vpAg", &vec![0; n]), row(&[1]), end()].concat();
        assert_eq!(envelope::png(&bytes).is_ok(), n <= 2 * MIB - 13);
    }
    let icc = chunk(b"iCCP", &[]);
    assert_eq!(
        rejected(&[h, icc.clone(), icc, row(&[1]), end()].concat()),
        Bad
    );
}

#[test]
fn ak5_jpeg_scan_and_marker_limits_use_real_envelopes() {
    let bytes = progressive();
    let second = marker(&bytes, 0xda) + 12;
    for scans in [31, 32, 33] {
        let mut stream = bytes[..second].to_vec();
        for coefficient in 1..scans {
            stream.extend(segment(0xda, &[1, 1, 0, coefficient, coefficient, 0]));
            stream.push(0x3f);
        }
        stream.extend([255, 217]);
        if scans == 33 {
            assert_eq!(rejected(&stream), DecodeError::Limit(Stage::Scans));
        } else {
            assert!(envelope::jpeg(&stream).is_ok());
        }
    }
    // SOI, DQT, SOF, DHT, two SOS markers and EOI.
    for extra in [4088, 4089, 4090] {
        let stream = [
            bytes[..2].to_vec(),
            segment(0xfe, &[]).repeat(extra),
            bytes[2..].to_vec(),
        ]
        .concat();
        assert_eq!(envelope::jpeg(&stream).is_ok(), extra <= 4089);
    }
}
