//! The tool registry and the executor that runs a call with validation, a timeout and an output cap.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use base64::Engine as _;
use parking_lot::RwLock;
use ranzip_core::{Error, Image, MAX_IMAGES_PER_MESSAGE, Result, Tool, ToolContext, ToolError, ToolRegistry, ToolSpec};
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

/// Keeps tools in memory, by id.
#[derive(Default)]
pub struct InMemoryToolRegistry {
    tools: RwLock<BTreeMap<String, Arc<dyn Tool>>>,
    generation: AtomicU64,
}

impl InMemoryToolRegistry {
    /// An empty registry.
    pub fn new() -> Self {
        Self::default()
    }
}

fn check_spec(spec: &ToolSpec) -> Result<()> {
    let ok_id = !spec.id.is_empty()
        && spec.id.len() <= 64
        && spec.id.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'));
    if !ok_id {
        return Err(Error::InvalidInput(format!(
            "“{}” is not a valid tool id: use 1 to 64 letters, digits, '.', '_' or '-'.",
            spec.id
        )));
    }
    if spec.timeout_ms == 0 || spec.max_output_bytes == 0 {
        return Err(Error::InvalidInput(format!("Tool {} needs a timeout and an output limit above zero.", spec.id)));
    }
    jsonschema::validator_for(&spec.input_schema)
        .map_err(|e| Error::InvalidInput(format!("Tool {} has an invalid input schema: {e}", spec.id)))?;
    if let Some(output) = &spec.output_schema {
        jsonschema::validator_for(output)
            .map_err(|e| Error::InvalidInput(format!("Tool {} has an invalid output schema: {e}", spec.id)))?;
    }
    Ok(())
}

impl ToolRegistry for InMemoryToolRegistry {
    fn register(&self, tool: Arc<dyn Tool>) -> Result<()> {
        check_spec(tool.spec())?;
        let mut tools = self.tools.write();
        let id = tool.spec().id.clone();
        if tools.contains_key(&id) {
            return Err(Error::InvalidInput(format!("A tool with the id {id} is already registered.")));
        }
        tools.insert(id, tool);
        self.generation.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }

    fn unregister(&self, id: &str) -> bool {
        let removed = self.tools.write().remove(id).is_some();
        if removed {
            self.generation.fetch_add(1, Ordering::SeqCst);
        }
        removed
    }

    fn replace(&self, tool: Arc<dyn Tool>) -> Result<()> {
        check_spec(tool.spec())?;
        let id = tool.spec().id.clone();
        self.tools.write().insert(id, tool);
        self.generation.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }

    fn generation(&self) -> u64 {
        self.generation.load(Ordering::SeqCst)
    }

    fn get(&self, id: &str) -> Option<Arc<dyn Tool>> {
        self.tools.read().get(id).cloned()
    }

    fn list(&self) -> Vec<ToolSpec> {
        self.tools.read().values().map(|tool| tool.spec().clone()).collect()
    }
}

/// Why a call did not produce a usable result.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum CallError {
    /// The arguments do not match the tool's input schema.
    #[error("The arguments for {tool} are not valid: {details}")]
    InvalidArguments {
        /// The tool.
        tool: String,
        /// What is wrong.
        details: String,
    },
    /// The tool ran too long.
    #[error("{tool} did not finish within {timeout_ms} ms.")]
    TimedOut {
        /// The tool.
        tool: String,
        /// The limit.
        timeout_ms: u64,
    },
    /// The execution was cancelled while the tool ran.
    #[error("The call to {0} was cancelled.")]
    Cancelled(String),
    /// The tool returned something that breaks its output schema.
    #[error("{tool} returned a result that does not match its output schema: {details}")]
    InvalidOutput {
        /// The tool.
        tool: String,
        /// What is wrong.
        details: String,
    },
    /// The tool reported an error.
    #[error("{message}")]
    Tool {
        /// What the tool said.
        message: String,
        /// Whether trying again may help.
        retryable: bool,
    },
}

impl CallError {
    /// True when the same call may be tried again.
    pub fn is_retryable(&self) -> bool {
        matches!(self, CallError::Tool { retryable: true, .. } | CallError::TimedOut { .. })
    }
}

