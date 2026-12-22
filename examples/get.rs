use mashrl::{http, make_get_request};

// On httpbin.org, each client IP can make about 17 requests per second, and 2 per second to the
// body-echo endpoints (/post, /put, /patch, /delete, /anything and the others that send your request body back).

fn main() {
	let first = std::env::args().nth(1);
	match first.as_deref().unwrap_or("get") {
		"get" => {
			let response = make_get_request("httpbin.org", "get", http::Headers::empty()).unwrap();
			for (key, value) in &response.headers {
				if key == "content-type" {
					assert_eq!(value, "application/json");
				}
			}
			let body =
				std::io::read_to_string(response.body.get_reader(&response.headers)).unwrap();
			assert!(body.contains("\"Host\": \"httpbin.org\""));
			assert!(body.contains("\"method\": \"GET\""));
			assert!(body.contains("\"url\": \"https://httpbin.org/get\""));
			eprintln!("{body}");
		}
		#[cfg(feature = "decompress")]
		"gzip" => {
			let response = make_get_request("httpbin.org", "gzip", http::Headers::empty()).unwrap();

			eprintln!("Code {code}", code = response.code.0);

			for (key, value) in &response.headers {
				eprintln!("{key}: {value}");
			}

			let body =
				std::io::read_to_string(response.body.get_reader(&response.headers)).unwrap();
			eprintln!("{body}");
		}
		#[cfg(feature = "websockets")]
		"sse" => {
			sse();
		}
		command => {
			panic!("unknown {command:?}")
		}
	}
}

#[cfg(feature = "websockets")]
fn sse() {
	let response = make_get_request("echo.websocket.org", ".sse", http::Headers::empty()).unwrap();
	let body = response.body.get_reader(&response.headers);

	let entries = mashrl::extras::server_sent_events::ServerSentEventReader::new(body);

	for entry in entries.take(10) {
		eprintln!("{value}", value = entry.data);
	}
}
