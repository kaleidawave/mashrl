/// SSE is not part of the HTTP specification
/// <https://html.spec.whatwg.org/multipage/server-sent-events.html>
#[cfg(feature = "sse")]
pub mod server_sent_events {
	use std::io::{BufRead, BufReader, Lines, Read};

	#[derive(Default, Debug)]
	pub struct ServerSentEvent {
		/// given by the `event` field
		pub name: Option<String>,
		pub data: String,
		pub id: Option<String>,
		pub retry: Option<usize>,
	}

	pub struct ServerSentEventReader<T>(Lines<BufReader<T>>);

	impl<T: Read> ServerSentEventReader<T> {
		pub fn new(input: T) -> Self {
			Self(BufRead::lines(BufReader::new(input)))
		}
	}

	impl<T: Read> Iterator for ServerSentEventReader<T> {
		type Item = ServerSentEvent;

		fn next(&mut self) -> Option<Self::Item> {
			let mut cur = ServerSentEvent::default();
			for line in self.0.by_ref() {
				// TODO
				let line = line.unwrap();
				if line.is_empty() {
					break;
				}
				if let Some((key, value)) = line.split_once(':') {
					let value = value.strip_prefix(' ').unwrap_or(value);
					match key {
						"data" => {
							cur.data = value.to_owned();
						}
						"event" => {
							cur.name = Some(value.to_owned());
						}
						"id" => {
							cur.id = Some(value.to_owned());
						}
						"retry" => {
							cur.retry = Some(value.parse().unwrap());
						}
						_ => {}
					}
				}
			}
			Some(cur)
		}
	}
}