/// Validates arguments, runs a tool within its limits and cuts the output.
#[derive(Clone, Copy, Debug, Default)]
pub struct ToolExecutor;

impl ToolExecutor {
    /// Check `args` against the tool's input schema without running anything.
    pub fn validate_arguments(spec: &ToolSpec, args: &Value) -> std::result::Result<(), CallError> {
        let validator = jsonschema::validator_for(&spec.input_schema).map_err(|e| CallError::InvalidArguments {
            tool: spec.id.clone(),
            details: format!("the tool's schema is broken: {e}"),
        })?;
        let problems: Vec<String> = validator.iter_errors(args).map(|e| e.to_string()).take(5).collect();
        if problems.is_empty() {
            Ok(())
        } else {
            Err(CallError::InvalidArguments { tool: spec.id.clone(), details: problems.join("; ") })
        }
    }

    /// Run the call. The caller has already validated the arguments and checked the policy. Images a tool returned are checked
    /// and left out of the value (the loop of a run is the one that shows them to the model; see [`run_with_images`](Self::run_with_images)).
    pub async fn run(tool: &dyn Tool, ctx: &ToolContext, args: Value) -> std::result::Result<Value, CallError> {
        Ok(Self::run_with_images(tool, ctx, args).await?.value)
    }

    /// Run the call and keep the images the tool returned under `"$images"` (ADR-0107): each is `{"base64": …, "alt": …}`, read
    /// from its bytes like any image, at most a few of them. They are taken out of the value *before* its size is capped, so a
    /// picture is never cut in the middle, and the value says in words what was shown.
    pub async fn run_with_images(
        tool: &dyn Tool,
        ctx: &ToolContext,
        args: Value,
    ) -> std::result::Result<ToolOutput, CallError> {
        let spec = tool.spec();
        let timeout = Duration::from_millis(spec.timeout_ms);
        // A child token: timing out stops the tool without cancelling the whole execution.
        let call_ctx = ToolContext { cancel: ctx.cancel.child_token(), ..ctx.clone() };
        let guard: CancellationToken = call_ctx.cancel.clone();
        let call = tool.call(&call_ctx, args);
        tokio::pin!(call);
        let started = tokio::time::Instant::now();
        // A person asked during the call (ADR-0051) takes their own time: it does not count against the tool's.
        let outcome = loop {
            let host = call_ctx.host.as_deref();
            let Some(left) = ranzip_core::time_left(host, started.elapsed(), timeout) else { break None };
            tokio::select! {
                result = &mut call => break Some(result),
                _ = tokio::time::sleep(left) => {}
                _ = ctx.cancel.cancelled() => return Err(CallError::Cancelled(spec.id.clone())),
            }
        };
        let Some(result) = outcome else {
            guard.cancel();
            return Err(CallError::TimedOut { tool: spec.id.clone(), timeout_ms: spec.timeout_ms });
        };
        let mut value = result.map_err(|error| {
            // A tool that stops because the execution was cancelled reports an error of its own. That race must not
            // look like a failure of the tool.
            if ctx.cancel.is_cancelled() {
                return CallError::Cancelled(spec.id.clone());
            }
            match error {
                ToolError::Retryable(message) => CallError::Tool { message, retryable: true },
                ToolError::Failed(message) => CallError::Tool { message, retryable: false },
            }
        })?;
        let images = take_images(&mut value);
        if let Some(schema) = &spec.output_schema {
            let validator = jsonschema::validator_for(schema)
                .map_err(|e| CallError::InvalidOutput { tool: spec.id.clone(), details: e.to_string() })?;
            let problems: Vec<String> = validator.iter_errors(&value).map(|e| e.to_string()).take(3).collect();
            if !problems.is_empty() {
                return Err(CallError::InvalidOutput { tool: spec.id.clone(), details: problems.join("; ") });
            }
        }
        Ok(ToolOutput { value: cap_output(value, spec.max_output_bytes), images })
    }
}

/// What a tool call gave back: the value, and the images it returned, already checked.
#[derive(Debug)]
pub struct ToolOutput {
    /// The result, without the images.
    pub value: Value,
    /// The images, with what each shows.
    pub images: Vec<(Image, String)>,
}

