use crate::http;

pub type DynRead = Box<dyn std::io::Read + Send + 'static>;

pub fn serve_file(path: &std::path::Path) -> http::Response<'static, DynRead> {
	let mut headers = http::Headers::empty();

	if let Some(extension) = path.extension().and_then(std::ffi::OsStr::to_str) {
		headers.append(
			"Content-Type",
			crate::server::mimetypes::get_mimetype_from_extension(extension),
		);
	}

	headers.append("Connection", "close");
	if let Ok(file) = std::fs::File::open(path) {
		let size = file.metadata().unwrap().len();
		headers.append("Content-Length", &size.to_string());
		http::Response { code: http::ResponseCode::OK, headers, body: Box::new(file) }
	} else {
		http::Response {
			code: http::ResponseCode::NOT_FOUND,
			headers,
			body: Box::new(std::io::empty()),
		}
	}
}

pub fn serve_file_dangerous_across_origin(
	path: &std::path::Path,
) -> http::Response<'static, DynRead> {
	let mut headers = http::Headers::empty();

	if let Some(extension) = path.extension().and_then(std::ffi::OsStr::to_str) {
		headers.append(
			"Content-Type",
			crate::server::mimetypes::get_mimetype_from_extension(extension),
		);
	}

	headers.append("Connection", "close");
	headers.append("Access-Control-Allow-Origin", "*");

	if let Ok(file) = std::fs::File::open(path) {
		let size = file.metadata().unwrap().len();
		headers.append("Content-Length", &size.to_string());
		http::Response { code: http::ResponseCode::OK, headers, body: Box::new(file) }
	} else {
		http::Response {
			code: http::ResponseCode::NOT_FOUND,
			headers,
			body: Box::new(std::io::empty()),
		}
	}
}
