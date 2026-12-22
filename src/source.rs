use std::io::{self, Read, Write};
use std::net::TcpStream;

pub enum Source {
	TcpStream(TcpStream),
	TlsStream {
		stream: native_tls::TlsStream<TcpStream>,
		connector_and_domain: (native_tls::TlsConnector, String),
	},
}

impl Write for Source {
	fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
		match self {
			Source::TcpStream(stream) => stream.write(buf),
			Source::TlsStream { stream, .. } => stream.write(buf),
		}
	}

	fn flush(&mut self) -> io::Result<()> {
		match self {
			Source::TcpStream(stream) => stream.flush(),
			Source::TlsStream { stream, .. } => stream.flush(),
		}
	}
}

impl Read for Source {
	fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
		match self {
			Source::TcpStream(stream) => stream.read(buf),
			Source::TlsStream { stream, .. } => stream.read(buf),
		}
	}
}

impl Source {
	pub fn try_clone(&self) -> io::Result<Self> {
		match self {
			Source::TcpStream(stream) => stream.try_clone().map(Self::TcpStream),
			Source::TlsStream { stream, connector_and_domain } => {
				// I think this is okay?
				let (connector, domain) = connector_and_domain;
				let tcp_stream = stream.get_ref().try_clone()?;
				let tls_stream = connector.connect(domain, tcp_stream).unwrap();
				Ok(Source::TlsStream {
					stream: tls_stream,
					connector_and_domain: connector_and_domain.clone(),
				})
			}
		}
	}
}