/// Take the images a tool returned out of its value and check each: it must be an image by its own bytes, and there are at most
/// [`MAX_IMAGES_PER_MESSAGE`]. What could not be taken is said in the value, in words.
fn take_images(value: &mut Value) -> Vec<(Image, String)> {
    let Some(object) = value.as_object_mut() else { return Vec::new() };
    let Some(raw) = object.remove("$images") else { return Vec::new() };
    let Some(list) = raw.as_array() else {
        object.insert("images_refused".into(), json!(["“$images” must be a list of {base64, alt}."]));
        return Vec::new();
    };
    let mut images = Vec::new();
    let mut refused: Vec<String> = Vec::new();
    for (index, item) in list.iter().enumerate() {
        if images.len() >= MAX_IMAGES_PER_MESSAGE {
            refused.push(format!(
                "Only the first {MAX_IMAGES_PER_MESSAGE} images are shown; image {} and the rest were left out.",
                index + 1
            ));
            break;
        }
        let decoded = item["base64"]
            .as_str()
            .ok_or_else(|| "it has no base64 data".to_string())
            .and_then(|text| {
                // Said before decoding: a huge string must not be allocated twice to be refused.
                if text.len() > ranzip_core::MAX_IMAGE_BYTES / 3 * 4 + 8 {
                    return Err(format!(
                        "it is longer than an image can be ({} MB)",
                        ranzip_core::MAX_IMAGE_BYTES / (1024 * 1024)
                    ));
                }
                base64::engine::general_purpose::STANDARD
                    .decode(text.trim())
                    .map_err(|_| "it is not valid base64".to_string())
            })
            .and_then(|bytes| {
                Image::read(bytes).map_err(|e| e.to_string().trim_start_matches("Invalid request: ").to_string())
            });
        match decoded {
            Ok(image) => images.push((image, item["alt"].as_str().unwrap_or_default().to_string())),
            Err(why) => refused.push(format!("Image {} was not shown: {why}", index + 1)),
        }
    }
    if !images.is_empty() {
        object.insert(
            "images_shown".into(),
            json!(images.iter().map(|(image, alt)| json!({"alt": image.reference(alt.as_str()).alt, "width": image.size().0, "height": image.size().1})).collect::<Vec<_>>()),
        );
    }
    if !refused.is_empty() {
        object.insert("images_refused".into(), json!(refused));
    }
    images
}

/// Keep a result within `max_bytes` *before* it is stored or shown, so it is never cut in the middle of JSON.
/// A result that is too big becomes a small object that says so and carries the start of the text.
pub fn cap_output(value: Value, max_bytes: usize) -> Value {
    let text = value.to_string();
    if text.len() <= max_bytes {
        return value;
    }
    let budget = max_bytes.saturating_sub(120).max(16);
    let mut end = budget.min(text.len());
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    json!({ "truncated": true, "original_bytes": text.len(), "preview": &text[..end] })
}

#[cfg(test)]
mod tests {
    use async_trait::async_trait;
    use ranzip_core::{ExecutionId, Grants, TenantId, ToolCallId};
    use serde_json::json;

    use super::*;

    struct Echo {
        spec: ToolSpec,
        delay: Duration,
        output: Value,
        fail: Option<ToolError>,
    }

    impl Echo {
        fn new(id: &str) -> Self {
            let schema = json!({"type": "object", "properties": {"text": {"type": "string"}}, "required": ["text"], "additionalProperties": false});
            let mut spec = ToolSpec::new(id, "Echo", "Echoes", schema);
            spec.timeout_ms = 200;
            Self { spec, delay: Duration::ZERO, output: json!({"ok": true}), fail: None }
        }
    }

    #[async_trait]
    impl Tool for Echo {
        fn spec(&self) -> &ToolSpec {
            &self.spec
        }

        async fn call(&self, ctx: &ToolContext, args: Value) -> std::result::Result<Value, ToolError> {
            tokio::select! {
                _ = tokio::time::sleep(self.delay) => {}
                _ = ctx.cancel.cancelled() => return Err(ToolError::Failed("stopped".into())),
            }
            match &self.fail {
                Some(error) => Err(error.clone()),
                None if self.output == json!({"ok": true}) => Ok(json!({ "echo": args["text"] })),
                None => Ok(self.output.clone()),
            }
        }
    }

