//! keyide-platform：keyide 的通用 IDE 平台内核。
//!
//! 本 crate 不认识参考产品外壳、主题 JSON、图标资产、具体语言或面板实现；产品 crate 依赖它，
//! 反向禁止。P1 提供：Application/Project 作用域与生命周期、Disposer、ServiceContainer、
//! 通用 ExtensionPoint 与编译期插件装载、MessageBus、SettingsStore、paths、Readiness。
//! PLG-0 起平台生产代码不依赖 GPUI：插件稳定形状经 [`contract`] 导出，异步/专用线程与
//! 前台完成回调经 [`runtime`] 的中性 `Runtime`/`RuntimeExecutor` 调度。

pub use keyide_base::{
    bus, credentials, disposer, json_transport, paths, regex_support, runtime, services, version,
};
pub use keyide_plugin_api as plugin_api;
pub use keyide_plugin_signing as plugin_signing;
pub use keyide_settings as settings;
pub use keyide_settings::product_settings_key_prefix;
pub use keyide_tasks::tasks;

mod contracts;
mod core;
mod indexing;
mod workspace;

#[cfg(test)]
mod boundary_tests;

pub mod execution;
pub mod extension_host;
pub mod language;
pub mod vcs;

pub(crate) use contracts::settings_contribution;
pub use contracts::{
    appearance, commands, contract, dialogs, editor_intentions, file_types, i18n, keymap,
    notifications, remote, restart, settings_pages, status_bar, tool_windows, ui,
};
#[cfg(any(test, feature = "test-support"))]
pub use core::test_support;
pub use core::{
    application, crash, debug_log, diagnostics, installed_data, logging, project_trust, readiness,
    scan_policy, telemetry, updater,
};
pub use execution::{debugger, external_system, test_runner};
pub use extension_host::{contribution, extensions, plugin};
pub use indexing::{index, search};
pub use vcs::diff;
pub use workspace::{document, local_history, preview, project_model, vfs, window_sessions};

pub use appearance::{
    ICON_THEME_PACKAGE_EP, IconThemePackage, THEME_PACKAGE_EP, ThemeKind, ThemePackage,
};
pub use serde;
pub use serde_json;

