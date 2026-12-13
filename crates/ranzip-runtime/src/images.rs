//! Getting the images of a request ready for the model (ADR-0107): the messages hold only references, so the bytes are read from
//! the store just before the call. An image that is gone, damaged or not well formed is left out with a note in the text, never
//! silently.

use std::collections::BTreeMap;
use std::sync::Arc;

use ranzip_core::{ExecutionRepository, ModelRequest, TenantId, drop_images, limit_images};

/// Limit the images of a request and load the bytes of the ones that stay.
pub(crate) async fn load(repository: &dyn ExecutionRepository, tenant: &TenantId, request: &mut ModelRequest) {
    if request.messages.iter().all(|m| m.images.is_empty()) {
        return;
    }
    limit_images(&mut request.messages);
    let mut found: BTreeMap<String, Arc<Vec<u8>>> = BTreeMap::new();
    let mut missing: BTreeMap<String, String> = BTreeMap::new();
    for image in request.messages.iter().flat_map(|m| m.images.iter()) {
        if found.contains_key(&image.hash) || missing.contains_key(&image.hash) {
            continue;
        }
        if !image.is_well_formed() {
            missing.insert(image.hash.clone(), "its reference is not valid".into());
            continue;
        }
        match repository.image(tenant, &image.hash).await {
            Ok(Some(stored)) => {
                found.insert(image.hash.clone(), Arc::new(stored.bytes));
            }
            Ok(None) => {
                missing.insert(image.hash.clone(), "it is no longer kept".into());
            }
            Err(error) => {
                tracing::warn!(%error, hash = %image.hash, "an image could not be read from the store");
                missing.insert(image.hash.clone(), "it could not be read".into());
            }
        }
    }
    drop_images(&mut request.messages, |image| missing.get(&image.hash).cloned());
    request.image_data = found;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::MemoryRepository;
    use ranzip_core::{Image, Message, Timestamp, sample_png};

    fn request_with(reference: ranzip_core::ImageRef) -> ModelRequest {
        ModelRequest { messages: vec![Message::user("look").with_images(vec![reference])], ..Default::default() }
    }

    #[tokio::test]
    async fn the_bytes_of_a_kept_image_come_with_the_request() {
        let repo = MemoryRepository::new();
        let image = Image::read(sample_png()).unwrap();
        repo.put_image(&TenantId::local(), image.stored(), Timestamp(1)).await.unwrap();
        let mut request = request_with(image.reference("logo"));
        load(&repo, &TenantId::local(), &mut request).await;
        assert_eq!(request.messages[0].images.len(), 1);
        assert_eq!(request.image_data[&image.hash()].as_slice(), sample_png().as_slice());
    }

    #[tokio::test]
    async fn an_image_that_is_gone_becomes_a_note_and_the_call_goes_on() {
        let repo = MemoryRepository::new();
        let image = Image::read(sample_png()).unwrap();
        let mut request = request_with(image.reference("logo"));
        load(&repo, &TenantId::local(), &mut request).await;
        assert!(request.messages[0].images.is_empty());
        assert!(
            request.messages[0].content.contains("“logo”") && request.messages[0].content.contains("no longer kept")
        );
        assert!(request.image_data.is_empty());
    }

    #[tokio::test]
    async fn a_reference_that_names_a_path_is_never_looked_up() {
        let repo = MemoryRepository::new();
        let mut reference = Image::read(sample_png()).unwrap().reference("x");
        reference.hash = "../../etc/passwd".into();
        let mut request = request_with(reference);
        load(&repo, &TenantId::local(), &mut request).await;
        assert!(request.messages[0].images.is_empty());
        assert!(request.messages[0].content.contains("not valid"));
    }

    #[tokio::test]
    async fn another_tenants_image_is_not_found() {
        let repo = MemoryRepository::new();
        let image = Image::read(sample_png()).unwrap();
        repo.put_image(&TenantId::new("other").unwrap(), image.stored(), Timestamp(1)).await.unwrap();
        let mut request = request_with(image.reference("logo"));
        load(&repo, &TenantId::local(), &mut request).await;
        assert!(request.messages[0].images.is_empty());
    }
}
