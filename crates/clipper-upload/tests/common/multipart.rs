//! Reading back the multipart bodies recorded by the scripted server.
//!
//! Needs the `server` module beside it at the root of the test binary.
#![allow(dead_code)]

use crate::server::Recorded;

/// One field of a recorded multipart body.
#[derive(Debug)]
pub struct Field {
    pub name: String,
    pub file_name: Option<String>,
    pub data: Vec<u8>,
}

/// The fields of a recorded multipart request.
pub fn fields(request: &Recorded) -> Vec<Field> {
    let content_type = request.header("content-type").expect("content type");
    let boundary = content_type
        .split("boundary=")
        .nth(1)
        .expect("multipart boundary");
    let delimiter = format!("--{boundary}");
    let body = &request.body;
    let mut starts = Vec::new();
    let mut at = 0;
    while let Some(pos) = find(&body[at..], delimiter.as_bytes()) {
        starts.push(at + pos);
        at += pos + delimiter.len();
    }
    let mut out = Vec::new();
    for pair in starts.windows(2) {
        let part = &body[pair[0] + delimiter.len() + 2..pair[1] - 2];
        let head_end = find(part, b"\r\n\r\n").expect("part head");
        let head = String::from_utf8_lossy(&part[..head_end]).into_owned();
        let name = between(&head, "name=\"", "\"").expect("field name");
        let file_name = between(&head, "filename=\"", "\"");
        out.push(Field {
            name,
            file_name,
            data: part[head_end + 4..].to_vec(),
        });
    }
    out
}

pub fn field<'a>(fields: &'a [Field], name: &str) -> Option<&'a Field> {
    fields.iter().find(|f| f.name == name)
}

pub fn text(fields: &[Field], name: &str) -> Option<String> {
    field(fields, name).map(|f| String::from_utf8_lossy(&f.data).into_owned())
}

fn between(text: &str, open: &str, close: &str) -> Option<String> {
    let start = text.find(open)? + open.len();
    let end = text[start..].find(close)? + start;
    Some(text[start..end].to_owned())
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}