    fn context() -> ToolContext {
        ToolContext {
            execution_id: ExecutionId::new(),
            root: None,
            tenant: TenantId::local(),
            call_id: ToolCallId("call_1_0".into()),
            grants: Grants::none(),
            cancel: CancellationToken::new(),
            workspace_root: None,
            conversation: None,
            agent: None,
            host: None,
        }
    }

    #[test]
    fn the_registry_lists_tools_sorted_and_refuses_duplicates() {
        let registry = InMemoryToolRegistry::new();
        registry.register(Arc::new(Echo::new("b.tool"))).unwrap();
        registry.register(Arc::new(Echo::new("a.tool"))).unwrap();
        assert_eq!(registry.list().iter().map(|s| s.id.as_str()).collect::<Vec<_>>(), vec!["a.tool", "b.tool"]);
        assert!(registry.get("a.tool").is_some());
        assert!(registry.get("missing").is_none());
        let error = registry.register(Arc::new(Echo::new("a.tool"))).unwrap_err();
        assert!(error.to_string().contains("already registered"));
    }

    #[test]
    fn the_registry_refuses_bad_specs() {
        let registry = InMemoryToolRegistry::new();
        assert!(registry.register(Arc::new(Echo::new("bad id"))).is_err());
        let mut broken = Echo::new("x.y");
        broken.spec.input_schema = json!({"type": 12});
        assert!(registry.register(Arc::new(broken)).is_err());
        let mut no_timeout = Echo::new("x.z");
        no_timeout.spec.timeout_ms = 0;
        assert!(registry.register(Arc::new(no_timeout)).is_err());
    }

    #[test]
    fn arguments_are_validated_against_the_schema() {
        let spec = Echo::new("t").spec;
        assert!(ToolExecutor::validate_arguments(&spec, &json!({"text": "hi"})).is_ok());
        for bad in [json!({}), json!({"text": 5}), json!({"text": "x", "extra": 1}), json!("nope")] {
            let error = ToolExecutor::validate_arguments(&spec, &bad).unwrap_err();
            assert!(matches!(error, CallError::InvalidArguments { .. }), "{bad}");
        }
    }

    fn png_base64() -> String {
        base64::engine::general_purpose::STANDARD.encode(ranzip_core::sample_png())
    }

    #[tokio::test]
    async fn the_images_a_tool_returns_are_checked_and_kept_apart_from_its_value() {
        let mut tool = Echo::new("t");
        tool.output = json!({"title": "Login", "$images": [{"base64": png_base64(), "alt": "the login page"}]});
        let out = ToolExecutor::run_with_images(&tool, &context(), json!({"text": "x"})).await.unwrap();
        assert_eq!(out.images.len(), 1);
        assert_eq!(out.value["title"], "Login");
        assert!(out.value.get("$images").is_none(), "the bytes are not in the value");
        assert_eq!(out.value["images_shown"][0]["alt"], "the login page");
    }

    #[tokio::test]
    async fn a_big_picture_is_not_cut_by_the_size_cap_of_the_value() {
        let mut png = ranzip_core::sample_png();
        // More chunk data keeps it a valid PNG and makes it far larger than the tool's output cap.
        let end = png.len() - 12;
        let mut chunk = (200_000u32).to_be_bytes().to_vec();
        chunk.extend(b"teXt");
        chunk.extend(vec![b'a'; 200_000]);
        chunk.extend([0, 0, 0, 0]);
        png.splice(end..end, chunk);
        let mut tool = Echo::new("t");
        tool.spec.max_output_bytes = 1_000;
        tool.output = json!({"$images": [{"base64": base64::engine::general_purpose::STANDARD.encode(&png)}]});
        let out = ToolExecutor::run_with_images(&tool, &context(), json!({"text": "x"})).await.unwrap();
        assert_eq!(out.images.len(), 1);
        assert_eq!(out.images[0].0.bytes().len(), png.len());
        assert!(out.value.get("truncated").is_none());
    }

