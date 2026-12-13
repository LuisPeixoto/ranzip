//! What every adapter needs to put the images of a request on the wire (ADR-0107): the bytes by the hash a message holds, in the
//! form each API wants. An image whose bytes did not come with the request is never sent half: its place in the text says it was
//! there.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use ranzip_core::{ImageRef, Message, ModelRequest};

/// An image ready to send: its media type and its bytes in base64.
pub struct Wire {
    /// The media type.
    pub mime: String,
    /// The file, in base64.
    pub base64: String,
}

impl Wire {
    /// `data:image/png;base64,…`, which Chat Completions and Responses take as a URL.
    pub fn data_url(&self) -> String {
        format!("data:{};base64,{}", self.mime, self.base64)
    }
}

/// The images of one message that can be sent, and a note in words for each one that cannot (its bytes are not in the request).
pub fn wire(request: &ModelRequest, message: &Message) -> (Vec<(ImageRef, Wire)>, Vec<String>) {
    let mut ready = Vec::new();
    let mut notes = Vec::new();
    for image in &message.images {
        match request.image_data.get(&image.hash) {
            Some(bytes) if image.is_well_formed() => {
                ready.push((
                    image.clone(),
                    Wire { mime: image.mime.clone(), base64: STANDARD.encode(bytes.as_slice()) },
                ));
            }
            _ => notes.push(image.note("its bytes were not available")),
        }
    }
    (ready, notes)
}

/// The text of a message with the notes of the images that could not be sent after it.
pub fn text_with(message: &Message, notes: &[String]) -> String {
    if notes.is_empty() {
        return message.content.clone();
    }
    let mut text = message.content.clone();
    for note in notes {
        if !text.is_empty() {
            text.push('\n');
        }
        text.push_str(note);
    }
    text
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use ranzip_core::{Image, sample_png};

    use super::*;

    fn request_with(hold_bytes: bool) -> (ModelRequest, Message) {
        let image = Image::read(sample_png()).unwrap();
        let message = Message::user("look").with_images(vec![image.reference("logo")]);
        let mut request = ModelRequest { messages: vec![message.clone()], ..Default::default() };
        if hold_bytes {
            request.image_data.insert(image.hash(), Arc::new(sample_png()));
        }
        (request, message)
    }

    #[test]
    fn an_image_with_its_bytes_is_sent_as_base64() {
        let (request, message) = request_with(true);
        let (ready, notes) = wire(&request, &message);
        assert!(notes.is_empty());
        assert!(ready[0].1.data_url().starts_with("data:image/png;base64,iVBOR"));
    }

    #[test]
    fn an_image_without_its_bytes_is_a_note_and_nothing_is_sent() {
        let (request, message) = request_with(false);
        let (ready, notes) = wire(&request, &message);
        assert!(ready.is_empty());
        assert!(text_with(&message, &notes).contains("its bytes were not available"));
    }
}
