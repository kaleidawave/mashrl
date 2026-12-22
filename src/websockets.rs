use super::http;
use super::source::Source;
use std::io::Write;
use std::net::{TcpListener, ToSocketAddrs};

#[allow(nonstandard_style)]
pub(crate) mod OP_CODE {
	// Continuation = 0,
	pub const TEXT: u8 = 1;
	pub const BINARY: u8 = 2;
	pub const CLOSE: u8 = 8;
	pub const PING: u8 = 9;
	pub const PONG: u8 = 10;
}

#[derive(Debug)]
pub enum Message {
	Text(String),
	Binary(Vec<u8>),
	Close {
		/// <https://www.rfc-editor.org/info/rfc6455/#section-7.4.1>
		code: u16,
		/// may be empty
		reason: String,
	},
	Ping {
		application_data: Option<Vec<u8>>,
	},
	Pong,
}

impl Message {
	pub fn standard_close() -> Self {
		Self::Close { code: 1000, reason: String::new() }
	}

	pub fn ping() -> Self {
		Self::Ping { application_data: None }
	}

	pub fn as_text(&self) -> Option<&str> {
		if let Self::Text(s) = self { Some(s) } else { None }
	}
}

// pub struct Client(pub(crate) Source);
pub struct Client(pub Source);

impl Client {
	pub fn connect(url: &str, key: &[u8; 16]) -> Result<Self, Box<dyn std::error::Error>> {
		if let Some((protocol @ ("ws" | "wss"), host)) = url.split_once("://") {
			use native_tls::TlsConnector;
			use std::net::TcpStream;

			let (domain, url) = if let Some((domain, _port)) = host.rsplit_once(':') {
				(domain, host.to_owned())
			} else {
				// https://developer.mozilla.org/en-US/docs/Web/HTTP/Reference/Headers/Host
				// "If no port is included, the default port for the service requested is
				// implied (e.g., 443 for an HTTPS URL, and 80 for an HTTP URL)."
				let port = 443;
				let domain = host;
				(domain, format!("{domain}:{port}"))
			};

			let (host, path) = url.split_once('/').unwrap_or((&url, ""));

			let tcp_stream = TcpStream::connect(host)?;

			let mut stream = if protocol == "wss" {
				let connector = TlsConnector::new()?;
				let tls_stream = connector.connect(domain, tcp_stream)?;
				Source::TlsStream {
					stream: tls_stream,
					connector_and_domain: (connector, domain.to_string()),
				}
			} else {
				Source::TcpStream(tcp_stream)
			};

			let key = accept::base64_encode(key);

			{
				// TODO should use header/Response abstraction
				write!(&mut stream, "GET /{path} HTTP/1.1\r\n")?;
				write!(&mut stream, "Host: {host}\r\n")?;
				write!(&mut stream, "Upgrade: websocket\r\n")?;
				write!(&mut stream, "Connection: upgrade\r\n")?;
				write!(&mut stream, "Sec-WebSocket-Key: {key}\r\n")?;
				write!(&mut stream, "Sec-WebSocket-Version: 13\r\n")?;
				stream.write_all(b"\r\n")?;

				let response = crate::parse_http_response(&mut stream)?;

				// dbg!(response.code, response.headers);
				assert_eq!(response.code, crate::http::ResponseCode::SWITCHING_PROTOCOLS);
				let accept = accept::get_accept(&key);
				assert_eq!(response.headers.get("Sec-WebSocket-Accept"), Some(accept.as_str()));

				stream.flush()?;
				// let stream = response.body.raw().into_inner();
				// assert_eq!(stream.buffer(), &[]);
			}

			Ok(Client(stream))
		} else {
			panic!("invalid {url:?}");
		}
	}

	pub fn try_clone(&self) -> std::io::Result<Self> {
		self.0.try_clone().map(Self)
	}

	// TODO with drop this could close twice :(
	// pub fn close(mut self) -> std::io::Result<()> {
	// 	self.write(Message::standard_close())
	// }
}

impl Client {
	pub fn write(&mut self, message: Message) -> std::io::Result<()> {
		write_message(&mut self.0, message)
	}
}

impl Client {
	pub fn read(&mut self) -> std::io::Result<Message> {
		read_message(&mut self.0)
	}
}

// WIP
impl Drop for Client {
	fn drop(&mut self) {
		// TODO cannot unwrap
		let _ = self.write(Message::standard_close());
	}
}

