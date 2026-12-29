use crate::error::ParseError;

/// Positioned text span. Coordinates are integer 1/100 pt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextSpan {
    pub page_index: u32,
    pub x0_cp: i32,
    pub y0_cp: i32,
    pub x1_cp: i32,
    pub y1_cp: i32,
    pub font_height_cp: i32,
    pub text: String,
}

impl TextSpan {
    pub fn y_center(&self) -> i32 {
        self.y0_cp.saturating_add(self.y1_cp) / 2
    }

    pub fn x_mid(&self) -> i32 {
        self.x0_cp.saturating_add(self.x1_cp) / 2
    }
}

/// Page geometry in 1/100 pt, keyed by page index.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PdfPageGeom {
    pub page_index: u32,
    pub width_cp: i32,
    pub height_cp: i32,
}

/// Scan for a PDF `/Encrypt` name token. `/EncryptMetadata` is ignored.
pub fn pdf_is_encrypted(bytes: &[u8]) -> bool {
    let needle = b"/Encrypt";
    let mut i = 0;
    while i + needle.len() <= bytes.len() {
        if bytes[i..].starts_with(needle) {
            let after = i + needle.len();
            let boundary_ok = after == bytes.len() || !is_pdf_name_char(bytes[after]);
            if boundary_ok {
                return true;
            }
        }
        i += 1;
    }
    false
}

fn is_pdf_name_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'.' | b'+' | b'-' | b'_')
}

/// Extract positioned text spans from a text PDF. Encrypted files fail closed.
pub fn extract_text_spans(bytes: &[u8]) -> Result<(Vec<TextSpan>, Vec<PdfPageGeom>), ParseError> {
    if pdf_is_encrypted(bytes) {
        return Err(ParseError::PdfEncryptedUnsupported);
    }
    let start = skip_leading_ws(bytes);
    if !start.starts_with(b"%PDF-") {
        return Err(ParseError::MalformedPdf);
    }
    let objects = parse_objects(bytes)?;
    let pages = collect_pages(&objects)?;
    if pages.is_empty() {
        return Err(ParseError::MalformedPdf);
    }
    let mut spans = Vec::new();
    let mut geoms = Vec::new();
    for page in pages {
        geoms.push(PdfPageGeom {
            page_index: page.index,
            width_cp: page.width_cp,
            height_cp: page.height_cp,
        });
        let content = decode_contents(&objects, &page.content_ids)?;
        spans.extend(extract_spans_from_content(
            page.index,
            &content,
            page.height_cp,
        )?);
    }
    Ok((spans, geoms))
}

struct PdfObject {
    id: u32,
    dict: Vec<u8>,
    stream: Option<Vec<u8>>,
}

struct PageRef {
    index: u32,
    width_cp: i32,
    height_cp: i32,
    content_ids: Vec<u32>,
}

fn skip_leading_ws(bytes: &[u8]) -> &[u8] {
    let mut i = 0;
    while i < bytes.len() && matches!(bytes[i], b' ' | b'\t' | b'\r' | b'\n') {
        i += 1;
    }
    &bytes[i..]
}

fn parse_objects(bytes: &[u8]) -> Result<Vec<PdfObject>, ParseError> {
    let mut objects = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if let Some(rel) = find_slice(&bytes[i..], b" obj") {
            let obj_pos = i + rel;
            let (id, _) = parse_obj_header(bytes, obj_pos)?;
            let body_start = obj_pos + 4;
            let end = find_slice(&bytes[body_start..], b"endobj")
                .map(|r| body_start + r)
                .ok_or(ParseError::MalformedPdf)?;
            let body = &bytes[body_start..end];
            let (dict, stream) = split_dict_stream(body)?;
            objects.push(PdfObject { id, dict, stream });
            i = end + 6;
        } else {
            break;
        }
    }
    if objects.is_empty() {
        return Err(ParseError::MalformedPdf);
    }
    Ok(objects)
}

