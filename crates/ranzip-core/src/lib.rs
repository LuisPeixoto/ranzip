//! Ranzip core: the execution model, the lifecycle and the contracts every other part depends on.
//!
//! This crate has no I/O and no knowledge of providers, storage or interfaces. See `docs/architecture.md`.

pub mod access;
pub mod access_request;
pub mod agent;
pub mod agent_permissions;
pub mod allocate;
pub mod allocation;
pub mod allowance;
pub mod approval;
pub mod architecture;
pub mod ask;
pub mod autonomy;
pub mod code_review;
pub mod context;
pub mod delegation;
pub mod design;
pub mod engine;
pub mod envelope;
pub mod error;
pub mod estimate;
pub mod event;
pub mod execution;
pub mod ids;
pub mod image;
pub mod integrations;
pub mod learning;
pub mod ledger;
pub mod leftover;
pub mod memory;
pub mod message;
pub mod model;
pub mod org;
pub mod outbox;
pub mod permission;
pub mod picture;
pub mod plan;
pub mod policy;
pub mod ports;
pub mod project;
pub mod proof;
pub mod reason;
pub mod redact;
pub mod repetition;
pub mod repository;
pub mod scratch;
pub mod secret;
pub mod settings;
pub mod state;
pub mod structure;
pub mod time;
pub mod tokens;
pub mod tool;
pub mod untrusted;
pub mod work;
mod work_plan;
pub mod workflow;