fn write_message(stream: &mut impl std::io::Write, message: Message) -> std::io::Result<()> {
	fn write_length_and_masked(
		stream: &mut impl std::io::Write,
		mask: Option<[u8; 4]>,
		bytes: &[u8],
	) -> Result<(), std::io::Error> {
		let mask_byte = mask.is_some().then_some(0b1000_0000).unwrap_or_default();
		match bytes.len() {
			0..=125 => {
				let b = mask_byte | bytes.len() as u8;
				stream.write(&[b])?;
			}
			// u16::MAX as usize
			126..=65_535 => {
				stream.write(&[mask_byte | 126 as u8])?;
				stream.write(&u16::to_be_bytes(bytes.len() as u16))?;
			}
			_ => {
				stream.write(&[mask_byte | 127 as u8])?;
				stream.write(&u64::to_be_bytes(bytes.len() as u64))?;
			}
		}
		if let Some(mask) = mask {
			stream.write(&mask)?;
			for chunk in bytes.chunks(4) {
				stream.write(&[
					chunk[0] ^ mask[0],
					chunk.get(1).copied().unwrap_or_default() ^ mask[1],
					chunk.get(2).copied().unwrap_or_default() ^ mask[2],
					chunk.get(3).copied().unwrap_or_default() ^ mask[3],
				])?;
			}
		} else {
			stream.write(bytes)?;
		}
		Ok(())
	}

	let byte: u8 = 0b1000_0000;
	match message {
		Message::Text(text) => {
			stream.write(&[byte | OP_CODE::TEXT])?;
			// No mask
			write_length_and_masked(stream, Some([67, 12, 34, 12]), text.as_bytes())?;
		}
		Message::Binary(content) => {
			stream.write(&[byte | OP_CODE::BINARY])?;
			// No mask
			write_length_and_masked(stream, Some([67, 12, 34, 12]), &content)?;
		}
		// Could write fields here
		Message::Close { code: _, reason: _ } => {
			stream.write(&[byte | OP_CODE::CLOSE, 0])?;
		}
		Message::Ping { application_data } => {
			if let Some(_application_data) = application_data {
				todo!();
			} else {
				stream.write(&[byte | OP_CODE::PING, 0])?;
			}
		}
		Message::Pong => {
			stream.write(&[byte | OP_CODE::PONG, 0])?;
		}
	}
	stream.flush()?;
	Ok(())
}

fn read_message(stream: &mut impl std::io::Read) -> std::io::Result<Message> {
	let (first, second) = {
		let mut buffer = [0u8; 2];
		stream.read_exact(&mut buffer)?;
		(buffer[0], buffer[1])
	};

	let _fin = first & 0b1000_0000 != 0;
	let _rsv1 = first & 0b0100_0000;
	let _rsv2 = first & 0b0010_0000;
	let _rsv3 = first & 0b0001_0000;
	let opcode = first & 0b1111;

	let masked = second & 0b1000_0000 != 0;

	// mut
	let mut payload_length: u64 = (second & 0b0111_1111).into();

	if payload_length == 126 {
		let mut buffer = [0u8; 2];
		stream.read_exact(&mut buffer)?;
		payload_length = u16::from_be_bytes(buffer) as u64;
	} else if payload_length == 127 {
		let mut buffer = [0u8; 8];
		stream.read_exact(&mut buffer)?;
		// TODO msb = 0?
		payload_length = u64::from_be_bytes(buffer);
	}

	let mask: [u8; 4] = if masked {
		let mut buffer = [0u8; 4];
		stream.read_exact(&mut buffer)?;
		buffer
	} else {
		[0; 4]
	};

	match opcode {
		OP_CODE::TEXT => {
			let mut payload = vec![0u8; payload_length as usize];
			stream.read_exact(&mut payload)?;
			for i in 0..payload.len() {
				payload[i] ^= mask[i % 4];
			}
			// TODO `String::from_utf8` ?
			let text = String::from_utf8_lossy(&payload).into_owned();
			Ok(Message::Text(text))
		}
		OP_CODE::BINARY => {
			let mut payload = vec![0u8; payload_length as usize];
			stream.read_exact(&mut payload)?;
			for i in 0..payload.len() {
				payload[i] ^= mask[i % 4];
			}
			Ok(Message::Binary(payload))
		}
		OP_CODE::CLOSE => {
			let mut payload = vec![0u8; payload_length as usize];
			stream.read_exact(&mut payload)?;
			for i in 0..payload.len() {
				payload[i] ^= mask[i % 4];
			}
			let (code, reason) = payload.split_at(2);
			// I think
			let code = u16::from_le_bytes([code[1], code[0]]);
			// TODO `String::from_utf8` ?
			let reason = String::from_utf8_lossy(reason).into_owned();
			Ok(Message::Close { code, reason })
		}
		OP_CODE::PING => {
			let mut application_data = vec![0u8; payload_length as usize];
			stream.read_exact(&mut application_data)?;
			for i in 0..application_data.len() {
				application_data[i] ^= mask[i % 4];
			}
			Ok(Message::Ping { application_data: Some(application_data) })
		}
		OP_CODE::PONG => Ok(Message::Pong),
		_ => {
			panic!("Unknown opcode {opcode:?}");
		}
	}
}