fn parse_obj_header(bytes: &[u8], obj_pos: usize) -> Result<(u32, u32), ParseError> {
    let mut end = obj_pos;
    while end > 0 && bytes[end - 1].is_ascii_whitespace() {
        end -= 1;
    }
    let mut gen_end = end;
    while gen_end > 0 && bytes[gen_end - 1].is_ascii_digit() {
        gen_end -= 1;
    }
    let gen: u32 = std::str::from_utf8(&bytes[gen_end..end])
        .ok()
        .and_then(|s| s.parse().ok())
        .ok_or(ParseError::MalformedPdf)?;
    let mut id_end = gen_end;
    while id_end > 0 && bytes[id_end - 1].is_ascii_whitespace() {
        id_end -= 1;
    }
    let mut id_start = id_end;
    while id_start > 0 && bytes[id_start - 1].is_ascii_digit() {
        id_start -= 1;
    }
    let id: u32 = std::str::from_utf8(&bytes[id_start..id_end])
        .ok()
        .and_then(|s| s.parse().ok())
        .ok_or(ParseError::MalformedPdf)?;
    Ok((id, gen))
}

fn split_dict_stream(body: &[u8]) -> Result<(Vec<u8>, Option<Vec<u8>>), ParseError> {
    if let Some(rel) = find_slice(body, b"stream") {
        let dict = body[..rel].to_vec();
        let mut data_start = rel + 6;
        if body.get(data_start) == Some(&b'\r') {
            data_start += 1;
        }
        if body.get(data_start) == Some(&b'\n') {
            data_start += 1;
        }
        let end = find_slice(&body[data_start..], b"endstream")
            .map(|r| data_start + r)
            .ok_or(ParseError::MalformedPdf)?;
        let mut stream = body[data_start..end].to_vec();
        while stream.last() == Some(&b'\n') || stream.last() == Some(&b'\r') {
            stream.pop();
        }
        let decoded = decode_stream_bytes(&dict, &stream)?;
        Ok((dict, Some(decoded)))
    } else {
        Ok((body.to_vec(), None))
    }
}

fn decode_stream_bytes(dict: &[u8], stream: &[u8]) -> Result<Vec<u8>, ParseError> {
    if dict_has_name(dict, b"/FlateDecode") {
        let mut decoder = flate2::read::ZlibDecoder::new(stream);
        let mut out = Vec::new();
        std::io::Read::read_to_end(&mut decoder, &mut out).map_err(|_| ParseError::MalformedPdf)?;
        Ok(out)
    } else {
        Ok(stream.to_vec())
    }
}

fn collect_pages(objects: &[PdfObject]) -> Result<Vec<PageRef>, ParseError> {
    let mut pages = Vec::new();
    for obj in objects {
        if !dict_has_type(&obj.dict, b"/Page") || dict_has_type(&obj.dict, b"/Pages") {
            continue;
        }
        let (width_cp, height_cp) = media_box_cp(&obj.dict).unwrap_or((59_500, 84_200));
        let content_ids = content_ids(&obj.dict);
        pages.push(PageRef {
            index: u32::try_from(pages.len()).unwrap_or(u32::MAX),
            width_cp,
            height_cp,
            content_ids,
        });
    }
    Ok(pages)
}

fn decode_contents(objects: &[PdfObject], ids: &[u32]) -> Result<Vec<u8>, ParseError> {
    let mut out = Vec::new();
    for id in ids {
        let obj = objects
            .iter()
            .find(|o| o.id == *id)
            .ok_or(ParseError::MalformedPdf)?;
        if let Some(stream) = &obj.stream {
            out.extend_from_slice(stream);
            out.push(b'\n');
        }
    }
    Ok(out)
}

fn media_box_cp(dict: &[u8]) -> Option<(i32, i32)> {
    let pos = find_slice(dict, b"/MediaBox")?;
    let rest = &dict[pos + 9..];
    let start = rest.iter().position(|b| *b == b'[')?;
    let end = rest.iter().position(|b| *b == b']')?;
    let inner = std::str::from_utf8(&rest[start + 1..end]).ok()?;
    let nums: Vec<i32> = inner
        .split_whitespace()
        .filter_map(parse_pdf_number_cp)
        .collect();
    if nums.len() != 4 {
        return None;
    }
    Some((
        nums[2].saturating_sub(nums[0]).abs(),
        nums[3].saturating_sub(nums[1]).abs(),
    ))
}

