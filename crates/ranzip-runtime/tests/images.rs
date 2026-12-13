//! An image a tool returned reaches the model on the next call, and the conversation survives an image that cannot be kept (ADR-0107).

mod common;

use std::sync::Arc;

use async_trait::async_trait;
use base64::Engine as _;
use common::*;
use ranzip_core::{
    ExecutionEngine, ExecutionState as S, Tool, ToolAnnotations, ToolContext, ToolError, ToolRegistry, ToolSpec,
    sample_png,
};
use ranzip_runtime::{Engine, InMemoryToolRegistry, MemoryRepository};
use ranzip_sim::{ScriptedModel, Turn};
use serde_json::{Value, json};

/// A tool that returns a page title and a screenshot.
struct Look {
    spec: ToolSpec,
    answer: Value,
}

impl Look {
    fn new(answer: Value) -> Arc<Self> {
        let mut spec = ToolSpec::new("browser.look", "Look", "Looks at the page", json!({"type": "object"}));
        spec.annotations = ToolAnnotations::safe_read();
        Arc::new(Self { spec, answer })
    }
}

#[async_trait]
impl Tool for Look {
    fn spec(&self) -> &ToolSpec {
        &self.spec
    }

    async fn call(&self, _ctx: &ToolContext, _args: Value) -> Result<Value, ToolError> {
        Ok(self.answer.clone())
    }
}

fn engine_with(tool: Arc<Look>, model: Arc<ScriptedModel>) -> Engine {
    let tools = Arc::new(InMemoryToolRegistry::new());
    tools.register(tool).unwrap();
    Engine::builder(Arc::new(MemoryRepository::new()), model).tools(tools).config(fast_config()).build()
}

fn png_base64() -> String {
    base64::engine::general_purpose::STANDARD.encode(sample_png())
}

#[tokio::test]
async fn a_screenshot_a_tool_returned_is_shown_to_the_model_on_the_next_call() {
    let model = Arc::new(ScriptedModel::new([Turn::call("browser.look", json!({})), Turn::Say("I see it.".into())]));
    let tool = Look::new(json!({"title": "Login", "$images": [{"base64": png_base64(), "alt": "the login page"}]}));
    let engine = engine_with(tool, model.clone());
    let done = run(&engine, request("look at the page", &["browser.look"])).await;
    assert_eq!(done.state, S::Completed);
    let second = &model.requests()[1];
    let result =
        second.messages.iter().find(|m| m.tool_call_id.is_some()).expect("the tool result is in the conversation");
    assert_eq!(result.images.len(), 1);
    assert_eq!(result.images[0].alt, "the login page");
    assert_eq!(second.image_data[&result.images[0].hash].as_slice(), sample_png().as_slice());
    assert!(!result.content.contains(&png_base64()), "the bytes are not in the text");
}

#[tokio::test]
async fn a_result_with_a_picture_that_is_not_one_still_reaches_the_model_with_the_reason() {
    let model = Arc::new(ScriptedModel::new([Turn::call("browser.look", json!({})), Turn::Say("ok".into())]));
    let svg = base64::engine::general_purpose::STANDARD.encode("<svg onload=alert(1)/>");
    let engine = engine_with(Look::new(json!({"title": "x", "$images": [{"base64": svg}]})), model.clone());
    let done = run(&engine, request("look", &["browser.look"])).await;
    assert_eq!(done.state, S::Completed);
    let result = model.requests()[1].messages.iter().find(|m| m.tool_call_id.is_some()).cloned().unwrap();
    assert!(result.images.is_empty());
    assert!(result.content.contains("images_refused"), "{}", result.content);
}

fn picture_attachment(name: &str) -> ranzip_core::Attachment {
    let image = ranzip_core::Image::read(sample_png()).unwrap();
    ranzip_core::Attachment {
        name: name.into(),
        bytes: image.bytes().len() as u64,
        image: Some(image.reference(name)),
        image_data: Some(Arc::new(image.bytes().to_vec())),
        ..Default::default()
    }
}

#[tokio::test]
async fn a_picture_the_person_attached_is_kept_and_reaches_the_model_as_untrusted_data() {
    let model = Arc::new(ScriptedModel::new([Turn::Say("A logo.".into())]));
    let engine = Engine::builder(Arc::new(MemoryRepository::new()), model.clone()).config(fast_config()).build();
    let mut new = request("What is in the attached picture?", &[]);
    new.request.attachments = vec![picture_attachment("logo.png")];
    let done = run(&engine, new).await;
    assert_eq!(done.state, S::Completed);
    let first = &model.requests()[0];
    let carrying = first.messages.iter().find(|m| !m.images.is_empty()).expect("the picture is in the request");
    assert_eq!(carrying.provenance, ranzip_core::Provenance::Untrusted);
    assert!(carrying.content.contains("untrusted=\"true\""), "{}", carrying.content);
    assert_eq!(first.image_data[&carrying.images[0].hash].as_slice(), sample_png().as_slice());
    // What the run keeps of the request is the reference, never the bytes.
    let stored = engine.detail(&ranzip_core::TenantId::local(), done.id).await.unwrap();
    let kept = &stored.execution.request.attachments[0];
    assert!(kept.image.is_some() && kept.image_data.is_none());
}

#[tokio::test]
async fn a_picture_whose_bytes_are_not_what_its_reference_says_is_refused_before_the_run_exists() {
    let model = Arc::new(ScriptedModel::new([Turn::Say("never".into())]));
    let engine = Engine::builder(Arc::new(MemoryRepository::new()), model.clone()).config(fast_config()).build();
    let mut new = request("Look", &[]);
    let mut forged = picture_attachment("logo.png");
    forged.image_data = Some(Arc::new(b"<svg onload=alert(1)/>".to_vec()));
    new.request.attachments = vec![forged];
    let refused = engine.submit(new).await.unwrap_err();
    assert!(refused.to_string().contains("logo.png"), "{refused}");
    assert!(model.requests().is_empty());
}