#[cfg(feature = "server")]
pub fn open_http_and_websocket_server<RB: std::io::Read>(
	port: impl ToSocketAddrs,
	mut callback: impl for<'a> FnMut(
		http::Request<'a, crate::server::Body<'a, crate::server::TCP>>,
	) -> http::Response<'static, RB>,
	mut websocket_callback: impl FnMut(Client),
) -> Result<(), Box<dyn std::error::Error>> {
	use std::io::Write;

	let listener = TcpListener::bind(port)?;

	for mut stream in listener.incoming().flatten() {
		let Ok(request) = crate::server::parse_request(&mut stream) else {
			use std::io::Write;
			eprintln!("bad request");

			let _ = write!(&mut stream, "HTTP/1.1 400 Bad Request\r\n");
			// TODO headers
			stream.write_all(b"\r\n").unwrap();
			stream.write_all(b"\r\n").unwrap();
			continue;
		};

		if let Some("websocket") = request.headers.get("Upgrade") {
			let key = request.headers.get("Sec-WebSocket-Key").unwrap().to_owned();
			drop(request);

			stream.write_all(b"HTTP/1.1 101 Switching Protocols\r\n")?;
			stream.write_all(b"Upgrade: websocket\r\n")?;
			stream.write_all(b"Connection: Upgrade\r\n")?;

			{
				let accept = accept::get_accept(&key);
				stream.write_all(b"Sec-WebSocket-Accept: ")?;
				stream.write_all(accept.as_bytes())?;
				stream.write_all(b"\r\n")?;
			}
			stream.write_all(b"\r\n")?;
			stream.flush()?;

			websocket_callback(Client(Source::TcpStream(stream)));
		} else {
			let mut response = callback(request);

			{
				// TODO http2 and http3?
				stream.write_all(b"HTTP/1.1 ")?;
				// TODO custom codes
				let code = response.code.to_str();
				stream.write_all(code.as_bytes())?;
				stream.write_all(b"\r\n")?;

				debug_assert!(
					response.headers.is_valid(),
					"Invalid headers {headers:?}",
					headers = &response.headers.0
				);
				// TODO trim end
				stream.write_all(response.headers.0.trim_end().as_bytes())?;
				stream.write_all(b"\r\n")?;
				stream.write_all(b"\r\n")?;

				std::io::copy(&mut response.body, &mut stream)?;
			}
		}
	}

	Ok(())
}

pub mod accept {
	/// ```rust
	/// use mashrl::websockets::accept::get_accept;
	/// let (key, accept) = ("dGhlIHNhbXBsZSBub25jZQ==", "s3pPLMBiTxaQ9kYGzzhZRbK+xOo=");
	/// assert_eq!(get_accept(key), accept);
	/// ```
	pub fn get_accept(key: &str) -> String {
		const MAGIC: &str = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11";

		let concat = format!("{key}{MAGIC}");
		let hash = sha1_160(concat.as_bytes()).unwrap();
		let accept = base64_encode(&*hash);
		accept
	}

	/// ```rust
	/// use mashrl::websockets::accept::base64_encode;
	/// assert_eq!(base64_encode(b"Many hands make light work."), "TWFueSBoYW5kcyBtYWtlIGxpZ2h0IHdvcmsu");
	/// assert_eq!(base64_encode(b""), "");
	/// assert_eq!(base64_encode(b"M"), "TQ==");
	/// assert_eq!(base64_encode(b"Ma"), "TWE=");
	/// assert_eq!(base64_encode(b"Man"), "TWFu");
	/// assert_eq!(base64_encode(b"Many"), "TWFueQ==");
	/// ```
	#[must_use]
	pub fn base64_encode(input: &[u8]) -> String {
		static ALPHABET: &[u8] =
			b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

		let mut buf = String::new();
		let mut acc: u8 = 0;
		for (idx, byte) in input.iter().copied().enumerate() {
			let offset = idx % 3;
			// AAAAAAAABBBBBBBBCCCCCCCC idx
			// aaaaaabbbbbbccccccdddddd
			match offset {
				0 => {
					let key = byte & 0b1111_1100;
					buf.push(ALPHABET[(key >> 2) as usize] as char);
					acc = byte << 6;
				}
				1 => {
					let key = acc | (byte & 0b1111_0000) >> 2;
					buf.push(ALPHABET[(key >> 2) as usize] as char);
					acc = byte << 4;
				}
				2 => {
					let key = acc | (byte & 0b1100_0000) >> 4;
					buf.push(ALPHABET[(key >> 2) as usize] as char);
					acc = byte << 2;

					// let key = acc | (byte & 0b0000_0000) >> 8; implies key = acc;
					buf.push(ALPHABET[(acc >> 2) as usize] as char);
					acc = 0;
				}
				_ => unreachable!(),
			}
		}

		if !buf.len().is_multiple_of(4) {
			buf.push(ALPHABET[(acc >> 2) as usize] as char);
		}

		let padding = match buf.len() % 4 {
			2 => "==",
			3 => "=",
			_ => "",
		};
		buf.push_str(padding);

		buf
	}

