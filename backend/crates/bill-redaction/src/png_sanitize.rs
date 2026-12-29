use std::io::Cursor;

use crate::error::RedactionError;
use crate::types::{PageFrame, PixelRect};

const PNG_MAGIC: &[u8] = &[0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1a, b'\n'];

/// Rendering chunks retained after metadata stripping. Privacy-bearing ancillary chunks
/// (`tEXt` / `iTXt` / `zTXt` / `eXIf` / `tIME` / `pHYs` / `cHRM` / `iCCP`) are dropped.
const KEEP_CHUNKS: [&[u8; 4]; 11] = [
    b"IHDR", b"PLTE", b"IDAT", b"IEND", b"tRNS", b"sBIT", b"sRGB", b"gAMA", b"bKGD", b"hIST",
    b"sPLT",
];

const FORBIDDEN_CHUNKS: [&[u8; 4]; 8] = [
    b"tEXt", b"iTXt", b"zTXt", b"eXIf", b"tIME", b"pHYs", b"cHRM", b"iCCP",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PngChunk {
    pub kind: [u8; 4],
    pub data: Vec<u8>,
}

/// Strip non-rendering metadata and verify declared rectangles are opaque black.
pub fn verify_and_strip_png(
    png_bytes: &[u8],
    rects: &[PixelRect],
    page_index: u32,
) -> Result<Vec<u8>, RedactionError> {
    verify_black_rects(png_bytes, rects, page_index, false)?;
    strip_png_metadata(png_bytes)
}

/// Verify using normalized page frames (1px inset to tolerate canvas rounding).
pub fn verify_and_strip_png_frames(
    frames: Vec<Vec<u8>>,
    expected_regions: &[PageFrame],
) -> Result<Vec<Vec<u8>>, RedactionError> {
    if !expected_regions.is_empty() && frames.len() != expected_regions.len() {
        return Err(RedactionError::InvalidRedactionInput(
            "PNG frame count must match declared page frames",
        ));
    }
    let mut out = Vec::with_capacity(frames.len());
    for (idx, frame) in frames.into_iter().enumerate() {
        let page = expected_regions.get(idx);
        let rects = match page {
            Some(page) => page_frame_to_pixel_rects(page)?,
            None => Vec::new(),
        };
        let page_index = page.map(|p| p.page_index).unwrap_or(idx as u32);
        verify_black_rects(&frame, &rects, page_index, true)?;
        out.push(strip_png_metadata(&frame)?);
    }
    Ok(out)
}

pub fn strip_png_metadata(png_bytes: &[u8]) -> Result<Vec<u8>, RedactionError> {
    let chunks = parse_png_chunks(png_bytes)?;
    let mut out = Vec::with_capacity(png_bytes.len());
    out.extend_from_slice(PNG_MAGIC);
    let mut saw_ihdr = false;
    let mut saw_iend = false;
    for chunk in chunks {
        if chunk.kind == *b"IHDR" {
            saw_ihdr = true;
        }
        if chunk.kind == *b"IEND" {
            saw_iend = true;
        }
        if KEEP_CHUNKS.iter().any(|keep| **keep == chunk.kind) {
            write_chunk(&mut out, &chunk.kind, &chunk.data);
        }
    }
    if !saw_ihdr || !saw_iend {
        return Err(RedactionError::InvalidPng);
    }
    Ok(out)
}

pub fn parse_png_chunks(png_bytes: &[u8]) -> Result<Vec<PngChunk>, RedactionError> {
    if png_bytes.len() < 8 || &png_bytes[..8] != PNG_MAGIC {
        return Err(RedactionError::InvalidPng);
    }
    let mut offset = 8;
    let mut chunks = Vec::new();
    while offset + 12 <= png_bytes.len() {
        let len = u32::from_be_bytes(png_bytes[offset..offset + 4].try_into().unwrap()) as usize;
        let kind: [u8; 4] = png_bytes[offset + 4..offset + 8].try_into().unwrap();
        let data_start = offset + 8;
        let data_end = data_start
            .checked_add(len)
            .ok_or(RedactionError::InvalidPng)?;
        let crc_end = data_end.checked_add(4).ok_or(RedactionError::InvalidPng)?;
        if crc_end > png_bytes.len() {
            return Err(RedactionError::InvalidPng);
        }
        chunks.push(PngChunk {
            kind,
            data: png_bytes[data_start..data_end].to_vec(),
        });
        offset = crc_end;
        if kind == *b"IEND" {
            break;
        }
    }
    if chunks.last().map(|c| c.kind) != Some(*b"IEND") {
        return Err(RedactionError::InvalidPng);
    }
    Ok(chunks)
}

pub fn png_chunk_types(png_bytes: &[u8]) -> Result<Vec<[u8; 4]>, RedactionError> {
    Ok(parse_png_chunks(png_bytes)?
        .into_iter()
        .map(|chunk| chunk.kind)
        .collect())
}

pub fn forbidden_metadata_remaining(png_bytes: &[u8]) -> Result<Vec<[u8; 4]>, RedactionError> {
    Ok(png_chunk_types(png_bytes)?
        .into_iter()
        .filter(|kind| FORBIDDEN_CHUNKS.iter().any(|banned| **banned == *kind))
        .collect())
}

pub fn verify_black_rects(
    png_bytes: &[u8],
    rects: &[PixelRect],
    page_index: u32,
    inset_one_px: bool,
) -> Result<(), RedactionError> {
    if rects.is_empty() {
        let _ = decode_rgba(png_bytes)?;
        return Ok(());
    }
    let (width, height, rgba) = decode_rgba(png_bytes)?;
    for rect in rects {
        let mut x0 = rect.x;
        let mut y0 = rect.y;
        let mut x1 = rect.x.saturating_add(rect.w);
        let mut y1 = rect.y.saturating_add(rect.h);
        if x1 > width || y1 > height || rect.w == 0 || rect.h == 0 {
            return Err(RedactionError::RedactionVerificationFailed {
                page_index,
                x: rect.x,
                y: rect.y,
                w: rect.w,
                h: rect.h,
            });
        }
        if inset_one_px && x1 > x0 + 2 && y1 > y0 + 2 {
            x0 += 1;
            y0 += 1;
            x1 -= 1;
            y1 -= 1;
        }
        for y in y0..y1 {
            for x in x0..x1 {
                let i = ((y * width + x) * 4) as usize;
                if rgba[i] != 0 || rgba[i + 1] != 0 || rgba[i + 2] != 0 || rgba[i + 3] != 255 {
                    return Err(RedactionError::RedactionVerificationFailed {
                        page_index,
                        x: rect.x,
                        y: rect.y,
                        w: rect.w,
                        h: rect.h,
                    });
                }
            }
        }
    }
    Ok(())
}

pub fn page_frame_to_pixel_rects(page: &PageFrame) -> Result<Vec<PixelRect>, RedactionError> {
    if page.width_px == 0 || page.height_px == 0 {
        return Err(RedactionError::InvalidRedactionInput(
            "page dimensions must be non-zero",
        ));
    }
    let mut rects = Vec::new();
    for region in &page.regions {
        let [nx0, ny0, nx1, ny1] = region.bbox_norm;
        if nx0 > 10_000 || ny0 > 10_000 || nx1 > 10_000 || ny1 > 10_000 || nx0 > nx1 || ny0 > ny1 {
            return Err(RedactionError::InvalidRedactionInput(
                "bbox_norm must be ordered and within 0..=10000",
            ));
        }
        let x0 = u32::from(nx0).saturating_mul(page.width_px) / 10_000;
        let y0 = u32::from(ny0).saturating_mul(page.height_px) / 10_000;
        let x1 = u32::from(nx1).saturating_mul(page.width_px) / 10_000;
        let y1 = u32::from(ny1).saturating_mul(page.height_px) / 10_000;
        rects.push(PixelRect {
            x: x0,
            y: y0,
            w: x1.saturating_sub(x0),
            h: y1.saturating_sub(y0),
        });
    }
    Ok(rects)
}

fn decode_rgba(png_bytes: &[u8]) -> Result<(u32, u32, Vec<u8>), RedactionError> {
    let mut decoder = png::Decoder::new(Cursor::new(png_bytes));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder
        .read_info()
        .map_err(|_| RedactionError::InvalidPng)?;
    let mut buf = vec![0; reader.output_buffer_size()];
    let info = reader
        .next_frame(&mut buf)
        .map_err(|_| RedactionError::InvalidPng)?;
    let width = info.width;
    let height = info.height;
    let rgba = to_rgba8(&buf[..info.buffer_size()], info.color_type, info.bit_depth)?;
    Ok((width, height, rgba))
}

fn to_rgba8(
    buf: &[u8],
    color: png::ColorType,
    depth: png::BitDepth,
) -> Result<Vec<u8>, RedactionError> {
    if depth != png::BitDepth::Eight {
        return Err(RedactionError::InvalidPng);
    }
    let mut out = Vec::new();
    match color {
        png::ColorType::Rgba => Ok(buf.to_vec()),
        png::ColorType::Rgb => {
            out.reserve(buf.len() / 3 * 4);
            for px in buf.as_chunks::<3>().0 {
                out.extend_from_slice(&[px[0], px[1], px[2], 255]);
            }
            Ok(out)
        }
        png::ColorType::Grayscale => {
            out.reserve(buf.len() * 4);
            for g in buf {
                out.extend_from_slice(&[*g, *g, *g, 255]);
            }
            Ok(out)
        }
        png::ColorType::GrayscaleAlpha => {
            out.reserve(buf.len() / 2 * 4);
            for px in buf.as_chunks::<2>().0 {
                out.extend_from_slice(&[px[0], px[0], px[0], px[1]]);
            }
            Ok(out)
        }
        png::ColorType::Indexed => Err(RedactionError::InvalidPng),
    }
}

fn write_chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    let mut crc_src = Vec::with_capacity(4 + data.len());
    crc_src.extend_from_slice(kind);
    crc_src.extend_from_slice(data);
    out.extend_from_slice(&crc32(&crc_src).to_be_bytes());
}

/// IEEE CRC-32 used by PNG chunks.
pub fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xffff_ffff;
    for byte in data {
        crc ^= u32::from(*byte);
        for _ in 0..8 {
            let mask = (!(crc & 1)).wrapping_add(1);
            crc = (crc >> 1) ^ (0xedb8_8320 & mask);
        }
    }
    !crc
}

/// Insert an ancillary chunk immediately before IEND. Used by tests to inject metadata.
pub fn inject_png_chunk(
    png_bytes: &[u8],
    kind: &[u8; 4],
    data: &[u8],
) -> Result<Vec<u8>, RedactionError> {
    let chunks = parse_png_chunks(png_bytes)?;
    let mut out = Vec::new();
    out.extend_from_slice(PNG_MAGIC);
    for chunk in chunks {
        if chunk.kind == *b"IEND" {
            write_chunk(&mut out, kind, data);
        }
        write_chunk(&mut out, &chunk.kind, &chunk.data);
    }
    Ok(out)
}
