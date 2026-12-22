use mashrl::{http, make_get_request};

#[test]
fn http_get() {
	let response = make_get_request("httpbin.org", "get", http::Headers::empty()).unwrap();
	for (key, value) in &response.headers {
		if key == "content-type" {
			assert_eq!(value, "application/json");
		}
	}
	let value = std::io::read_to_string(response.body.get_reader(&response.headers)).unwrap();
	assert!(value.contains("\"Host\": \"httpbin.org\""));
	assert!(value.contains("\"method\": \"GET\""));
	assert!(value.contains("\"url\": \"https://httpbin.org/get\""));
}

// TODO http_post
// TODO http_get_gzip
// TODO http_get_redirect
// TODO http_get_status
