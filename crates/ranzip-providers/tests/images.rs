//! How every adapter puts an image on the wire (ADR-0107): the shape each API wants, the images of a tool result, and what happens to
//! an image whose bytes did not come with the request.

use std::sync::Arc;

use ranzip_core::{
    ExecutionId, Image, ImageRef, Message, ModelRequest, ToolCallId, ToolCallRequest, ToolDefinition, sample_png,
};
use ranzip_providers::anthropic::build_request as anthropic;
use ranzip_providers::bedrock::build_request as bedrock;
use ranzip_providers::claude_code::render;
use ranzip_providers::gemini::build_request as gemini;
use ranzip_providers::ollama::build_request as ollama;
use ranzip_providers::openai_chat::build_request as chat;
use ranzip_providers::openai_responses::build_request as responses;
use ranzip_providers::{AnthropicOptions, BedrockOptions, GeminiOptions, OpenAiChatOptions, OpenAiOptions};
use serde_json::{Value, json};

fn reference() -> ImageRef {
    Image::read(sample_png()).unwrap().reference("login screen")
}

fn call() -> ToolCallRequest {
    ToolCallRequest {
        id: ToolCallId("c1".into()),
        provider_id: None,
        tool: "browser.look".into(),
        arguments: json!({}),
    }
}

/// A user message with an image and, optionally, a tool call whose result holds one too.
fn request(with_bytes: bool, tool_result: bool) -> ModelRequest {
    let mut messages = vec![Message::user("what is wrong here?").with_images(vec![reference()])];
    if tool_result {
        messages.push(Message::assistant("", vec![call()]));
        messages.push(Message::tool_result(ToolCallId("c1".into()), "the page", false).with_images(vec![reference()]));
    }
    let mut r = ModelRequest {
        model: "m".into(),
        execution_id: ExecutionId::new(),
        messages,
        tools: vec![ToolDefinition {
            id: "browser.look".into(),
            description: "d".into(),
            input_schema: json!({"type": "object"}),
        }],
        ..Default::default()
    };
    if with_bytes {
        r.image_data.insert(reference().hash, Arc::new(sample_png()));
    }
    r
}

fn text_of(value: &Value) -> String {
    value.to_string()
}

#[test]
fn chat_completions_sends_data_urls_and_puts_a_tool_images_after_the_tool_messages() {
    let (body, _) = chat(&request(true, true), &OpenAiChatOptions::default());
    let messages = body["messages"].as_array().unwrap();
    assert_eq!(messages[0]["content"][0]["type"], "text");
    assert!(messages[0]["content"][1]["image_url"]["url"].as_str().unwrap().starts_with("data:image/png;base64,"));
    let tool = messages.iter().position(|m| m["role"] == "tool").unwrap();
    assert!(messages[tool]["content"].is_string(), "a tool message stays text");
    assert_eq!(messages[tool + 1]["role"], "user", "the images follow the tool messages");
    assert_eq!(messages[tool + 1]["content"][1]["type"], "image_url");
}

#[test]
fn anthropic_puts_the_image_before_the_text_and_inside_the_tool_result() {
    let (body, _) = anthropic(&request(true, true), &AnthropicOptions::default(), None, false);
    let first = &body["messages"][0]["content"];
    assert_eq!((first[0]["type"].as_str(), first[1]["type"].as_str()), (Some("image"), Some("text")));
    assert_eq!(first[0]["source"]["media_type"], "image/png");
    let result =
        body["messages"][2]["content"].as_array().unwrap().iter().find(|b| b["type"] == "tool_result").unwrap();
    assert_eq!(result["content"][0]["type"], "image");
}

#[test]
fn responses_sends_input_image() {
    let (body, _) = responses(&request(true, true), &OpenAiOptions::default(), false);
    let input = body["input"].as_array().unwrap();
    assert_eq!(input[0]["content"][1]["type"], "input_image");
    assert!(input.iter().any(|i| i["type"] == "function_call_output" && i["output"].is_string()));
    assert_eq!(input.last().unwrap()["role"], "user", "a tool's images follow its output");
}

#[test]
fn gemini_sends_inline_data() {
    let (body, _) = gemini(&request(true, true), &GeminiOptions::default(), None).unwrap();
    assert_eq!(body["contents"][0]["parts"][0]["inlineData"]["mimeType"], "image/png");
    assert!(text_of(&body["contents"]).contains("functionResponse"));
    assert!(text_of(&body["contents"][2]).contains("inlineData"), "the tool's image follows its response");
}

#[test]
fn ollama_sends_a_list_of_base64_images() {
    let (body, _) = ollama(&request(true, true), 4096);
    let first = &body["messages"][0];
    assert!(first["images"][0].as_str().unwrap().starts_with("iVBOR"));
    assert!(!first["images"][0].as_str().unwrap().contains("data:"), "Ollama wants the bare base64");
}

#[test]
fn bedrock_sends_an_image_block_with_its_format() {
    let (body, _) = bedrock(&request(true, true), &BedrockOptions::default(), None);
    assert_eq!(body["messages"][0]["content"][0]["image"]["format"], "png");
    let result = text_of(&body["messages"][2]);
    assert!(result.contains("toolResult") && result.contains("\"image\""), "{result}");
}

#[test]
fn claude_code_is_given_a_note_because_it_takes_text_only() {
    let (_, prompt) = render(&request(true, false));
    assert!(prompt.contains("“login screen”") && prompt.contains("takes text only"), "{prompt}");
}

#[test]
fn an_image_whose_bytes_did_not_come_is_never_sent_half_and_is_told_in_words() {
    let r = request(false, true);
    for body in [
        chat(&r, &OpenAiChatOptions::default()).0,
        anthropic(&r, &AnthropicOptions::default(), None, false).0,
        responses(&r, &OpenAiOptions::default(), false).0,
        gemini(&r, &GeminiOptions::default(), None).unwrap().0,
        ollama(&r, 4096).0,
        bedrock(&r, &BedrockOptions::default(), None).0,
    ] {
        let text = text_of(&body);
        assert!(!text.contains("iVBOR") && !text.contains("image_url") && !text.contains("inlineData"), "{text}");
        assert!(text.contains("its bytes were not available"), "{text}");
    }
}