pub use application::{
    Application, PROJECT_CLOSED, PROJECT_OPENED, Project, ProjectError, ProjectEvent, ProjectId,
};
pub use commands::{
    COMMAND_EP, CommandAvailability, CommandAvailabilityProvider, CommandContext,
    CommandContribution, CommandHandler, CommandPlace, CommandToggle, DATA_EDITOR_SELECTION,
    DATA_SELECTED_PATH, DATA_SELECTED_TEXT, DATA_TOOL_WINDOW,
};
pub use contribution::{
    ContributionBatch, ContributionError, ContributionKind, ContributionOwner,
    ContributionPipeline, ContributionReceipt, ContributionSink, SettingContribution,
    SettingValueKind, SyntaxContribution,
};
pub use crash::{
    CRASH_REPORT_SCHEMA_VERSION, CrashError, CrashReport, CrashReporter, crash_summary,
    install_panic_hook, recent_crashes, report_from_panic,
};
pub use credentials::{
    CredentialError, CredentialStore, EncryptedFileCredentialStore, MemoryCredentialStore,
    SystemCredentialStore,
};
pub use debugger::{
    Breakpoint, BreakpointEvent, BreakpointEventStream, BreakpointService, DEBUG_ADAPTER_EP,
    DapClient, DapServer, DebugAdapterConfig, DebugAdapterDescriptor, DebugAttachConfig,
    DebugClientInfo, DebugError, DebugEvent, DebugEventStream, DebugFuture, DebugLaunchConfig,
    DebugReverseRequestHandler, EvaluateResult, Scope, SourceBreakpoint, StackFrame, StoppedEvent,
    ThreadInfo, Variable,
};
pub use diagnostics::{
    DIAGNOSTIC_BUNDLE_SCHEMA_VERSION, DiagnosticBundle, DiagnosticError, DiagnosticFiles,
    ErrorBoundary, ErrorReport,
};
pub use dialogs::{
    DIALOG_EP, DialogContribution, DialogError, DialogEvent, DialogEventStream, DialogIcon,
    DialogId, DialogInstance, DialogOutcome, DialogRequest, DialogResponse, DialogService,
    contribute as contribute_dialog, contributions as dialog_contributions,
};
pub use diff::{
    DIFF_CONTENT_SOURCE_EP, DiffCell, DiffChange, DiffChangeKind, DiffContent, DiffContentRequest,
    DiffContentSource, DiffContentSourceContribution, DiffError, DiffLine, DiffLineKind,
    DiffRequest, DiffResult, DiffService, DiffSide, EMPTY_CONTENT_SOURCE, FileDiff, Hunk,
    LOCAL_HISTORY_CONTENT_SOURCE, MergeConflict, MergeError, MergeResolution, SideBySideRow,
    SideRowKind, TextDiff, TextDiffOptions, UnifiedDiff, VCS_REVISION_CONTENT_SOURCE,
    VcsRevisionContentSource, WORKSPACE_CONTENT_SOURCE, content_sources, contribute_content_source,
    parse_merge_conflicts, resolve_conflict, resolve_conflicts,
};
pub use disposer::{Disposable, Disposer};
pub use document::{
    DOCUMENT_EVENTS, Document, DocumentError, DocumentEvent, DocumentEventKind,
    DocumentEventStream, DocumentHandle, DocumentLimits, DocumentService, LineEnding, SavePolicy,
    TextEncoding, content_fingerprint, logical_text_from_disk,
};
pub use execution::{
    BEFORE_RUN_TASK_EP, BeforeRunTask, BeforeRunTaskContribution, ConfigurationFactory,
    ConfigurationFactoryContext, ConfigurationTemplate, ConfigurationType, ConsoleBuffer,
    ConsoleLine, DEFAULT_RUN_CONFIGURATION_TYPE, LocalProgramRunner, MacroContext, OutputStream,
    PROGRAM_RUNNER_EP, ProcessConfig, ProcessEncoding, ProcessError, ProcessEvent,
    ProcessEventStream, ProcessExit, ProcessExitReason, ProcessHandle, ProcessIo, ProcessLaunch,
    ProcessOutput, ProcessService, ProcessStdio, ProgramConfigurationFactory, ProgramRunner,
    ProgramRunnerContribution, RUN_CONFIGURATION_TYPE_EP, RUN_CONFIGURATIONS_KEY, RunConfiguration,
    RunConfigurationList, RunContext, RunError, RunExecutor, RunManager, RunPlan, spawn_process,
};
pub use extensions::{
    ExtensionArea, ExtensionEntry, ExtensionError, ExtensionPoint, ExtensionPointDescriptor,
    ExtensionPointDiagnostic, ExtensionRegistry,
};
pub use external_system::{
    BUILD_EVENTS, BuildAction, BuildCommand, BuildError, BuildEvent, BuildEventStream,
    BuildRequest, BuildService, BuildSnapshot, BuildStartError, BuildStatus, EXTERNAL_SYNC_CHANGED,
    EXTERNAL_SYSTEM_EP, ExternalProjectSystem, ExternalSystemContribution, ExternalSystemService,
    ExternalTestCase, ImportError, ImportOptions, ImportRequest, ImportResult, SyncDiagnostic,
    SyncDiagnosticSeverity, SyncError, SyncEventStream, SyncSnapshot, SyncStatus, TestCaseLaunch,
    TestCaseRequest,
};
pub use file_types::{
    FILE_TYPE_EP, FileTypeDescriptor, FileTypeError, FileTypeId, FileTypeRegistry,
};
pub use i18n::{
    DEFAULT_LOCALE, FALLBACK_LOCALE, I18nBootstrapReport, I18nDiagnostic, I18nError, I18nService,
    LocaleInfo, LocaleSelection, LocaleTag, LocalizationState, OFFICIAL_CHINESE_LOCALE,
    bundled_i18n_root,
};
pub use index::{
    CacheError, CacheManager, FileIndex, FileIndexEntry, INDEX_CACHE_FILE,
    INDEX_CACHE_SCHEMA_VERSION, INDEX_EVENTS, INDEX_MAX_FILE_BYTES_KEY, INDEX_SETTINGS_PREFIX,
    IndexEvent, IndexEventStream, IndexLimits, IndexOrigin, IndexPathTypes, IndexService,
    IndexSnapshot, IndexStats, IndexStatus, SymbolIndex, SymbolIndexEntry, TextIndex,
    TextIndexEntry, TextSearchHit,
};
pub use keymap::{
    DEFAULT_KEYMAP_SCHEME_ID, DEFAULT_KEYMAP_SCHEME_NAME, KEYMAP_EP, KeymapBinding, KeymapConflict,
    KeymapContribution, KeymapError, KeymapOverride, KeymapScheme, KeymapService,
    bindings_for_scheme, normalize_keystrokes,
};
pub use local_history::{
    HistoryChangeKind, HistoryLabel, HistoryLabelKind, HistoryRevision,
    LOCAL_HISTORY_SCHEMA_VERSION, LocalHistoryEvent, LocalHistoryEventStream, LocalHistoryLimits,
    LocalHistoryService,
};
pub use logging::{
    LogField, LogLevel, LogRecord, LogService, LogSink, LogSpan, LogSpanContext, MemoryLogSink,
    NullLogSink,
};
pub use notifications::{
    BUILD_GROUP, DEBUG_GROUP, GENERAL_GROUP, INDEX_GROUP, LANGUAGE_GROUP, NOTIFICATION_ACTION_EP,
    NOTIFICATION_GROUP_EP, Notification, NotificationAction, NotificationActionHandler,
    NotificationActionInvocation, NotificationError, NotificationEvent, NotificationEventStream,
    NotificationGroup, NotificationGroupId, NotificationId, NotificationRecord,
    NotificationRequest, NotificationService, NotificationSeverity, PLUGIN_GROUP, RUN_GROUP,
    TEST_GROUP, VCS_GROUP, WORKSPACE_GROUP, builtin_groups,
};
pub use plugin::{
    CatalogDependency, CatalogDescriptor, CatalogResolution, DisabledPlugin, DisabledReason,
    PLUGIN_DISABLED_SETTING_KEY, Plugin, PluginCatalog, PluginContext, PluginDependency,
    PluginDescriptor, PluginFailure, PluginHost, PluginId, PluginLoadReport, PluginOrigin,
    PluginScope, disabled_plugin_ids, is_plugin_enabled, load_plugins, load_project_plugins,
    set_plugin_enabled,
};
pub use project_model::{
    BuildTarget, ContentRoot, DependencyScope, FileLocation, Library, Module, ModuleKind,
    OrderEntry, PROJECT_FACET_EP, PROJECT_MODEL_CHANGED, ProjectFacet, ProjectFacetChange,
    ProjectFacetContribution, ProjectFacetDetector, ProjectFacetEventStream, ProjectFacets,
    ProjectFileIndex, ProjectModel, ProjectModelChange, ProjectModelError, ProjectModelEventStream,
    ProjectModelSnapshot, Sdk, SourceRoot, SourceRootKind, Toolchain, ToolchainRegistry,
    WORKSPACE_MODEL_KEY, WorkspaceModel, workspace_model_key,
};
pub use runtime::{Runtime, RuntimeContext, RuntimeExecutor, RuntimeTask};
pub use scan_policy::WorkspaceScanPolicy;
pub use search::{
    DEFAULT_FILE_SEARCH_MAX_FILES, DEFAULT_FILE_SEARCH_MAX_RESULTS, FileSearchError,
    FileSearchFile, FileSearchMatch, FileSearchPlan, FileSearchQuery, FileSearchResponse,
    SEARCH_EVERYWHERE_EP, SEARCH_EVERYWHERE_LIMIT, SearchAction, SearchContributor,
    SearchContributorDescriptor, SearchEverywhereContributor, SearchGroup, SearchHighlight,
    SearchHost, SearchRequest, SearchResponse, SearchResult, SearchScope, SearchService,
    SearchState,
};
pub use services::ServiceContainer;
pub use settings::{
    ImportMode, SETTINGS_CHANGED, SettingKey, SettingMetadata, SettingMigration, SettingScope,
    SettingValidator, SettingsChanged, SettingsError, SettingsExport, SettingsService,
    SettingsStore, SettingsSubscription, SettingsTransaction,
};
pub use settings_pages::{SettingsField, SettingsFieldKind};
pub use status_bar::{STATUS_BAR_WIDGET_EP, StatusBarSide, StatusBarWidget};
pub use tasks::{
    CancelFuture, CancelRegistration, CancelToken, Generation, GenerationCounter, ProgressReporter,
    ProgressSnapshot, ProgressUpdateStream, TaskCleanupPolicy, TaskError, TaskEvent, TaskEventKind,
    TaskEventStream, TaskGroup, TaskGroupId, TaskGroupOptions, TaskHandle, TaskId, TaskInfo,
    TaskOutcome, TaskPriority, TaskService, TaskStatus, TaskSubscription,
};
pub use test_runner::{
    TEST_RUNNER_EP, TEST_RUNNER_PROVIDER_EP, TestCase, TestCaseReport, TestEvent, TestEventSink,
    TestEventStream, TestResult, TestRunError, TestRunReport, TestRunSummary, TestRunner,
    TestRunnerCapabilities, TestRunnerContribution, TestRunnerProvider,
    TestRunnerProviderContribution, TestStatus, TestSuite, TestSuiteReport,
};
pub use tool_windows::{
    TOOL_WINDOW_EP, ToolWindowAnchor, ToolWindowDescriptor, ToolWindowExtensions, ToolWindowMode,
};
pub use vcs::{
    ChangeListEvent, ChangeListEventStream, ChangeListManager, CommitRequest, CommitResult,
    DEFAULT_CHANGE_LIST_ID, FileStatus, LocalChangeList, VCS_EP, VCS_STANDARD_OPTIONS,
    VcsAnnotationLine, VcsCapabilities, VcsChange, VcsChangeList, VcsContribution,
    VcsDirectoryMapping, VcsError, VcsProvider, VcsRevision, VcsRoot, VcsRootMap,
    VcsSettingsSupport,
};
pub use version::{Version, VersionRange};
pub use vfs::{
    FileKind, FileMetadata, FileType, LocalFileSystem, MemoryFileSystem, VFS_EVENTS, VfsEntry,
    VfsError, VfsEvent, VfsEventStream, VfsService, VfsWatcher, VirtualFile, VirtualFilePointer,
    VirtualFileSystem,
};
pub use window_sessions::{
    WINDOW_SESSIONS_FILE, WINDOW_SESSIONS_SCHEMA_VERSION, WindowGeometry, WindowId, WindowSession,
    WindowSessionError, WindowSessionService, session_timestamp_ms,
};