	/// The [`SHA-1` function](https://en.wikipedia.org/wiki/SHA-1)
	///
	/// ```rust
	/// assert_eq!(sha1(""), "da39a3ee5e6b4b0d3255bfef95601890afd80709");
	/// assert_eq!(sha1("abc"), "a9993e364706816aba3e25717850c26c9cd0d89d");
	/// assert_eq!(sha1("The quick brown fox jumps over the lazy dog"), "2fd4e1c67a2d28fced849ee1bb76e7391b93eb12");
	///
	/// fn sha1(on: &str) -> String {
	/// 	to_hex(&*mashrl::websockets::accept::sha1_160(on.as_bytes()).unwrap())
	/// }
	///
	/// fn to_hex(bytes: &[u8]) -> String {
	/// 	use std::fmt::Write;
	///
	/// 	let mut buf = String::new();
	/// 	for byte in bytes {
	/// 		let _ = write!(&mut buf, "{byte:02x}");
	/// 	}
	/// 	buf
	/// }
	/// ```
	pub fn sha1_160(mut input: impl std::io::Read) -> std::io::Result<Box<[u8; 20]>> {
		let mut h0: u32 = 0x67452301;
		let mut h1: u32 = 0xefcdab89;
		let mut h2: u32 = 0x98badcfe;
		let mut h3: u32 = 0x10325476;
		let mut h4: u32 = 0xc3d2e1f0;

		let mut total_read: usize = 0;

		let mut length_only_buffer = false;
		loop {
			let mut chunk: [u32; 80] = [0u32; 80];

			let last = if length_only_buffer {
				true
			} else {
				let mut inner = [0u8; 64];
				let mut read = input.read(&mut inner)?;
				total_read += read;
				let last = if read < 64 {
					inner[read] = 0b1000_0000;
					read += 1;
					if read > 56 {
						length_only_buffer = true;
						false
					} else {
						true
					}
				} else {
					false
				};

				for (byte, value) in chunk.iter_mut().zip(inner.as_chunks::<4>().0) {
					*byte = u32::from_be_bytes(*value);
				}

				last
			};

			if last {
				// write length
				let ml: u64 = total_read as u64 * 8;
				let [a, b, c, d, e, f, g, h] = ml.to_be_bytes();
				chunk[14] = u32::from_be_bytes([a, b, c, d]);
				chunk[15] = u32::from_be_bytes([e, f, g, h]);
			}

			// Message schedule: extend the sixteen 32-bit words into eighty 32-bit words:
			for i in 16..chunk.len() {
				let temp = chunk[i - 3] ^ chunk[i - 8] ^ chunk[i - 14] ^ chunk[i - 16];
				// Note 3: SHA-0 differs by not having this leftrotate.
				chunk[i] = u32::rotate_left(temp, 1);
			}

			let mut a: u32 = h0;
			let mut b: u32 = h1;
			let mut c: u32 = h2;
			let mut d: u32 = h3;
			let mut e: u32 = h4;

			for i in 0..chunk.len() {
				let (f, k) = match i {
					0..=19 => ((b & c) | (!b & d), 0x5A827999),
					20..=39 => (b ^ c ^ d, 0x6ED9EBA1),
					40..=59 => (b & c | b & d | c & d, 0x8F1BBCDC),
					_ => (b ^ c ^ d, 0xCA62C1D6),
				};

				let temp = a.rotate_left(5);
				let temp = temp.wrapping_add(f);
				let temp = temp.wrapping_add(e);
				let temp = temp.wrapping_add(k);
				let temp = temp.wrapping_add(chunk[i]);

				e = d;
				d = c;
				c = b.rotate_left(30);
				b = a;
				a = temp;
			}

			h0 = h0.wrapping_add(a);
			h1 = h1.wrapping_add(b);
			h2 = h2.wrapping_add(c);
			h3 = h3.wrapping_add(d);
			h4 = h4.wrapping_add(e);

			if last {
				break;
			}
		}

		let source: [u32; 5] = [h0, h1, h2, h3, h4];
		let mut out = [0u8; 20];

		// Split the result array into mutable 4-byte chunks and zip with the u32s
		for (chunk, hi) in out.as_chunks_mut::<4>().0.iter_mut().zip(source.iter()) {
			chunk.copy_from_slice(&hi.to_be_bytes());
		}

		Ok(Box::new(out))
	}
}