fn content_ids(dict: &[u8]) -> Vec<u32> {
    let Some(pos) = find_slice(dict, b"/Contents") else {
        return Vec::new();
    };
    let rest = &dict[pos + 9..];
    let mut ids = Vec::new();
    let mut i = 0;
    while i < rest.len() {
        if rest[i].is_ascii_digit() {
            let start = i;
            while i < rest.len() && rest[i].is_ascii_digit() {
                i += 1;
            }
            if let Ok(id) = std::str::from_utf8(&rest[start..i])
                .unwrap_or("")
                .parse::<u32>()
            {
                // look ahead for "0 R"
                let after = skip_ws_bytes(&rest[i..]);
                if after.starts_with(b"0 R") || after.starts_with(b"0  R") {
                    ids.push(id);
                }
            }
        } else if (rest[i] == b'/' && !ids.is_empty()) || rest[i] == b'>' {
            break;
        } else {
            i += 1;
        }
    }
    ids
}

fn extract_spans_from_content(
    page_index: u32,
    content: &[u8],
    _page_height_cp: i32,
) -> Result<Vec<TextSpan>, ParseError> {
    let tokens = tokenize_content(content)?;
    let mut spans = Vec::new();
    let mut i = 0;
    let mut in_text = false;
    let mut font_height_cp = 1_000;
    let mut x_cp = 0;
    let mut y_cp = 0;
    let mut leading_cp = 1_200;

    while i < tokens.len() {
        match &tokens[i] {
            Token::Op(op) if op == "BT" => {
                in_text = true;
                i += 1;
            }
            Token::Op(op) if op == "ET" => {
                in_text = false;
                i += 1;
            }
            Token::Op(op) if op == "Tf" => {
                if i >= 1 {
                    if let Token::Num(size) = tokens[i - 1] {
                        font_height_cp = size.abs().max(1);
                        leading_cp = font_height_cp.saturating_mul(120) / 100;
                    }
                }
                i += 1;
            }
            Token::Op(op) if op == "Tm" => {
                if i >= 6 {
                    if let (Token::Num(x), Token::Num(y)) = (&tokens[i - 2], &tokens[i - 1]) {
                        x_cp = *x;
                        y_cp = *y;
                    }
                }
                i += 1;
            }
            Token::Op(op) if op == "Td" || op == "TD" => {
                if i >= 2 {
                    if let (Token::Num(dx), Token::Num(dy)) = (&tokens[i - 2], &tokens[i - 1]) {
                        x_cp = x_cp.saturating_add(*dx);
                        y_cp = y_cp.saturating_add(*dy);
                        if op == "TD" {
                            leading_cp = dy.abs().max(1);
                        }
                    }
                }
                i += 1;
            }
            Token::Op(op) if op == "T*" => {
                y_cp = y_cp.saturating_sub(leading_cp);
                i += 1;
            }
            Token::Op(op) if op == "TL" => {
                if i >= 1 {
                    if let Token::Num(v) = tokens[i - 1] {
                        leading_cp = v.abs().max(1);
                    }
                }
                i += 1;
            }
            Token::Op(op) if (op == "Tj" || op == "'" || op == "\"") && in_text => {
                if op == "'" || op == "\"" {
                    y_cp = y_cp.saturating_sub(leading_cp);
                }
                if i >= 1 {
                    if let Token::Str(text) = &tokens[i - 1] {
                        push_span(&mut spans, page_index, x_cp, y_cp, font_height_cp, text);
                        x_cp = x_cp.saturating_add(estimate_width_cp(text, font_height_cp));
                    }
                }
                i += 1;
            }
            Token::Op(op) if op == "TJ" && in_text => {
                if i >= 1 {
                    if let Token::Arr(items) = &tokens[i - 1] {
                        let mut text = String::new();
                        for item in items {
                            if let Token::Str(s) = item {
                                text.push_str(s);
                            }
                        }
                        if !text.is_empty() {
                            push_span(&mut spans, page_index, x_cp, y_cp, font_height_cp, &text);
                            x_cp = x_cp.saturating_add(estimate_width_cp(&text, font_height_cp));
                        }
                    }
                }
                i += 1;
            }
            _ => i += 1,
        }
    }
    Ok(spans)
}

fn push_span(
    spans: &mut Vec<TextSpan>,
    page_index: u32,
    x_cp: i32,
    y_cp: i32,
    font_height_cp: i32,
    text: &str,
) {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return;
    }
    let width = estimate_width_cp(trimmed, font_height_cp);
    spans.push(TextSpan {
        page_index,
        x0_cp: x_cp,
        y0_cp: y_cp,
        x1_cp: x_cp.saturating_add(width),
        y1_cp: y_cp.saturating_add(font_height_cp),
        font_height_cp,
        text: trimmed.to_string(),
    });
}

