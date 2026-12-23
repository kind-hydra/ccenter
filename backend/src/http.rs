use std::io::{self, Cursor, Read, Write};
use std::net::TcpStream;
use std::time::{Duration, Instant};
#[derive(Clone, PartialEq, Eq)]
pub enum Method { Get, Post, Options, Other }
pub struct Header { pub field: String, pub value: String }
impl Header {
pub fn from_bytes(f: impl AsRef<[u8]>, v: impl AsRef<[u8]>) -> Result<Header, ()> {
let f = f.as_ref(); let v = v.as_ref();
if f.is_empty() || f.iter().any(|&b| b < 0x20 || b == 0x7f) { return Err(()); }
if v.iter().any(|&b| (b < 0x20 && b != b'\t') || b == 0x7f) { return Err(()); }
Ok(Header { field: String::from_utf8_lossy(f).into_owned(), value: String::from_utf8_lossy(v).into_owned() })
}
}
impl std::fmt::Display for Header {
fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { write!(f, "{}: {}", self.field, self.value) }
}
pub struct Response { status: u16, headers: Vec<Header>, body: Vec<u8> }
impl Response {
pub fn from_string(s: String) -> Response { Response { status: 200, headers: Vec::new(), body: s.into_bytes() } }
pub fn from_data(d: Vec<u8>) -> Response { Response { status: 200, headers: Vec::new(), body: d } }
pub fn empty(status: u16) -> Response { Response { status, headers: Vec::new(), body: Vec::new() } }
pub fn with_status_code(mut self, c: u16) -> Response { self.status = c; self }
pub fn with_header(mut self, h: Header) -> Response { self.headers.push(h); self }
}
fn reason(c: u16) -> &'static str { match c { 200=>"OK",204=>"No Content",400=>"Bad Request",403=>"Forbidden",404=>"Not Found",408=>"Request Timeout",409=>"Conflict",413=>"Payload Too Large",429=>"Too Many Requests",431=>"Request Header Fields Too Large",503=>"Service Unavailable",_=>"Status" } }
fn write_head(stream: &mut TcpStream, status: u16, headers: &[Header], body: &[u8]) -> io::Result<()> {
let mut h = format!("HTTP/1.1 {} {}\r\n", status, reason(status));
let mut have_len = false;
for x in headers { h.push_str(&x.field); h.push_str(": "); h.push_str(&x.value); h.push_str("\r\n"); if x.field.eq_ignore_ascii_case("content-length") { have_len = true; } }
if !have_len { h.push_str(&format!("Content-Length: {}\r\n", body.len())); }
h.push_str("Connection: close\r\n\r\n");
stream.write_all(h.as_bytes())?; stream.write_all(body)?; stream.flush()?;
let _ = stream.shutdown(std::net::Shutdown::Both); Ok(())
}
pub fn reject(mut stream: TcpStream, code: u16) -> io::Result<()> { write_head(&mut stream, code, &[], b"{}") }
struct BodyReader { stream: TcpStream, buf: Cursor<Vec<u8>>, remaining: u64, start: Instant, total: Duration }
impl Read for BodyReader {
fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
if self.remaining == 0 { return Ok(0); }
if self.start.elapsed() > self.total { return Err(io::Error::new(io::ErrorKind::TimedOut, "body deadline")); }
let want = out.len().min(self.remaining as usize);
let b = &mut out[..want];
let n = if (self.buf.position() as usize) < self.buf.get_ref().len() { self.buf.read(b)? } else { self.stream.read(b)? };
self.remaining -= n as u64;
Ok(n)
}
}
pub struct Request { method: Method, url: String, headers: Vec<Header>, reader: BodyReader, peer: Option<std::net::SocketAddr> }
impl Request {
pub fn method(&self) -> &Method { &self.method }
pub fn url(&self) -> &str { &self.url }
pub fn headers(&self) -> &[Header] { &self.headers }
pub fn as_reader(&mut self) -> &mut dyn Read { &mut self.reader }
pub fn remote_addr(&self) -> Option<std::net::SocketAddr> { self.peer }
pub fn respond(mut self, r: Response) -> io::Result<()> { write_head(&mut self.reader.stream, r.status, &r.headers, &r.body) }
}
fn find(hay: &[u8], needle: &[u8]) -> Option<usize> { hay.windows(needle.len()).position(|w| w == needle) }
pub fn parse(mut stream: TcpStream, header_deadline: Duration, body_deadline: Duration) -> io::Result<Request> {
stream.set_read_timeout(Some(Duration::from_secs(2)))?;
stream.set_write_timeout(Some(Duration::from_secs(5)))?;
let start = Instant::now();
let mut buf: Vec<u8> = Vec::with_capacity(1024); let mut tmp = [0u8; 1024];
let end;
loop {
if start.elapsed() > header_deadline { let _ = reject(stream, 408); return Err(io::Error::new(io::ErrorKind::TimedOut, "header deadline")); }
if buf.len() > 64 * 1024 { let _ = reject(stream, 431); return Err(io::Error::new(io::ErrorKind::InvalidData, "headers too large")); }
let n = stream.read(&mut tmp)?;
if n == 0 { return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "eof")); }
buf.extend_from_slice(&tmp[..n]);
if let Some(p) = find(&buf, b"\r\n\r\n") { end = p; break; }
}
let head = String::from_utf8_lossy(&buf[..end]);
let mut lines = head.split("\r\n");
let rl = lines.next().unwrap_or("");
let mut it = rl.split(' ');
let method = match it.next().unwrap_or("") { "GET" => Method::Get, "POST" => Method::Post, "OPTIONS" => Method::Options, _ => Method::Other };
let url = it.next().unwrap_or("/").to_string();
let mut headers = Vec::new();
for l in lines { if let Some((f, v)) = l.split_once(':') { headers.push(Header { field: f.trim().to_string(), value: v.trim().to_string() }); } }
let leftover = buf[end + 4..].to_vec();
let peer = stream.peer_addr().ok();
let cl = headers.iter().find(|h| h.field.eq_ignore_ascii_case("content-length")).and_then(|h| h.value.parse::<u64>().ok()).unwrap_or(0);
Ok(Request { method, url, headers, peer, reader: BodyReader { stream, buf: Cursor::new(leftover), remaining: cl, start: Instant::now(), total: body_deadline } })
}