    #[tokio::test]
    async fn what_a_tool_calls_an_image_but_is_not_one_is_refused_in_words() {
        let mut tool = Echo::new("t");
        let svg = base64::engine::general_purpose::STANDARD.encode("<svg onload=alert(1)/>");
        tool.output = json!({"$images": [{"base64": svg}, {"base64": "!!!"}, {"alt": "nothing"}]});
        let out = ToolExecutor::run_with_images(&tool, &context(), json!({"text": "x"})).await.unwrap();
        assert!(out.images.is_empty());
        let refused = out.value["images_refused"].as_array().unwrap();
        assert_eq!(refused.len(), 3);
        assert!(refused[0].as_str().unwrap().contains("not a PNG"));
        assert!(refused[1].as_str().unwrap().contains("not valid base64"));
    }

    #[tokio::test]
    async fn only_the_first_images_are_taken_and_plain_run_never_returns_the_bytes() {
        let mut tool = Echo::new("t");
        let one = json!({"base64": png_base64()});
        tool.output = json!({"$images": vec![one; MAX_IMAGES_PER_MESSAGE + 2]});
        let out = ToolExecutor::run_with_images(&tool, &context(), json!({"text": "x"})).await.unwrap();
        assert_eq!(out.images.len(), MAX_IMAGES_PER_MESSAGE);
        assert!(out.value["images_refused"][0].as_str().unwrap().contains("left out"));
        let plain = ToolExecutor::run(&tool, &context(), json!({"text": "x"})).await.unwrap();
        assert!(!plain.to_string().contains(&png_base64()));
    }

    #[tokio::test]
    async fn a_call_returns_the_tool_result() {
        let tool = Echo::new("t");
        let value = ToolExecutor::run(&tool, &context(), json!({"text": "hi"})).await.unwrap();
        assert_eq!(value, json!({"echo": "hi"}));
    }

    #[tokio::test]
    async fn a_slow_tool_times_out_and_is_told_to_stop() {
        let mut tool = Echo::new("t");
        tool.delay = Duration::from_secs(30);
        let error = ToolExecutor::run(&tool, &context(), json!({"text": "hi"})).await.unwrap_err();
        assert_eq!(error, CallError::TimedOut { tool: "t".into(), timeout_ms: 200 });
        assert!(error.is_retryable());
    }

    #[tokio::test]
    async fn cancelling_the_execution_stops_the_call() {
        let mut tool = Echo::new("t");
        tool.delay = Duration::from_secs(30);
        tool.spec.timeout_ms = 60_000;
        let ctx = context();
        let cancel = ctx.cancel.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(20)).await;
            cancel.cancel();
        });
        let error = ToolExecutor::run(&tool, &ctx, json!({"text": "hi"})).await.unwrap_err();
        assert_eq!(error, CallError::Cancelled("t".into()));
    }

    #[tokio::test]
    async fn tool_errors_keep_their_retryable_flag() {
        let mut tool = Echo::new("t");
        tool.fail = Some(ToolError::Retryable("busy".into()));
        let retry = ToolExecutor::run(&tool, &context(), json!({"text": "x"})).await.unwrap_err();
        assert!(retry.is_retryable());
        tool.fail = Some(ToolError::Failed("no such file".into()));
        let fatal = ToolExecutor::run(&tool, &context(), json!({"text": "x"})).await.unwrap_err();
        assert!(!fatal.is_retryable());
        assert_eq!(fatal.to_string(), "no such file");
    }

    #[tokio::test]
    async fn output_is_checked_against_the_output_schema() {
        let mut tool = Echo::new("t");
        tool.spec.output_schema = Some(json!({"type": "object", "required": ["echo"]}));
        assert!(ToolExecutor::run(&tool, &context(), json!({"text": "x"})).await.is_ok());
        tool.output = json!({"other": 1});
        let error = ToolExecutor::run(&tool, &context(), json!({"text": "x"})).await.unwrap_err();
        assert!(matches!(error, CallError::InvalidOutput { .. }));
    }

    #[test]
    fn big_output_is_replaced_by_a_marked_preview_that_is_still_valid_json() {
        let small = json!({"a": 1});
        assert_eq!(cap_output(small.clone(), 100), small);
        let big = json!({"text": "é".repeat(5_000)});
        let capped = cap_output(big, 500);
        assert_eq!(capped["truncated"], json!(true));
        assert!(capped.to_string().len() <= 500, "{}", capped.to_string().len());
        assert!(capped["original_bytes"].as_u64().unwrap() > 5_000);
    }
}