fn estimate_width_cp(text: &str, font_height_cp: i32) -> i32 {
    let mut width = 0i32;
    for ch in text.chars() {
        let adv = if ch.is_ascii() {
            font_height_cp.saturating_mul(50) / 100
        } else {
            font_height_cp
        };
        width = width.saturating_add(adv.max(1));
    }
    width.max(1)
}

#[derive(Debug, Clone)]
enum Token {
    Num(i32),
    Str(String),
    Name,
    Arr(Vec<Token>),
    Op(String),
}

fn tokenize_content(content: &[u8]) -> Result<Vec<Token>, ParseError> {
    let mut tokens = Vec::new();
    let mut i = 0;
    while i < content.len() {
        let b = content[i];
        if b.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        if b == b'%' {
            while i < content.len() && content[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if b == b'(' {
            let (s, next) = parse_literal_string(content, i)?;
            tokens.push(Token::Str(s));
            i = next;
            continue;
        }
        if b == b'<' && content.get(i + 1) != Some(&b'<') {
            let (s, next) = parse_hex_string(content, i)?;
            tokens.push(Token::Str(s));
            i = next;
            continue;
        }
        if b == b'[' {
            let (arr, next) = parse_array(content, i)?;
            tokens.push(Token::Arr(arr));
            i = next;
            continue;
        }
        if b == b'/' {
            let start = i + 1;
            i = start;
            while i < content.len() && is_pdf_name_char(content[i]) {
                i += 1;
            }
            let _ = start;
            tokens.push(Token::Name);
            continue;
        }
        if b == b'+' || b == b'-' || b == b'.' || b.is_ascii_digit() {
            let start = i;
            i += 1;
            while i < content.len()
                && (content[i].is_ascii_digit()
                    || content[i] == b'.'
                    || content[i] == b'+'
                    || content[i] == b'-')
            {
                i += 1;
            }
            let raw = std::str::from_utf8(&content[start..i]).unwrap_or("0");
            if let Some(n) = parse_pdf_number_cp(raw) {
                tokens.push(Token::Num(n));
            }
            continue;
        }
        if b.is_ascii_alphabetic() || b == b'\'' || b == b'"' || b == b'*' {
            let start = i;
            i += 1;
            while i < content.len()
                && (content[i].is_ascii_alphabetic()
                    || content[i] == b'*'
                    || content[i] == b'\''
                    || content[i] == b'"')
            {
                i += 1;
            }
            tokens.push(Token::Op(
                String::from_utf8_lossy(&content[start..i]).into_owned(),
            ));
            continue;
        }
        i += 1;
    }
    Ok(tokens)
}

fn parse_array(content: &[u8], start: usize) -> Result<(Vec<Token>, usize), ParseError> {
    let mut i = start + 1;
    let mut items = Vec::new();
    while i < content.len() {
        let b = content[i];
        if b.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        if b == b']' {
            return Ok((items, i + 1));
        }
        if b == b'(' {
            let (s, next) = parse_literal_string(content, i)?;
            items.push(Token::Str(s));
            i = next;
            continue;
        }
        if b == b'<' {
            let (s, next) = parse_hex_string(content, i)?;
            items.push(Token::Str(s));
            i = next;
            continue;
        }
        if b == b'+' || b == b'-' || b == b'.' || b.is_ascii_digit() {
            let start_n = i;
            i += 1;
            while i < content.len() && (content[i].is_ascii_digit() || content[i] == b'.') {
                i += 1;
            }
            let raw = std::str::from_utf8(&content[start_n..i]).unwrap_or("0");
            // TJ kerning numbers are thousandths of em; keep as integer thousandths, unused for text.
            if let Some(n) = parse_pdf_number_cp(raw) {
                items.push(Token::Num(n));
            }
            continue;
        }
        i += 1;
    }
    Err(ParseError::MalformedPdf)
}

fn parse_literal_string(content: &[u8], start: usize) -> Result<(String, usize), ParseError> {
    let mut i = start + 1;
    let mut out = Vec::new();
    let mut depth = 1;
    while i < content.len() {
        let b = content[i];
        if b == b'\\' {
            i += 1;
            if i >= content.len() {
                break;
            }
            match content[i] {
                b'n' => out.push(b'\n'),
                b'r' => out.push(b'\r'),
                b't' => out.push(b'\t'),
                b'(' => out.push(b'('),
                b')' => out.push(b')'),
                b'\\' => out.push(b'\\'),
                d if d.is_ascii_digit() => {
                    let mut val = d - b'0';
                    let mut n = 1;
                    while n < 3 && i + 1 < content.len() && content[i + 1].is_ascii_digit() {
                        i += 1;
                        val = val.saturating_mul(8).saturating_add(content[i] - b'0');
                        n += 1;
                    }
                    out.push(val);
                }
                other => out.push(other),
            }
            i += 1;
            continue;
        }
        if b == b'(' {
            depth += 1;
            out.push(b);
            i += 1;
            continue;
        }
        if b == b')' {
            depth -= 1;
            if depth == 0 {
                return Ok((decode_pdf_bytes(&out), i + 1));
            }
            out.push(b);
            i += 1;
            continue;
        }
        out.push(b);
        i += 1;
    }
    Err(ParseError::MalformedPdf)
}

fn parse_hex_string(content: &[u8], start: usize) -> Result<(String, usize), ParseError> {
    let mut i = start + 1;
    let mut hex = Vec::new();
    while i < content.len() {
        if content[i] == b'>' {
            if hex.len() % 2 == 1 {
                hex.push(b'0');
            }
            let mut bytes = Vec::new();
            for chunk in hex.chunks(2) {
                let s = std::str::from_utf8(chunk).unwrap_or("00");
                bytes.push(u8::from_str_radix(s, 16).unwrap_or(0));
            }
            return Ok((decode_pdf_bytes(&bytes), i + 1));
        }
        if content[i].is_ascii_hexdigit() {
            hex.push(content[i]);
        }
        i += 1;
    }
    Err(ParseError::MalformedPdf)
}

fn decode_pdf_bytes(bytes: &[u8]) -> String {
    if bytes.starts_with(&[0xFE, 0xFF]) {
        let mut u16s = Vec::new();
        for chunk in bytes[2..].chunks(2) {
            if chunk.len() == 2 {
                u16s.push(u16::from_be_bytes([chunk[0], chunk[1]]));
            }
        }
        return String::from_utf16_lossy(&u16s);
    }
    if let Ok(s) = std::str::from_utf8(bytes) {
        return s.to_string();
    }
    bytes.iter().map(|b| char::from(*b)).collect()
}

/// Parse a PDF decimal into 1/100 units without floating point.
pub fn parse_pdf_number_cp(raw: &str) -> Option<i32> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let negative = trimmed.starts_with('-');
    let unsigned = trimmed.trim_start_matches(['+', '-']);
    let mut parts = unsigned.split('.');
    let int_part = parts.next().unwrap_or("0");
    let frac = parts.next().unwrap_or("");
    if parts.next().is_some() {
        return None;
    }
    if !int_part.chars().all(|c| c.is_ascii_digit()) || !frac.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let mut value: i32 = if int_part.is_empty() {
        0
    } else {
        int_part.parse().ok()?
    };
    value = value.checked_mul(100)?;
    let mut frac_cp = 0i32;
    let bytes = frac.as_bytes();
    if !bytes.is_empty() {
        frac_cp = i32::from(bytes[0] - b'0') * 10;
    }
    if bytes.len() >= 2 {
        frac_cp += i32::from(bytes[1] - b'0');
    }
    if bytes.len() >= 3 && bytes[2] >= b'5' {
        frac_cp += 1;
    }
    value = value.checked_add(frac_cp)?;
    if negative {
        value = value.checked_neg()?;
    }
    Some(value)
}

fn dict_has_type(dict: &[u8], ty: &[u8]) -> bool {
    find_slice(dict, ty).is_some()
}

fn dict_has_name(dict: &[u8], name: &[u8]) -> bool {
    find_slice(dict, name).is_some()
}

fn find_slice(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

fn skip_ws_bytes(bytes: &[u8]) -> &[u8] {
    let mut i = 0;
    while i < bytes.len() && bytes[i].is_ascii_whitespace() {
        i += 1;
    }
    &bytes[i..]
}
