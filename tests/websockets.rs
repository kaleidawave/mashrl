#[cfg(feature = "websockets")]
#[test]
fn websocket() {
	use mashrl::websockets::{Client, Message};
	let key = &[0u8; 16];
	let mut client = Client::connect("wss://echo.websocket.org", key).unwrap();

	let msg = client.read().unwrap();
	assert!(
		msg.as_text().is_some_and(|text| text.starts_with("Request served by ")),
		"{msg:?} did not start 'Request served by '"
	);

	client.write(Message::Text("message".to_owned())).unwrap();

	let msg = client.read().unwrap();
	assert!(
		msg.as_text().is_some_and(|text| text == "message"),
		"Server did not return 'message' {msg:?}"
	);

	drop(client);
}