pub use access_request::{AccessRequest, AccessRequestTool};
pub use agent::{
    Agent, AgentBinding, AgentConversation, AgentModels, AgentSlug, AgentSpec, AgentStore, AgentVersion, Avatar,
    CheckOutcome, EVAL_LABEL, Ecosystem, EvalBatch, EvalCase, EvalCheck, EvalCriterion, EvalJudge, EvalResult, EvalRun,
    JudgeOutcome, MAX_AGENTS, MAX_CONVERSATION_TITLE, MAX_TEAMS, MAX_VERSIONS, PendingJudgement, SkillApproval,
    SkillFile, SkillPackage, SkillPin, SkillRecord, StoredCase, Team, TeamVersion, TemplateWords, conversation_title,
    model_allowed, shared_models, valid_skill_name, validate_model_pattern,
};
pub use agent_permissions::{AgentPermissions, MAX_PERMISSION_PATTERNS, PermissionLevel, lists_tool};
pub use allocate::{
    AllocationInput, Choice, ClassStat, EXPLORE_PERCENT, Escalation, MIN_STAT_SAMPLES, ModelCatalog, ModelOption,
    ModelStat, StayReason, Why, allocate, decide as decide_escalation, is_capability_failure,
};
pub use allocation::{
    ActivityKind, ActivityProfile, AllocationPolicy, Degree, MAX_CLASS_MODELS, MAX_ESCALATIONS, MAX_STRUCTURE_MEMBERS,
    Member, ModelClass, Rank, Structure, check_selector, selector_allowed,
};
pub use allowance::{ACCESS_FAMILIES, Allowance, Excess, OUTBOX_KINDS};
pub use approval::{Approval, ApprovalDecision, ApprovalStatus, call_hash, canonical_hash};
pub use architecture::{PlanChange, PlanDiff, PlanTask, TaskPlan, TaskSize, architects_for};
pub use ask::{
    ASK_TIMEOUT, Answer, CallHost, ElicitReply, FieldKind, FormField, MAX_ASKS_PER_CALL, MAX_CHOICES, MAX_FIELDS,
    MAX_QUESTION_BYTES, MAX_SAMPLE_BYTES, MAX_SAMPLE_MESSAGES, MAX_SAMPLE_TOKENS, PendingAsk, Question, SampleMessage,
    SampleReply, SampleRequest, SampleRole, ServerAsk, time_left,
};
pub use autonomy::{Autonomy, AutonomyLevel};
pub use code_review::{COORDINATOR, CodeReview, FindingSeverity, ReviewFinding};
pub use context::{ContextBuilder, ContextSegment, ContextSource, ExecutionView, Priority};
pub use delegation::{
    AllocationRequest, ChildResult, DelegateRequest, DelegateTask, DelegateTool, DelegationPlanner, MAX_ACTIVITY_ID,
    MAX_DEPTH, MAX_DESCENDANTS, MAX_TASKS, MAX_WEIGHT, ModelAllocator, PlanContext, PlanGate, PlannedChild, Replan,
    ReplanRequest, Retry, child_key,
};
pub use design::{
    BuildProposal, DesignBrief, Review, ReviewedFile, Revision, WorkStage, design_agents, design_envelope, review_hash,
};
pub use engine::{ExecutionDetail, ExecutionEngine, LiveEvent, RecoveryReport, TreeApproval};
pub use envelope::{
    APP_START_TOOL, BROWSER_ACCESS, BROWSER_TOOLS, EXEC_TOOL, Envelope, FETCH_TOOL, INSTALL_TOOL, LIFTED_BY_ENVELOPE,
    LIFTED_OPEN_WORLD, NEVER_UNATTENDED, PermissionMode, REVIEW_ACCESS, REVIEW_TOOLS, command_line,
    default_hold_reasons, lifted_by_envelope, never_unattended,
};
pub use error::{Error, Result};
pub use estimate::{EstimateBasis, EstimateInput, MAX_SAMPLES, MIN_SAMPLES, RunEstimate, RunSample, estimate_run};
pub use event::{EVENT_SCHEMA_VERSION, EventKind, ExecutionEvent, NewEvent};
pub use execution::{
    Attachment, Borrowed, Execution, ExecutionResult, Failure, FailureKind, LimitKind, Limits, MAX_ATTACHMENT_CHARS,
    MAX_ATTACHMENTS, MAX_ATTACHMENTS_CHARS, NewExecution, Replay, ReplayTools, TaskRequest, Usage,
};
pub use ids::{
    AgentId, ApprovalId, AskId, ConnectionId, ConversationId, EvalCaseId, EvalRunId, ExecutionId, IdError,
    KnowledgeRootId, McpServerId, MemoryId, OrgReportId, OutboxId, PlanId, ProjectId, TaskId, TenantId, ToolCallId,
    WaitId, WorkId, WorkflowId, WorkflowRunId,
};
pub use image::{
    IMAGE_TOKENS, Image, ImageKind, ImageRef, MAX_IMAGE_BYTES, MAX_IMAGE_SIDE, MAX_IMAGES_PER_MESSAGE,
    MAX_IMAGES_PER_REQUEST, StoredImage, drop_images, limit_images, sample_png, strip_images,
};
pub use integrations::{
    Connection, ConnectionKind, ConnectionPatch, ConnectionTest, EnvValue, EnvVar, HttpAuth, IntegrationStore,
    McpServer, McpToolPin, McpTransport, NewConnection, NewMcpServer, ObservedTool, PinAction, PinStatus,
    SandboxFolder, SandboxMode, ServerSandbox, ToolTrust, valid_name,
};
pub use learning::{LearnChange, LearnedItem, Learning, LearningMode, LearningPass, LearningRun, PERSON_LABEL};
pub use ledger::{Assignment, LedgerStore, MOST_USAGE_ROWS, Spend, TaskRecord, UsageBy, UsageQuery, UsageRow};
pub use leftover::{HeldFile, HeldWhy, holds_accounts};
pub use memory::{
    ChunkView, Corpus, DocState, DocStatus, DocumentWrite, KnowledgeRoot, MAX_WAITING_PER_SCOPE, MemoryChange,
    MemoryFilter, MemoryItem, MemoryKind, MemoryOptions, MemoryOrigin, MemoryPatch, MemorySettings, MemoryStatus,
    MemoryStore, NewChunk, NewMemory, NewRoot, OCR_KIND, OperationRecord, RecallMode, RecallSnapshot, Remembered,
    SCAN_NOTE, SCAN_UNREAD_NOTE, ScanCounts, Scope, TextHit, VectorHit, Visibility, bytes_hash, chunk_key,
    exchange_key, memory_key, operation_key, text_hash,
};
pub use message::{Message, NativeTurn, Provenance, Role, ToolCallRequest};
pub use model::{
    BatchHandle, BatchState, Effort, EmbedPurpose, EmbeddingProfile, EmbeddingRequest, EmbeddingResponse, FinishReason,
    GenerationParams, ModelError, ModelErrorKind, ModelGateway, ModelProfile, ModelRequest, ModelResponse, NoSink,
    RouteAttempt, RouteTrace, SegmentReport, StepPhase, TextSink, Tuning,
};
pub use org::{
    DEFAULT_TASK_TIME_MS, Department, MAX_DEPARTMENTS, MAX_WORKERS, OrgEvent, OrgEventDraft, OrgEventKind, OrgReport,
    OrgSettings, OrgStore, ReportKind, ReportStatus, Worker, WorkerKind, WorkerSchedule, validate_org,
};
pub use outbox::{OUTBOX_RESULT_CHARS, OutboxItem, OutboxSink, OutboxState, OutboxStore, QueuedItem, outbound};
pub use permission::{
    Action, Grants, Permission, network_grant, tool_grant, validate_host_pattern, validate_tool_pattern,
    validate_workspace_pattern, workspace_grant,
};
pub use picture::{MAX_PICTURE_BYTES, MAX_PICTURE_SIDE, Picture, PictureKind, is_picture_hash};
pub use policy::{INSTEAD, PolicyDecision, PolicyEngine, PolicyRequest, refusal};
pub use ports::{EventPublisher, ExecutionScheduler, ResultValidator, Validation};
pub use project::{
    Date, Deliverable, DeliverableKind, MAX_DELIVERABLES, MAX_DEPENDENCIES, MAX_LANES, MAX_LINKS, MAX_PROJECT_TASKS,
    MAX_PROJECTS, MAX_TASK_RUNS, NeedsYou, Project, ProjectEvent, ProjectEventDraft, ProjectEventKind, ProjectKey,
    ProjectLane, ProjectStore, Repeat, RunOutcome, RunRequest, Task, TaskCount, TaskKey, TaskLink, TaskPriority,
    TaskRun, TaskState, Who, WorkBoard, WorkTaskLink, check_dependencies, check_lanes, default_lanes,
};
pub use proof::{
    Acceptance, AppSpec, CriterionProof, PageWords, ProofKind, ProofRun, ProofStep, ScreenCheck, ScreenProof,
    compare_screen, describe_screen_check, is_criterion_id,
};
pub use reason::{CODES, Coded, Reason, english};
pub use redact::{redact, redact_text};
pub use repository::{
    Checkpoint, Commit, Committed, CreateOutcome, ExecutionRepository, HistorySummary, ListFilter, LoopState,
    ToolCallRecord, ToolCallStatus,
};
pub use scratch::{
    MAX_TREE_KEY, MAX_TREE_NOTE, MAX_TREE_NOTES, MAX_TREE_NOTES_BYTES, ScratchStore, TreeNote, check_note_write,
    valid_note_key,
};
pub use secret::{REDACTED, Secret};
pub use settings::{
    AppSettings, AssistantSettings, ContextSettings, DesignSettings, EraseReport, KeepReason, KeptRun,
    KnowledgeSettings, MAX_ASSISTANT_STEPS, MAX_RETENTION_DAYS, MIN_RETENTION_DAYS, RetentionMode, RetentionReport,
    RetentionSettings, SettingsCell, SettingsStore, TelemetrySettings, WorkflowErase,
};
pub use state::{ExecutionState, InvalidTransition, Trigger, transition};
pub use structure::{Balance as StructureBalance, MemberLine, Organisation};
pub use time::{Clock, ManualClock, SystemClock, Timestamp};
pub use tokens::{Calibration, InMemoryCalibration, NoCalibration, TokenCalibration, TokenSample};
pub use tool::{
    PinnedTool, Tool, ToolAnnotations, ToolArrivals, ToolContext, ToolDefinition, ToolError, ToolRegistry, ToolSource,
    ToolSpec,
};
pub use work::{
    Activity, ActivityStatus, Decision, Evidence, Extension, Judgement, NewProblem, NewWork, Problem, ProblemChange,
    ProblemStatus, Remaining, Round, RoundOutcome, RoundState, SetAside, Severity, Spent, Verdict, Work,
    WorkDeliverable, WorkEvent, WorkEventKind, WorkFilter, WorkKind, WorkStatus, WorkStore, Workspace,
};
pub use workflow::{
    Ask, BudgetPeriod, CodeHost, Confirm, Confirmation, Day, Edge, EventOn, Fired, MAX_ACTIVE_STEPS, MAX_CHAIN,
    MAX_LOOP_ITEMS, MAX_STEPS, MAX_WORKFLOW_VERSIONS, MAX_WORKFLOWS, PeriodBudget, Remind, RunState, Service, Step,
    StepClass, StepKind, StepRun, StepState, TaskOn, Then, TicketSource, TriggerState, WaitDecision, WaitKind,
    WaitStatus, When, Workflow, WorkflowRun, WorkflowSlug, WorkflowSpec, WorkflowStore, WorkflowVersion, WorkflowWait,
    wait_fingerprint,
};
