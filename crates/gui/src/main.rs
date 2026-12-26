//! Corevia Desktop GUI binary entry point and top-level Iced daemon state machine.
//!
//! Coordinates the full lifecycle of the desktop client:
//! - **Startup & single-instance guard**: acquires `single_instance::acquire`, initializes
//!   structured logging (`logging::init`), configures the expected SHA-256 digest for the
//!   external `i18n` dynamic library in release builds, and defaults Windows rendering to
//!   DX12 (`WGPU_BACKEND=dx12`) with mailbox presentation.
//! - **Two-window splash handoff**: opens a frameless splash window first, cloaks/prepares
//!   it on Windows to eliminate white-flash artifacts, preloads the maximized main window in
//!   the background, and cross-fades out the splash once initialization completes.
//! - **Authentication & first-run setup**: checks server setup status, manages login/lockout
//!   and OS credential persistence, and smoothly animates into the authenticated `Shell`.
//! - **Realtime & background subscriptions**: maintains WebSocket CRM/chat/notification
//!   streams, session expiration watchers, live OS theme tracking, keyboard shortcuts
//!   (`Tab`, `Escape`, `Ctrl+K`), and frame-paced animation ticks.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

mod components;
mod desktop_notify;
mod i18n;
mod logging;
mod native_platform;
mod native_tray;
mod native_window;
mod single_instance;
mod theme;
mod views;

use components::{backdrop, title_bar};
use corevia_api::{ApiClient, SessionEvent};
use corevia_core::avatar::{PreparedAvatar, AVATAR_PIXEL_SIZE};
use corevia_core::clients::{
    ClientAgreementEntry, ClientEntry, ClientOrderEntry, ClientSearchField, ClientSort,
};
use corevia_core::companies::{CompanyEntry, CompanySearchField, CompanySort};
use corevia_core::documents::{DocumentEntry, DocumentFilter, DocumentSearchField};
use corevia_core::notifications::NotificationEntry;
use corevia_core::orders::{
    OrderEntry, OrderItemDraft, OrderManagerOption, OrderSearchField, OrderSort, OrderStatusFilter,
};
use corevia_core::payments::{
    format_price, validate_due_date, DebtorEntry, DebtorStatusFilter, PaymentEntry, PaymentOutcome,
    PaymentSearchField,
};
use corevia_core::platform::DatabaseBackupEntry;
use corevia_core::products::{ProductEntry, ProductSearchField, ProductSort};
use corevia_core::reports::{AnnualReportData, GenerateOutcome};
use corevia_core::scheduler::SystemTaskSettings;
use corevia_core::session::{Session, User};
use corevia_core::setup::{SetupApiError, SetupStatus};
use corevia_core::tasks::{
    CommentEntry, OrderOption, PersonOption, TaskBoard, TaskDetail, TaskSearchField,
};
use corevia_core::users::{find_user_display_name, parse_categories, UserSearchField};
use iced::animation::Easing;
use iced::futures::channel::mpsc;
use iced::futures::{SinkExt, Stream};
use iced::widget::{container, operation, responsive, scrollable, stack};
use iced::{
    event, keyboard, stream, window, Animation, Element, Length, Padding, Size, Subscription, Task,
};
use std::any::TypeId;
use std::hash::{Hash, Hasher};
use std::time::{Duration, Instant};
use theme::{rgb, ThemeMode, FONT};
use views::clients::{AgreementFieldId, ClientFieldId, Clients};
use views::companies::{Companies, CompanyFieldId};
use views::documents;
use views::login::{self, Login, LoginFailure};
use views::orders::{OrderConfirmKind, OrderEntityPreview, OrderItemField, Orders};
use views::payments::PaymentDateTarget;
use views::profile::{self, ProfileButton, ProfileCardId};
use views::notifications::ToastTone;
use views::scheduler::{PendingBackupRestore, SchedulerStatusKind, SchedulerTimeField};
use views::settings::{self, ServerVersionState, Settings};
use views::setup::{
    self, SchedulePreset, Setup, SetupAdminField, SetupCompanyField, SetupScheduleField,
    WizardStage,
};
use views::shell::{self, NoticeKind, Page, Shell};
use views::splash::{self, Splash};
use views::tasks::TaskPickerId;
use views::users::UsersModalMode;

/// Unified message enum driving all Iced `App::update` transitions across windows,
/// authentication, CRM CRUD modules, AI streaming, team chat, realtime WebSocket events,
/// and settings/notification popovers.
/// Aggregated payload loaded for the Customization & Recycle Bin administration page.
type CustomizationLoadBundle = (
    Vec<corevia_core::flexibility::TagEntry>,
    Vec<corevia_core::flexibility::CustomFieldDefinitionEntry>,
    Vec<corevia_core::flexibility::TrashItemEntry>,
    Vec<corevia_core::flexibility::ModuleFlagEntry>,
    Vec<corevia_core::flexibility::CustomRoleEntry>,
    Vec<corevia_core::flexibility::PermissionDescriptor>,
    Vec<corevia_core::flexibility::DocumentTemplateEntry>,
    Vec<corevia_core::flexibility::AutomationRuleEntry>,
    Vec<corevia_core::flexibility::AdminOidcProviderEntry>,
    Option<corevia_core::flexibility::RagStatus>,
);

/// Aggregated payload loaded for the Webhooks, Deliveries & RabbitMQ administration page.
type WebhooksLoadBundle = (
    Vec<corevia_core::growth::ApiKeySummary>,
    Vec<corevia_core::growth::WebhookSubscriptionSummary>,
    corevia_core::pagination::PageResult<corevia_core::growth::WebhookDeliverySummary>,
    Option<corevia_core::growth::RabbitMqOverview>,
    Option<corevia_core::growth::WebhookEventCatalog>,
);

type ClientDetailsBundle = (f64, Vec<ClientAgreementEntry>, Vec<ClientOrderEntry>);
type OrderCreateRefsBundle = (
    Vec<CompanyEntry>,
    Vec<ClientEntry>,
    Vec<ProductEntry>,
    Vec<OrderManagerOption>,
);

/// Aggregated tag and custom-field payload loaded for an opened client detail modal.
type ClientFlexibilityBundle = (
    Vec<corevia_core::flexibility::TagEntry>,
    Vec<corevia_core::flexibility::TagEntry>,
    Vec<corevia_core::flexibility::CustomFieldValueEntry>,
    Vec<corevia_core::flexibility::ClientRevisionEntry>,
    Vec<corevia_core::flexibility::AttachmentEntry>,
);

#[derive(Debug, Clone)]
pub enum Message {
    SplashOpened(window::Id),
    RevealSplash,
    DragSplash,
    SplashLibrariesVerified(bool),
    SplashResourcesLoaded,
    MainOpened(window::Id),
    MainHwndReady(Option<isize>),
    MainFocused(bool),
    RevealMain,
    CloseRequested(window::Id),
    WindowClosed(window::Id),
    Tick(Instant),
    DragWindow,
    Minimize,
    ToggleMaximize,
    Close,
    Resized(window::Id, Size),
    Maximized(bool),
    ExportDiagnostics,
    UsernameChanged(String),
    PasswordChanged(String),
    LoginTotpChanged(String),
    LoginPasswordFocus(bool),
    TogglePassword,
    ToggleRememberMe,
    EyeHover(bool),
    Submit,
    BiometricAvailable(bool),
    BiometricLogin,
    BiometricVerified(corevia_core::biometrics::BiometricResult),
    LoginLockTick,
    LoggedIn(Result<Session, LoginFailure>),
    Tab(bool),
    Escape,
    Navigate(Page),
    NavigateBack,
    NavigateForward,
    NavHover(Page, bool),
    PageScrolled(Page, scrollable::Viewport),
    PageScrollTop,
    DashboardRefresh,
    DashboardWidgetReorder(
        corevia_core::dashboard_layout::DashboardWidget,
        corevia_core::dashboard_layout::DashboardWidget,
    ),
    DashboardWidgetCommit,
    DashboardResetLayout,
    LogoutRequested,
    LoggedOut(Result<(), String>),
    SessionEvent(SessionEvent),

    NotificationsLoaded(
        Result<(corevia_core::pagination::PageResult<NotificationEntry>, usize), String>,
    ),
    NotificationsPageSelected(usize),
    WsRealtime(corevia_core::notifications::WsRealtimeEvent),
    PresenceToggle,
    SidebarToggleGroup(usize),
    SidebarToggleCollapse,
    PresenceLoaded(Result<Vec<corevia_core::notifications::OnlineUserPresence>, String>),
    NotificationsTogglePanel,
    NotificationsClosePanel,
    SettingsTogglePanel,
    SettingsClosePanel,
    SettingsSetTheme(ThemeMode),
    SettingsSetLanguage(i18n::Language),
    SettingsSetHelpHints(bool),
    SettingsSetResetPageOnSwitch(bool),
    SettingsSetIdleLock(u32),
    SettingsSetCompactMode(bool),
    SettingsSetSeasonMode(corevia_core::season::SeasonMode),
    SettingsToggleSeasonal,
    IdleLockTick,
    ScreenLockBiometric,
    ScreenLockBiometricResult(corevia_core::biometrics::BiometricResult),
    CustomTestRenderTemplateBinary(String),
    CustomRefreshDiagnostics,
    CustomDiagnosticsLoaded(Result<corevia_core::flexibility::SystemDiagnostics, String>),
    SystemThemeChanged(bool),
    NetworkConnectivityChanged(bool),
    SettingsOpenProfile,
    SettingsOpenSubview,
    SettingsSelectTab(settings::SettingsTab),
    SettingsSearchChanged(String),
    SettingsSetSoundEnabled(bool),
    SettingsSetUiScale(f32),
    SettingsSetReducedMotion(bool),
    SettingsTestSound,
    SettingsOpenUpdates,
    SettingsPreviewUpdateState(settings::UpdatePreviewKind),
    SettingsCheckUpdates,
    SettingsUpdatesChecked(Result<Option<Box<corevia_api::UpdateInfo>>, String>, bool),
    SettingsInstallUpdate,
    SettingsUpdateDownloaded(Result<std::path::PathBuf, String>),
    SettingsOpenReleaseUrl,
    SettingsBackToAccount,
    SettingsOpenAppearance,
    SettingsOpenAbout,
    SettingsRefreshServerVersion,
    SettingsServerVersionLoaded(Result<String, String>),
    NotificationOpen {
        id: String,
        link: String,
    },
    NotificationDismiss(String),
    NotificationsReadAll,
    NotificationsClearAll,
    NotificationsToggleDnd,
    NotificationToastDismiss(u64),
    NotificationToastHover(u64, bool),
    NotificationToastOpen {
        toast_id: u64,
        notification_id: String,
        link: String,
    },

    ProfileCardHover(ProfileCardId, bool),
    ProfileButtonHover(ProfileButton, bool),
    ProfileButtonPress(ProfileButton, bool),
    ProfileAvatarLoaded(Result<Option<Vec<u8>>, String>),
    ProfilePickAvatar,
    ProfileAvatarPicked(Option<Result<PreparedAvatar, String>>),
    ProfileUploadAvatar,
    ProfileAvatarUploaded(Result<(), String>),
    ProfileOpenDeleteModal,
    ProfileCloseDeleteModal,
    ProfileConfirmDeleteAvatar,
    ProfileAvatarDeleted(Result<(), String>),
    ProfileCurrentPasswordChanged(String),
    ProfileNewPasswordChanged(String),
    ProfileConfirmPasswordChanged(String),
    ProfileChangePassword,
    ProfilePasswordChanged(Result<(), String>),

    UsersRefresh,
    UsersPageSelected(usize),
    UsersLoaded(Result<corevia_core::pagination::PageResult<User>, String>),
    UsersSearchChanged(String),
    UsersToggleFieldDropdown,
    UsersFieldSelected(UserSearchField),
    UsersOpenCreate,
    UsersOpenEdit(String),
    UsersOpenDelete(String),
    UsersCloseModal,
    UsersUsernameInput(String),
    UsersPasswordInput(String),
    UsersToggleRoleDropdown,
    UsersRoleSelected(String),
    UsersFirstNameInput(String),
    UsersLastNameInput(String),
    UsersCategoriesInput(String),
    UsersSubmitModal,
    UsersConfirmDelete,
    UsersMutated(&'static str, Result<Vec<User>, String>),

    TasksRefresh,
    TasksLoaded(Result<TaskBoard, String>),
    TasksSearchChanged(String),
    TasksToggleFieldDropdown,
    TasksFieldSelected(TaskSearchField),
    TaskClicked(String),
    TaskDetailLoaded(Result<TaskDetail, String>),
    TaskCommentsLoaded(String, Result<Vec<CommentEntry>, String>),
    TaskPeopleLoaded(Result<Vec<PersonOption>, String>),
    TaskPersonAvatarLoaded(String, Option<Vec<u8>>),
    TaskOrdersLoaded(Result<Vec<OrderOption>, String>),
    TaskTogglePicker(TaskPickerId),
    TaskCloseView,
    TaskPrioritySelected(String),
    TaskPriorityUpdated(Result<TaskDetail, String>),
    TaskCommentInput(String),
    TaskAddComment,
    TaskCommentAdded(String, Result<Vec<CommentEntry>, String>),
    TaskComplete,
    TaskDelete,
    TaskActionDone(Result<(), String>),
    TaskToggleSelect(String),
    TasksBulkStatus(&'static str),
    TasksBulkClear,
    TasksOpenCreate,
    TasksCloseCreate,
    TaskCreateTitle(String),
    TaskCreateDescription(String),
    TaskCreateSelectOrder(String, String),
    TaskCreateSelectAssignee(String, String),
    TaskCreateSelectPriority(String),
    TaskCalYear(i32),
    TaskCalMonth(i32),
    TaskCalDay(u32),
    TaskCalHour(i32),
    TaskCalMinute(i32),
    TaskCalConfirm,
    TaskCreateSubmit,
    TaskCreated(Result<(), String>),
    TaskOpenReassign,
    TaskCloseReassign,
    TaskReassignSelect(String, String),
    TaskReassignSubmit,
    TaskReassigned(Result<TaskDetail, String>),

    ReportsToggleYearPicker,
    ReportsYearSelected(i32),
    ReportsLoaded(i32, Result<AnnualReportData, String>),
    ReportsGenerate,
    ReportsCancelConfirm,
    ReportsConfirmRegenerate,
    ReportsGenerated(i32, GenerateOutcome),
    ReportsToggleLine(usize, usize),
    ReportsToggleStatus(usize),
    ReportsChartHover(Option<(usize, usize, usize)>),

    SchedulerLoaded(Result<SystemTaskSettings, String>),
    SchedulerBackupTimeChanged(String),
    SchedulerReminderTimeChanged(String),
    SchedulerEscalationTimeChanged(String),
    SchedulerStepTime(SchedulerTimeField, i32),
    SchedulerOutboxIntervalChanged(String),
    SchedulerStepOutbox(i32),
    SchedulerCardHover(usize, bool),
    SchedulerReset,
    SchedulerSave,
    SchedulerSaved(Result<SystemTaskSettings, String>),
    SchedulerBackupsRefresh,
    SchedulerBackupsLoaded(Result<Vec<DatabaseBackupEntry>, String>),
    SchedulerBackupCreate,
    SchedulerBackupCreated(Result<String, String>),
    SchedulerBackupPickFile,
    SchedulerBackupFilePicked(Option<(String, Vec<u8>)>),
    SchedulerBackupRequestRestore(String),
    SchedulerBackupConfirmRestore,
    SchedulerBackupCancelRestore,
    SchedulerBackupRestored(Result<String, String>),

    DocumentsRefresh,
    DocumentsLoaded(Result<corevia_core::pagination::PageResult<DocumentEntry>, String>),
    DocumentsFilterSelected(DocumentFilter),
    DocumentsSearchChanged(String),
    DocumentsToggleFieldDropdown,
    DocumentsFieldSelected(DocumentSearchField),
    DocumentsPageSelected(usize),
    DocumentDownload {
        key: String,
        url: String,
        file_name: String,
    },
    DocumentDownloaded(String, Result<Option<String>, String>),
    DocumentOpen {
        key: String,
        url: String,
        file_name: String,
    },
    DocumentOpened {
        key: String,
        result: Result<String, String>,
    },

    PaymentsRefresh,
    PaymentsPageSelected(usize),
    PaymentsLoaded(
        Option<String>,
        Result<corevia_core::pagination::PageResult<DebtorEntry>, String>,
    ),
    PaymentsSearchChanged(String),
    PaymentsToggleFieldDropdown,
    PaymentsFieldSelected(PaymentSearchField),
    PaymentsFilterSelected(DebtorStatusFilter),
    PaymentOpenInvoice(String),
    PaymentCloseInvoice,
    PaymentAdvanceLoaded(String, Result<f64, String>),
    PaymentHistoryLoaded(String, Result<Vec<PaymentEntry>, String>),
    PaymentDueDateInput(String),
    PaymentSaveDueDate,
    PaymentClearDueDate,
    PaymentDuePresetDays(i64),
    PaymentDuePresetEndOfMonth,
    TaskDuePresetDays(i64),
    TaskDuePresetEndOfMonth,
    PaymentDueDateSaved(String, bool, Result<(), String>),
    PaymentOpenCreate,
    PaymentCloseCreate,
    PaymentCreateAmountChanged(String),
    PaymentCreatePaidAtChanged(String),
    PaymentCreateToggleMethod,
    PaymentCreateMethodSelected(String),
    PaymentCreateReferenceChanged(String),
    PaymentCreateNoteChanged(String),
    PaymentCreateSubmit,
    PaymentCreated(String, Result<PaymentOutcome, String>),
    PaymentOpenRedeem,
    PaymentCloseRedeem,
    PaymentConfirmRedeem,
    PaymentRedeemed(String, Result<PaymentOutcome, String>),
    PaymentOpenVoid(String),
    PaymentCloseVoid,
    PaymentVoidReasonChanged(String),
    PaymentConfirmVoid,
    PaymentVoided(String, Result<(), String>),
    PaymentToggleCalendar(PaymentDateTarget),
    PaymentCalYear(i32),
    PaymentCalMonth(i32),
    PaymentCalDay(u32),

    ProductsRefresh,
    ProductsLoaded(Result<corevia_core::pagination::PageResult<ProductEntry>, String>),
    ProductsSearchChanged(String),
    ProductsToggleFieldDropdown,
    ProductsFieldSelected(ProductSearchField),
    ProductsToggleSortDropdown,
    ProductsSortSelected(ProductSort),
    ProductsPageSelected(usize),
    ProductOpenCreate,
    ProductCloseCreate,
    ProductCreateNameChanged(String),
    ProductCreateSkuChanged(String),
    ProductCreatePriceChanged(String),
    ProductCreateCurrencyChanged(String),
    ProductCreateCategoryChanged(String),
    ProductCreateDescriptionChanged(String),
    ProductCreateSubmit,
    ProductCreated(Result<ProductEntry, String>),
    ProductOpenDetail(String),
    ProductCloseDetail,
    ProductStartEdit,
    ProductCancelEdit,
    ProductEditNameChanged(String),
    ProductEditSkuChanged(String),
    ProductEditPriceChanged(String),
    ProductEditCurrencyChanged(String),
    ProductEditCategoryChanged(String),
    ProductEditDescriptionChanged(String),
    ProductSaveEdit,
    ProductSaved(Result<ProductEntry, String>),
    ProductOpenDelete,
    ProductCloseDelete,
    ProductConfirmDelete,
    ProductDeleted(String, Result<(), String>),

    CompaniesRefresh,
    CompaniesLoaded(Result<corevia_core::pagination::PageResult<CompanyEntry>, String>),
    CompaniesSearchChanged(String),
    CompaniesToggleFieldDropdown,
    CompaniesFieldSelected(CompanySearchField),
    CompaniesToggleSortDropdown,
    CompaniesSortSelected(CompanySort),
    CompaniesPageSelected(usize),
    CompanyOpenCreate,
    CompanyCloseCreate,
    CompanyCreateFieldChanged(CompanyFieldId, String),
    CompanyCreateSubmit,
    CompanyCreated(Result<CompanyEntry, String>),
    CompanyOpenDetail(String),
    CompanyCloseDetail,
    CompanyStartEdit,
    CompanyCancelEdit,
    CompanyEditFieldChanged(CompanyFieldId, String),
    CompanySaveEdit,
    CompanySaved(Result<CompanyEntry, String>),
    CompanyOpenDelete,
    CompanyCloseDelete,
    CompanyConfirmDelete,
    CompanyDeleted(String, Result<(), String>),

    ClientsRefresh,
    ClientsLoaded(Result<corevia_core::pagination::PageResult<ClientEntry>, String>),
    ClientsSearchChanged(String),
    ClientsResetFilters,
    ClientOpenQuickView(String),
    ClientCloseQuickView,
    ClientsToggleFieldDropdown,
    ClientsFieldSelected(ClientSearchField),
    ClientsToggleSortDropdown,
    ClientsSortSelected(ClientSort),
    ClientsPageSelected(usize),
    ClientOpenCreate,
    ClientCloseCreate,
    ClientCreateFieldChanged(ClientFieldId, String),
    ClientCreateSubmit,
    ClientCreated(Result<ClientEntry, String>),
    ClientOpenDetail(String),
    ClientCloseDetail,
    ClientDetailsBundleLoaded(String, Result<ClientDetailsBundle, String>),
    ClientAgreementsLoaded(String, Result<Vec<ClientAgreementEntry>, String>),
    ClientStartEdit,
    ClientCancelEdit,
    ClientEditFieldChanged(ClientFieldId, String),
    ClientSaveEdit,
    ClientSaved(Result<ClientEntry, String>),
    ClientOpenDelete,
    ClientCloseDelete,
    ClientConfirmDelete,
    ClientDeleted(String, Result<(), String>),
    ClientOpenAgreement,
    ClientCloseAgreement,
    ClientAgreementCompaniesLoaded(Result<Vec<CompanyEntry>, String>),
    ClientAgreementToggleCompanyDropdown,
    ClientAgreementCompanySelected(String),
    ClientAgreementFieldChanged(AgreementFieldId, String),
    ClientAgreementToggleCalendar,
    ClientAgreementCalYear(i32),
    ClientAgreementCalMonth(i32),
    ClientAgreementCalDay(u32),
    ClientAgreementSubmit,
    ClientAgreementCreated(String, Result<ClientAgreementEntry, String>),

    OrdersRefresh,
    OrdersLoaded(Result<corevia_core::pagination::PageResult<OrderEntry>, String>),
    OrdersProductsLoaded(Result<Vec<ProductEntry>, String>),
    OrdersSearchChanged(String),
    OrdersResetFilters,
    OrdersToggleFieldDropdown,
    OrdersFieldSelected(OrderSearchField),
    OrdersToggleStatusDropdown,
    OrdersStatusSelected(OrderStatusFilter),
    OrdersToggleSortDropdown,
    OrdersSortSelected(OrderSort),
    OrdersPageSelected(usize),
    OrderOpenDetail(String),
    OrderCloseDetail,
    OrderDownloadDocument(bool),
    OrderDocumentDownloaded(bool, Result<Option<String>, String>),
    OrderOpenEdit,
    OrderCloseEdit,
    OrderEditToggleProductDropdown(usize),
    OrderEditItemProductSelected(usize, String),
    OrderEditItemFieldChanged(usize, OrderItemField, String),
    OrderEditAddItem,
    OrderEditRemoveItem(usize),
    OrderEditSubmit,
    OrderEdited(Result<OrderEntry, String>),
    OrderOpenConfirm(OrderConfirmKind),
    OrderCloseConfirm,
    OrderConfirmAction,
    OrderActionDone(OrderConfirmKind, Result<(), String>),
    OrdersOpenCreateView,
    OrdersBackToList,
    OrderCreateRefsLoaded(Result<OrderCreateRefsBundle, String>),
    OrderManagerAvatarLoaded(String, Option<Vec<u8>>),
    OrderCreateToggleCompanyDropdown,
    OrderCreateCompanySelected(String),
    OrderCreateToggleClientDropdown,
    OrderCreateClientSelected(String),
    OrderCreateToggleManagerDropdown,
    OrderCreateManagerSelected(Option<String>),
    OrderCreateOpenPreview(OrderEntityPreview),
    OrderCreateClosePreview,
    OrderCreateAddItem,
    OrderCreateRemoveItem(usize),
    OrderCreateToggleProductDropdown(usize),
    OrderCreateItemProductSelected(usize, String),
    OrderCreateItemFieldChanged(usize, OrderItemField, String),
    OrderCreateSubmit,
    OrderCreated(Result<OrderEntry, String>),

    SetupCheckStatus,
    SetupStatusLoaded(Result<SetupStatus, String>),
    SetupStartWizard,
    SetupBackToNotice,
    SetupGoToLogin,
    SetupGoToStage(WizardStage),
    SetupServerUrlChanged(String),
    SetupToggleShowPasswords,
    SetupGeneratePassword,
    SetupAdminFieldChanged(SetupAdminField, String),
    SetupSubmitAdministrator,
    SetupAdministratorCreated(Result<String, SetupApiError>),
    SetupCompanyFieldChanged(SetupCompanyField, String),
    SetupSetCurrency(&'static str),
    SetupSetRateSource(&'static str),
    SetupApplySchedulePreset(SchedulePreset),
    SetupScheduleFieldChanged(SetupScheduleField, String),
    SetupScheduleStep(SetupScheduleField, i32),
    SetupToggleModule(&'static str),
    SetupSubmitSchedules,
    SetupSchedulesCompleted(Result<Session, SetupApiError>),

    AiInputChanged(String),
    AiQuickPrompt(String),
    AiOpenHistory,
    AiCloseHistory,
    AiToggleSection(String),
    AiLinkClicked(String),
    AiNewChat,
    AiRetry,
    AiStatusLoaded(Result<corevia_core::ai::AiStatus, String>),
    AiSessionsLoaded(Result<Vec<corevia_core::ai::AiChatSessionSummary>, String>),
    AiSelectSession(String),
    AiSessionLoaded(Result<corevia_core::ai::AiChatSessionDetail, String>),
    AiDeleteSession(String),
    AiSessionDeleted(String, Result<(), String>),
    AiSend,
    AiCancel,
    AiCopilotRefresh,
    AiCopilotLoaded(Result<Vec<views::ai_chat::CopilotInsightItem>, String>),
    AiCopilotDismiss(i64),
    DocumentVerifyIssue {
        doc_type: String,
        entity_id: i64,
        doc_number: String,
        client_name: String,
    },
    DocumentVerifyIssued(Result<String, String>),
    DocumentVerifyRevoke {
        doc_type: String,
        entity_id: i64,
    },
    DocumentVerifyRevoked(Result<(), String>),
    OrderAiIntakeChanged(String),
    OrderAiIntakeParse,
    OrderAiIntakeLoaded(Result<serde_json::Value, String>),
    OrderMarginPreview,
    OrderMarginPreviewLoaded(Result<(f64, bool), String>),
    AiStreamEvent(corevia_core::ai::AiStreamEvent),
    AiOpenOversight,
    AiCloseOversight,
    AiOversightSearchChanged(String),
    AiOversightToggleFlagged,
    AiOversightRefresh,
    AiOversightSessionsLoaded(Result<Vec<corevia_core::ai::AiAdminSessionSummary>, String>),
    AiOversightSelectSession(String),
    AiOversightDetailLoaded(Result<corevia_core::ai::AiAdminSessionDetail, String>),
    AiOversightBackToList,

    AuditLoaded(Result<corevia_core::pagination::PageResult<corevia_core::audit::AuditEntry>, String>),
    AuditFilterChanged(String),
    AuditSearchChanged(String),
    AuditPageSelected(usize),
    AuditRefresh,
    AuditVerifyIntegrity,
    AuditIntegrityVerified(Result<(bool, usize, Option<i64>), String>),
    UiScaleDelta(f32),
    UiScaleReset,

    ChatTogglePeers,
    ChatSearchChanged(String),
    ChatInputChanged(String),
    ChatOpenDirect(i64),
    ChatOpened(Result<corevia_core::chat::ChatSummary, String>),
    ChatListLoaded(Result<Vec<corevia_core::chat::ChatSummary>, String>),
    ChatPeersLoaded(Result<Vec<corevia_core::chat::ChatPeer>, String>),
    ChatSelect(String),
    ChatMessagesLoaded(String, Result<Vec<corevia_core::chat::ChatMessage>, String>),
    ChatSend,
    ChatSent(Result<corevia_core::chat::ChatMessage, String>),
    ChatContextMenu(Option<String>),
    ChatDismissContextMenu,
    ChatStartReply(String),
    ChatCancelReply,
    ChatCopyMessage(String),
    ChatOpenForward(String),
    ChatForwardSearchChanged(String),
    ChatForwardToChat(String),
    ChatForwardToPeer(i64),
    ChatCloseForward,
    ChatOpenDeleteConfirm(String),
    ChatToggleDeleteForEveryone,
    ChatConfirmDelete,
    ChatCloseDeleteConfirm,
    ChatMessageDeleted(Result<(), String>),
    ChatSetFilterTab(views::chats::ChatFilterTab),
    ChatInChatSearchChanged(String),
    ChatStartEdit(String),
    ChatCancelEdit,
    ChatMessageEdited(Result<corevia_core::chat::ChatMessage, String>),
    ChatToggleReaction(String, String, String),
    ChatPinMessage(String, String),
    ChatUnpinMessage(String),
    ChatCreateTaskFromMessage(String),
    ChatSummarizeWithAi,
    ChatActionDone(Result<(), String>),

    SettingsOpenAi,
    SettingsAiProviderSelected(corevia_core::ai::AiProvider),
    SettingsAiFieldChanged(settings::AiSettingsField, String),
    SettingsAiLoaded(Result<corevia_core::ai::AiAdminSettings, String>),
    SettingsAiSave,
    SettingsAiSaved(Result<corevia_core::ai::AiAdminSettings, String>),
    SettingsAiCheck,
    SettingsAiChecked(Result<corevia_core::ai::AiConnectionCheck, String>),

    SettingsOpenMail,
    SettingsMailFieldChanged(settings::MailSettingsField, String),
    SettingsMailToggle(settings::MailSettingsToggle),
    SettingsMailLoaded(
        Result<(corevia_core::mail::MailSettings, Vec<corevia_core::mail::EmailLogEntry>), String>,
    ),
    SettingsMailSave,
    SettingsMailSaved(Result<corevia_core::mail::MailSettings, String>),
    SettingsMailSendTest,
    SettingsMailTestSent(Result<corevia_core::mail::EmailLogEntry, String>),

    UpdateChecked(Option<corevia_api::UpdateInfo>),

    GlobalSearchOpen,
    GlobalSearchClose,
    GlobalSearchChanged(String),
    GlobalSearchLoaded(Result<Vec<corevia_core::platform::GlobalSearchResult>, String>),
    GlobalSearchSelect(corevia_core::platform::GlobalSearchResult),
    GlobalSearchMove(isize),
    GlobalSearchConfirm,

    ClientOpenTimeline(i64, String),
    ClientTimelineLoaded(Result<Vec<corevia_core::platform::ClientTimelineEntry>, String>),
    ClientNoteInputChanged(String),
    ClientNoteSubmit,
    ClientNoteSaved(Result<(), String>),
    ClientTimelineClose,

    ChatPickAttachment,
    ChatAttachmentPicked(Option<(String, Vec<u8>)>),
    ChatDownloadAttachment(String, String, String),
    ChatAttachmentDownloaded(Result<String, String>),

    ExportExcel(String),
    ExportFinished(Result<String, String>),

    ProfileSessionsLoaded(Result<Vec<corevia_core::platform::UserSessionEntry>, String>),
    ProfileMfaStatusLoaded(Result<corevia_core::flexibility::MfaStatus, String>),
    ProfileMfaBeginSetup,
    ProfilePasskeysLoaded(Result<Vec<corevia_core::flexibility::PasskeyEntry>, String>),
    ProfilePasskeyLabelChanged(String),
    ProfilePasskeyAdd,
    ProfilePasskeyAdded(Result<corevia_core::flexibility::PasskeyEntry, String>),
    ProfilePasskeyDelete(String),
    ProfilePasskeyDeleted(Result<String, String>),
    ProfileMfaSetupLoaded(Result<corevia_core::flexibility::MfaSetupResponse, String>),
    ProfileMfaCodeChanged(String),
    ProfileMfaConfirm,
    ProfileMfaConfirmed(Result<corevia_core::flexibility::MfaConfirmResponse, String>),
    ProfileMfaDisable,
    ProfileMfaDisabled(Result<(), String>),
    ProfileRevokeSession(String),
    ProfileRevokeOtherSessions,
    ProfileSessionRevoked(Result<(), String>),

    TasksToggleKanban,
    TasksCalStepMonth(i32),
    TasksCalSelectDay(u32),
    TasksCalToday,
    TaskQuickStatus(String, String),
    TaskDragStart(String),
    TaskDragHover(Option<&'static str>),
    TaskDragDrop(&'static str),

    ChatOpenGroupModal,
    ChatCloseGroupModal,
    ChatGroupTitleChanged(String),
    ChatGroupToggleMember(i64),
    ChatCreateGroupSubmit,

    PinsLoaded(Result<Vec<corevia_core::platform::UserPinEntry>, String>),
    PinToggle {
        entity_type: String,
        entity_id: String,
        title: String,
        subtitle: String,
    },
    PinOpen(corevia_core::platform::UserPinEntry),

    // Leads & Pipeline
    LeadsRefresh,
    LeadsLoaded(
        Result<
            (
                corevia_core::pagination::PageResult<corevia_core::growth::LeadEntry>,
                corevia_core::growth::PipelineSummary,
            ),
            String,
        >,
    ),
    LeadFilterStage(Option<&'static str>),
    LeadSearchChanged(String),
    LeadsResetFilters,
    LeadsPageSelected(usize),
    LeadOpenCreate,
    LeadCloseCreate,
    LeadFormTitle(String),
    LeadFormContact(String),
    LeadFormCompany(String),
    LeadFormEmail(String),
    LeadFormPhone(String),
    LeadFormSource(String),
    LeadFormValue(String),
    LeadFormNotes(String),
    LeadSubmitCreate,
    LeadMutated(Result<&'static str, String>),
    LeadAdvanceStage(i64, &'static str),
    LeadDragStart(i64),
    LeadDragHover(Option<&'static str>),
    LeadDragDrop(&'static str),
    LeadConvert(i64),
    LeadDelete(i64),

    // Commercial Quotes
    QuotesRefresh,
    QuotesLoaded(Result<corevia_core::pagination::PageResult<corevia_core::growth::QuoteEntry>, String>),
    QuoteFilterStatus(Option<&'static str>),
    QuotesPageSelected(usize),
    QuoteOpenCreate,
    QuoteCloseCreate,
    QuoteCycleCompany,
    QuoteCycleClient,
    QuoteCycleProduct,
    QuoteFormQty(String),
    QuoteFormVat(String),
    QuoteFormDiscount(String),
    QuoteFormNotes(String),
    QuoteSubmitCreate,
    QuoteSetStatus(i64, &'static str),
    QuoteConvertToOrder(i64),
    QuoteDelete(i64),
    QuoteCopyPortalLink(i64),
    QuoteSendEmail(i64),
    OrderCopyPortalLink(String),
    PaymentSendReminder(String),
    PortalLinkReady(Result<corevia_core::mail::PortalLinkResponse, String>),
    EmailActionDone(Result<(corevia_core::mail::EmailLogEntry, bool), String>),
    QuoteMutated(Result<&'static str, String>),

    // Webhooks & API Keys + RabbitMQ Monitor
    WebhooksRefresh,
    WebhooksLoaded(Result<WebhooksLoadBundle, String>),
    WebhookKeyNameChanged(String),
    WebhookCreateKey,
    WebhookKeyCreated(Result<corevia_core::growth::ApiKeyCreated, String>),
    WebhookRevokeKey(i64),
    WebhookSubNameChanged(String),
    WebhookSubUrlChanged(String),
    WebhookSubEventsChanged(String),
    WebhookAppendEvent(String),
    WebhookCreateSub,
    WebhookSubCreated(Result<corevia_core::growth::WebhookSubscriptionCreated, String>),
    WebhookDeleteSub(i64),
    WebhookTestSub(i64),
    WebhookRetryDelivery(i64),
    WebhookDeliveriesPageSelected(usize),
    RabbitMqReplayDlq(String),
    RabbitMqPurgeDlq(String),
    RabbitMqRetryOutbox,
    WebhookCopySecret(String),
    WebhookMutated(Result<&'static str, String>),

    // CSV / Excel Bulk Import
    ImportClientsPick,
    ImportClientsDone(Result<corevia_core::growth::ImportResult, String>),
    ImportProductsPick,
    ImportProductsDone(Result<corevia_core::growth::ImportResult, String>),

    // Customization (Colored Tags, Custom Fields, 30-day Recycle Bin)
    CustomRefresh,
    CustomLoaded(Result<CustomizationLoadBundle, String>),
    CustomSelectTab(views::customization::CustomizationTab),
    FeaturesLoaded(Result<std::collections::HashMap<String, bool>, String>),
    CustomToggleModule(String, bool),
    CustomModuleToggled(Result<corevia_core::flexibility::ModuleFlagEntry, String>),
    CustomRoleCodeChanged(String),
    CustomRoleNameChanged(String),
    CustomRoleDescChanged(String),
    CustomRoleTogglePerm(String),
    CustomCreateRole,
    CustomDeleteRole(i64),
    CustomResetTemplateBinary(String),
    CustomUploadTemplatePick(String),
    CustomDownloadTemplateBinary(String),
    CustomTemplateDownloaded(Result<String, String>),
    CustomTemplateUploaded(Result<corevia_core::flexibility::DocumentTemplateEntry, String>),
    CustomEditTemplate(String),
    CustomCloseTemplateEditor,
    CustomTemplateSubjectChanged(String),
    CustomTemplateBodyAction(iced::widget::text_editor::Action),
    CustomTemplateInsertVar(String),
    CustomTemplateCopyVar(String),
    CustomTemplatePreviewDebounced(u64),
    CustomSaveTemplate,
    CustomToggleTemplatePreviewMobile,
    CustomOpenTemplateInBrowser,
    ShortcutsToggle,
    ScreenLock,
    ScreenLockPasswordChanged(String),
    ScreenLockSubmit,
    ScreenLockVerified(Result<(), String>),
    ClearClipboardIfUnchanged(u64),
    CustomPreviewTemplate(String),
    CustomTemplatePreviewLoaded(Result<corevia_core::flexibility::RenderedTemplatePreview, String>),
    CustomRagQueryChanged(String),
    CustomRagSearch,
    CustomRagSearchLoaded(Result<Vec<corevia_core::flexibility::RagSearchHit>, String>),
    CustomRagUploadPick,
    CustomRagUploaded(Result<String, String>),
    AiToggleUseRag,
    LoginOidcProvidersLoaded(Vec<corevia_core::flexibility::OidcProviderEntry>),
    LoginOidcStart(String),
    LoginPasskeyStart,
    LoginPasskeyFinished(Result<corevia_core::session::Session, String>),
    EntityUploadAttachmentPick(String, i64),
    EntityAttachmentUploaded(String, i64, Result<corevia_core::flexibility::AttachmentEntry, String>),
    EntityDeleteAttachment(String, i64, i64),
    EntityAttachmentDeleted(String, i64, Result<(), String>),
    EntityAttachmentsLoaded(String, i64, Result<Vec<corevia_core::flexibility::AttachmentEntry>, String>),
    EntityDownloadAttachment(i64, String),
    EntityAttachmentDownloaded(Result<String, String>),
    OrderRevisionsLoaded(i64, Result<Vec<corevia_core::flexibility::OrderRevisionEntry>, String>),
    OrderRestoreRevision(i64, i64),
    OrderRevisionRestored(i64, Result<String, String>),
    CustomInventoryLoaded(Result<Vec<corevia_core::flexibility::InventoryItemEntry>, String>),
    CustomInventoryDeltaChanged(String),
    CustomInventoryReasonChanged(String),
    CustomInventoryAdjust(i64),
    CustomInventoryToggleTrack(i64, bool, f64),
    CustomCurrencyLoaded(
        Result<
            (
                corevia_core::flexibility::CurrencySettingsEntry,
                Vec<corevia_core::flexibility::ExchangeRateEntry>,
            ),
            String,
        >,
    ),
    CustomCurrencyBaseChanged(String),
    CustomCurrencySourceChanged(String),
    CustomCurrencyToggleAutoSync,
    CustomCurrencySaveSettings,
    CustomCurrencySyncNow,
    CustomCurrencyManualBaseChanged(String),
    CustomCurrencyManualTargetChanged(String),
    CustomCurrencyManualRateChanged(String),
    CustomCurrencyManualPreset(&'static str, &'static str),
    CustomCurrencySwapManualPair,
    CustomCurrencyPickRate(String, String, String),
    CustomCurrencySaveManualRate,
    CustomCurrencyDeleteRate(i64),
    CustomAutoExecutionsLoaded(Result<Vec<corevia_core::flexibility::AutomationExecutionEntry>, String>),
    CustomDeadlinesLoaded(Result<Vec<corevia_core::flexibility::DeadlineEventEntry>, String>),
    LeadsToggleKanban,
    LeadToggleSelect(i64),
    LeadClearSelection,
    LeadBulkSetStage(&'static str),
    LeadBulkDelete,
    LeadBulkDone(Result<usize, String>),
    PaletteQuickAction(&'static str),
    CopyText { value: String, label: String },
    LeadsApplyPreset { stage: Option<&'static str>, search: String },
    LeadsSavePreset,
    LeadsRemovePreset(usize),
    TasksSavePreset,
    TasksRemovePreset(usize),
    ClientToggleSelect(String),
    ClientsClearSelection,
    ClientsBulkExportCsv,
    OrderToggleSelect(String),
    OrdersClearSelection,
    OrdersBulkExportCsv,
    OrdersApplyPreset { status: OrderStatusFilter, search: String },
    OrdersSavePreset,
    OrdersRemovePreset(usize),
    AiDismissConfirm(usize),
    AiInsertMention(String),
    AiSavePromptTemplate,
    AiRemovePromptTemplate(usize),
    AiSetReasoningEffort(Option<String>),
    DashboardAiBrief,
    AiDraftFromContext(String),
    SyncOfflineQueue,
    OfflineQueueSynced(usize),
    TrayEvent(native_tray::TrayEvent),
    UsersCustomRolesLoaded(Result<Vec<corevia_core::flexibility::CustomRoleEntry>, String>),
    UsersCustomRoleSelected(i64),
    CustomAutoNameChanged(String),
    CustomAutoTriggerChanged(String),
    CustomAutoConditionChanged(String),
    CustomAutoActionChanged(String),
    CustomCreateAutoRule,
    CustomToggleAutoRule(i64, bool),
    CustomTestAutoRule(i64),
    CustomDeleteAutoRule(i64),
    CustomOidcCodeChanged(String),
    CustomOidcNameChanged(String),
    CustomOidcIssuerChanged(String),
    CustomOidcClientIdChanged(String),
    CustomSaveOidcProvider,
    CustomDeleteOidcProvider(i64),
    CustomTagNameChanged(String),
    CustomTagColorChanged(String),
    CustomCreateTag,
    CustomDeleteTag(i64),
    CustomFieldEntityChanged(String),
    CustomFieldKeyChanged(String),
    CustomFieldLabelChanged(String),
    CustomFieldTypeChanged(String),
    CustomFieldOptionsChanged(String),
    CustomCreateField,
    CustomDeleteField(i64),
    CustomRestoreTrash(i64),
    CustomTrashRestored(Result<String, String>),
    CustomDeleteTrash(i64),
    CustomPurgeTrash,
    CustomMutated(Result<&'static str, String>),

    // Client Flexibility (Tags, Custom Fields) & AI 360° Brief
    ClientFlexibilityLoaded(String, Result<ClientFlexibilityBundle, String>),
    ClientRestoreRevision(i64, i64),
    ClientRevisionRestored(i64, Result<(), String>),
    ClientUploadAttachmentPick(i64),
    ClientAttachmentUploaded(i64, Result<corevia_core::flexibility::AttachmentEntry, String>),
    ClientDeleteAttachment(i64, i64),
    ClientAttachmentDeleted(i64, Result<(), String>),
    ClientAssignTag(i64, i64),
    ClientUnassignTag(i64, i64),
    ClientTagsUpdated(i64, Result<Vec<corevia_core::flexibility::TagEntry>, String>),
    ClientCustomFieldChanged(i64, String),
    ClientSaveCustomFields(i64),
    ClientCustomFieldsSaved(
        i64,
        Result<Vec<corevia_core::flexibility::CustomFieldValueEntry>, String>,
    ),
    ClientRequestAiSummary(i64),
    ClientAiSummaryLoaded(i64, Result<corevia_core::flexibility::ClientAiSummary, String>),

    // Native Window Drag & Drop
    WindowFileHovered,
    WindowFilesHoveredLeft,
    WindowFileDropped(std::path::PathBuf),

    /// Placeholder no-op message used by modal backdrop capture areas and fire-and-forget tasks.
    Noop,
}

/// Returns the formatted package version string (e.g. `"v0.2.0"`).
pub fn version_text() -> String {
    format!("v{}", env!("CARGO_PKG_VERSION"))
}

/// Opens a streaming Iced `Task` that forwards SSE chunks from `ApiClient::ai_chat_stream`
/// Spawns an SSE AI chat stream with optional PGVector RAG enrichment, forwarding chunks and
/// completion events as `Message::AiStreamEvent`.
fn spawn_ai_stream_with_rag(
    api: ApiClient,
    prompt: String,
    history: Vec<(String, String)>,
    session_id: Option<String>,
    use_rag: bool,
    reasoning_effort: Option<String>,
) -> Task<Message> {
    Task::stream(stream::channel(
        64,
        move |mut output: mpsc::Sender<Message>| async move {
            let res = api
                .ai_chat_stream_with_options(
                    &prompt,
                    &history,
                    session_id.as_deref(),
                    use_rag,
                    reasoning_effort.as_deref(),
                    |ev| {
                        let _ = output.try_send(Message::AiStreamEvent(ev));
                    },
                )
                .await;
            if let Err(err) = res {
                let _ = output.try_send(Message::AiStreamEvent(
                    corevia_core::ai::AiStreamEvent::Error(err.to_string()),
                ));
            }
        },
    ))
}

/// Root application state for the Iced daemon, owning both the splash and main windows,
/// HTTP/WebSocket API client, login/setup flows, theme/auth transition animations, and `Shell`.
struct App {
    api: ApiClient,
    splash_window: Option<window::Id>,
    splash_prepared: bool,
    splash_revealed: bool,
    splash_frames: u8,
    splash: Splash,
    main_window: Option<window::Id>,
    main_hwnd: Option<isize>,
    main_focused: bool,
    main_minimized: bool,
    main_prepared: bool,
    main_revealed: bool,
    main_frames: u8,
    maximized: bool,
    login: Login,
    setup: Setup,
    settings: Settings,
    authenticated: bool,
    ws_session_epoch: u64,
    ws_had_disconnect: bool,
    ws_page_tx: std::sync::Arc<std::sync::Mutex<Option<corevia_api::RealtimePageSender>>>,
    auth_progress: Animation<bool>,
    theme_anim: Animation<bool>,
    season_prev: corevia_core::season::Season,
    season_anim: Animation<bool>,
    focus_login_pending: bool,
    ai_stream_handle: Option<iced::task::Handle>,
    now: Instant,
    started_at: Instant,
    shell: Shell,
    shortcuts_open: bool,
    screen_locked: bool,
    lock_password: String,
    lock_error: String,
    lock_busy: bool,
    clipboard_secret_seq: u64,
    ui_scale: f32,
    celebrate_since: Option<Instant>,
    last_activity: Instant,
}

/// Builds an Iced `window::Icon` from the cached dark or light PNG logo.
fn app_icon_for(light: bool) -> Option<window::Icon> {
    let (w, h, rgba) = title_bar::logo_rgba_for(light)?;
    window::icon::from_rgba(rgba, w, h).ok()
}

/// Returns the `window::Icon` matching the currently active theme.
fn app_icon() -> Option<window::Icon> {
    app_icon_for(theme::is_light())
}

/// Constructs window creation settings for the frameless, initially hidden splash window.
fn splash_window_settings() -> window::Settings {
    window::Settings {
        size: Size::new(splash::WIDTH, splash::HEIGHT),
        position: window::Position::Centered,
        maximized: false,
        visible: false,
        resizable: false,
        decorations: false,
        transparent: false,
        level: window::Level::AlwaysOnTop,
        exit_on_close_request: false,
        icon: None,
        ..window::Settings::default()
    }
}

/// Constructs window creation settings for the frameless, initially hidden maximized main window.
fn main_window_settings() -> window::Settings {
    window::Settings {
        size: Size::new(1440.0, 900.0),
        maximized: true,
        visible: false,
        transparent: false,
        min_size: Some(Size::new(360.0, 560.0)),
        decorations: false,
        exit_on_close_request: false,
        icon: app_icon(),
        ..window::Settings::default()
    }
}

/// Subscription recipe key wrapping `ApiClient` session-lifecycle broadcasts.
#[derive(Clone)]
struct SessionWatcher {
    api: ApiClient,
}

impl Hash for SessionWatcher {
    fn hash<H: Hasher>(&self, state: &mut H) {
        TypeId::of::<Self>().hash(state);
    }
}

/// Streams `SessionEvent` updates from `ApiClient::subscribe_session` into `Message::SessionEvent`.
fn watch_session(watcher: &SessionWatcher) -> impl Stream<Item = Message> + use<> {
    let mut sub = watcher.api.subscribe_session();

    stream::channel(16, move |mut output: mpsc::Sender<Message>| async move {
        while let Some(event) = sub.recv().await {
            if output.send(Message::SessionEvent(event)).await.is_err() {
                break;
            }
        }
    })
}

/// Subscription recipe key for the authenticated WebSocket realtime stream.
///
/// Includes `epoch` and `subscribe_security` in its `Hash` so re-authenticating or
/// changing admin oversight permissions cleanly restarts the WebSocket subscription.
#[derive(Clone)]
struct RealtimeWatcher {
    api: ApiClient,
    epoch: u64,
    subscribe_security: bool,
    page_tx_slot: std::sync::Arc<std::sync::Mutex<Option<corevia_api::RealtimePageSender>>>,
}

impl Hash for RealtimeWatcher {
    fn hash<H: Hasher>(&self, state: &mut H) {
        TypeId::of::<Self>().hash(state);
        self.epoch.hash(state);
        self.subscribe_security.hash(state);
    }
}

/// Connects to `ApiClient::subscribe_realtime`, stores the presence-page sender handle,
/// and forwards incoming WebSocket events as `Message::WsRealtime`.
fn watch_realtime(watcher: &RealtimeWatcher) -> impl Stream<Item = Message> + use<> {
    let api = watcher.api.clone();
    let subscribe_security = watcher.subscribe_security;
    let page_tx_slot = watcher.page_tx_slot.clone();

    stream::channel(64, move |mut output: mpsc::Sender<Message>| async move {
        let (page_tx, mut sub) = api.subscribe_realtime(subscribe_security);
        if let Ok(mut guard) = page_tx_slot.lock() {
            *guard = Some(page_tx);
        }
        while let Some(ev) = sub.recv().await {
            if output.send(Message::WsRealtime(ev)).await.is_err() {
                break;
            }
        }
    })
}

impl App {
    /// Initializes saved theme/language settings, constructs `ApiClient`, and opens the splash window.
    fn new() -> (Self, Task<Message>) {
        let theme_mode = theme::load_saved_mode();
        i18n::set(i18n::load_saved());
        let system_light = native_window::detect_system_light_theme();
        theme::set_light(theme::resolve_light(theme_mode, system_light));

        let app_settings = corevia_core::settings::AppSettings::load_or_create();
        let api = ApiClient::new(app_settings.resolved_server_url())
            .expect("failed to create HTTP client");
        let (splash_id, open_splash) = window::open(splash_window_settings());

        let mut shell = Shell::new();
        shell.notifications.dnd_enabled = app_settings.dnd_enabled;
        let ui_scale = app_settings.ui_scale.clamp(0.85, 1.25);

        let mut setup = Setup::new();
        let preview_setup = std::env::args().any(|a| a == "--preview-setup")
            || std::env::var("COREVIA_PREVIEW_SETUP").as_deref() == Ok("1");
        let preview_updates = std::env::args().any(|a| a == "--preview-updates")
            || std::env::var("COREVIA_PREVIEW_UPDATES").as_deref() == Ok("1");
        let init_now = Instant::now();
        setup.server_url_input = app_settings.resolved_server_url();
        if preview_setup {
            setup.open_preview(app_settings.resolved_server_url(), init_now);
        }
        let mut settings = Settings::new(theme_mode);
        if preview_updates {
            settings.preview_updates = true;
            settings.active_tab = settings::SettingsTab::Updates;
            settings.set_update_state(
                settings::UpdateState::Available(settings::mock_update_info()),
                Instant::now(),
            );
            settings.update_state_since = init_now;
            settings.toggle_panel(init_now);
        }

        let app = Self {
            api,
            splash_window: Some(splash_id),
            splash_prepared: false,
            splash_revealed: false,
            splash_frames: 0,
            splash: Splash::new(),
            main_window: None,
            main_hwnd: None,
            main_focused: true,
            main_minimized: false,
            main_prepared: false,
            main_revealed: false,
            main_frames: 0,
            maximized: true,
            login: Login::new(),
            setup,
            settings,
            authenticated: false,
            ws_session_epoch: 0,
            ws_had_disconnect: false,
            ws_page_tx: std::sync::Arc::new(std::sync::Mutex::new(None)),
            auth_progress: Animation::new(false)
                .easing(Easing::EaseInOutCubic)
                .duration(Duration::from_millis(560)),
            theme_anim: Animation::new(theme::is_light())
                .easing(Easing::EaseInOutCubic)
                .duration(Duration::from_millis(280)),
            season_prev: corevia_core::season::active_season(),
            season_anim: Animation::new(true)
                .easing(Easing::EaseInOutCubic)
                .duration(Duration::from_millis(420)),
            focus_login_pending: false,
            ai_stream_handle: None,
            now: Instant::now(),
            started_at: Instant::now(),
            shell,
            shortcuts_open: false,
            screen_locked: false,
            lock_password: String::new(),
            lock_error: String::new(),
            lock_busy: false,
            clipboard_secret_seq: 0,
            ui_scale,
            celebrate_since: None,
            last_activity: Instant::now(),
        };

        let bio_probe = Task::perform(
            async {
                let (tx, rx) = iced::futures::channel::oneshot::channel();
                std::thread::spawn(move || {
                    let _ = tx.send(corevia_core::biometrics::is_available());
                });
                rx.await.unwrap_or(false)
            },
            Message::BiometricAvailable,
        );

        (app, Task::batch([open_splash.map(Message::SplashOpened), bio_probe]))
    }

    /// Returns the window title displayed by the OS taskbar and switcher.
    fn title(&self, _window: window::Id) -> String {
        "Corevia".to_string()
    }

    fn scale_factor(&self, window: window::Id) -> f32 {
        if self.splash_window == Some(window) {
            1.0
        } else {
            self.ui_scale.clamp(0.85, 1.25)
        }
    }

    /// Keeps the Windows 11 taskbar unread indicator synchronized with unread notifications and chats.
    fn sync_taskbar_badge(&self) {
        let total_unread = if self.authenticated {
            self.shell.notifications.unread_count + self.shell.chats.total_unread()
        } else {
            0
        };
        native_platform::set_unread_badge(self.main_hwnd, total_unread);
    }

    /// Uncloaks and focuses the splash window once initial GPU frames have been drawn.
    fn reveal_splash(&mut self, now: Instant) -> Task<Message> {
        if self.splash_revealed {
            return Task::none();
        }

        let Some(id) = self.splash_window else {
            return Task::none();
        };

        self.splash_revealed = true;
        self.splash.start(now);

        let verify_task = Task::perform(
            async {
                let (tx, rx) = iced::futures::channel::oneshot::channel();
                std::thread::spawn(move || {
                    let ok = std::thread::scope(|s| {
                        let t_i18n = s.spawn(i18n::verify_libraries);
                        let t_theme = s.spawn(corevia_core::theme_palette::verify_libraries);
                        let t_assets = s.spawn(corevia_core::assets::verify_libraries);
                        t_i18n.join().unwrap_or(false)
                            && t_theme.join().unwrap_or(false)
                            && t_assets.join().unwrap_or(false)
                    });
                    if ok {
                        let _ = crate::components::title_bar::current_logo();
                    }
                    let _ = tx.send(ok);
                });
                rx.await.unwrap_or(false)
            },
            Message::SplashLibrariesVerified,
        );

        let reveal_win = window::run(id, |handle| native_window::reveal(handle))
            .then(move |_| window::gain_focus(id));
        Task::batch([reveal_win, verify_task])
    }

    /// Reveals the preloaded main window, begins splash fade-out, and checks first-run setup status.
    fn finish_splash(&mut self, now: Instant) -> Task<Message> {
        if self.main_revealed {
            return Task::none();
        }

        let Some(main_id) = self.main_window else {
            return Task::none();
        };

        self.main_revealed = true;
        self.login.start(now);
        self.splash.begin_fade_out(now);

        #[cfg(windows)]
        let reveal_main = window::run(main_id, |handle| native_window::reveal(handle)).discard();
        #[cfg(not(windows))]
        let reveal_main = window::set_mode(main_id, window::Mode::Windowed)
            .chain(window::maximize(main_id, true));

        let api_upd = self.api.clone();
        let auto_update_check = Task::perform(
            async move {
                api_upd
                    .check_for_update_result(env!("CARGO_PKG_VERSION"))
                    .await
                    .map(|opt| opt.map(Box::new))
            },
            |res| Message::SettingsUpdatesChecked(res, true),
        );

        Task::batch([reveal_main, self.check_setup_status_task(), auto_update_check])
    }

    fn load_oversight_sessions_task(&mut self) -> Task<Message> {
        if !self.authenticated || !self.shell.session.can_manage_ai() {
            return Task::none();
        }
        self.shell.ai.oversight_loading = true;
        let api = self.api.clone();
        let flagged_only = self.shell.ai.oversight_flagged_only;
        let search = self.shell.ai.oversight_search.clone();
        Task::perform(
            async move {
                api.ai_admin_list_sessions("", flagged_only, &search)
                    .await
                    .map_err(|e| e.to_string())
            },
            Message::AiOversightSessionsLoaded,
        )
    }

    /// Reloads data for whichever `Page` is currently active (e.g., on WebSocket reconnect or CRM event).
    fn refresh_active_page_task(&mut self, now: Instant) -> Task<Message> {
        if !self.authenticated {
            return Task::none();
        }
        match self.shell.current_page {
            Page::Deals => self.load_orders_page_task(now),
            Page::Payments if self.shell.session.can_view_finance => {
                self.load_debtors_task(None, now)
            }
            Page::Documents => self.load_documents_task(now),
            Page::Clients => self.load_clients_task(now),
            Page::Products => self.load_products_task(now),
            Page::Companies => self.load_companies_task(now),
            Page::Tasks if !self.shell.tasks.loading => self.load_tasks_task(),
            Page::Audit if self.shell.session.can_administer => self.load_audit_task(),
            _ => Task::none(),
        }
    }

    /// Queries the backend setup endpoint to determine whether the initial admin wizard is required.
    fn check_setup_status_task(&mut self) -> Task<Message> {
        if self.setup.checking {
            return Task::none();
        }
        self.setup.checking = true;
        let api = self.api.clone();

        Task::perform(
            async move { api.check_setup_status().await.map_err(|e| e.to_string()) },
            Message::SetupStatusLoaded,
        )
    }

    /// Transitions the application into an authenticated session, clearing login secrets,
    /// incrementing `ws_session_epoch`, and batch-loading initial dashboard, chat, avatar,
    /// notification, and update-check requests.
    fn enter_authenticated_session(&mut self, session: Session, now: Instant) -> Task<Message> {
        self.login.password.clear();
        self.login.set_error("", now);
        self.setup.mark_completed(now);
        self.settings.close_panel(now);
        self.shell.hide_notice(now);
        let is_admin = session.can_administer;
        let can_finance = session.can_view_finance;
        self.shell.enter(session);
        let hints_enabled =
            corevia_core::settings::AppSettings::load_help_hints_for(&self.shell.session.username);
        self.settings.help_hints_enabled = hints_enabled;
        components::controls::set_help_hints_enabled(hints_enabled);
        self.authenticated = true;
        self.ws_session_epoch = self.ws_session_epoch.wrapping_add(1);
        self.auth_progress.go_mut(true, now);

        let api_chats = self.api.clone();
        let chats_task = Task::perform(
            async move { api_chats.chat_list().await.map_err(|e| e.to_string()) },
            Message::ChatListLoaded,
        );

        let api = self.api.clone();
        let avatar_task = Task::perform(
            async move {
                api.get_my_avatar_rgba()
                    .await
                    .map_err(|error| error.to_string())
            },
            Message::ProfileAvatarLoaded,
        );

        let api_upd = self.api.clone();
        let update_task = Task::perform(
            async move { api_upd.check_for_update(env!("CARGO_PKG_VERSION")).await },
            Message::UpdateChecked,
        );

        let api_features = self.api.clone();
        let features_task = Task::perform(
            async move { api_features.get_enabled_features().await },
            Message::FeaturesLoaded,
        );

        let mut tasks = vec![
            avatar_task,
            chats_task,
            update_task,
            features_task,
            self.load_tasks_task(),
            self.load_notifications_task(),
            self.load_orders_page_task(now),
        ];
        if can_finance {
            tasks.push(self.load_debtors_task(None, now));
        }
        if is_admin {
            tasks.push(self.load_users_task());
        }
        Task::batch(tasks)
    }

    fn load_notifications_task(&self) -> Task<Message> {
        let api = self.api.clone();
        let page = self.shell.notifications.page + 1;
        Task::perform(
            async move {
                api.notification_page(false, page, 15)
                    .await
                    .map_err(|e| e.to_string())
            },
            Message::NotificationsLoaded,
        )
    }

    /// Parses a notification or AI deep-link path (e.g. `"/orders"`) and navigates if permitted.
    fn navigate_from_link(&mut self, link: &str, now: Instant) -> Task<Message> {
        let path = link.trim().split('?').next().unwrap_or("");
        let target = match path {
            "/tasks" => Some(Page::Tasks),
            "/orders" | "/deals" => Some(Page::Deals),
            "/payments" => Some(Page::Payments),
            "/clients" => Some(Page::Clients),
            "/companies" => Some(Page::Companies),
            "/products" => Some(Page::Products),
            "/documents" => Some(Page::Documents),
            "/reports" => Some(Page::Reports),
            "/users" => Some(Page::Users),
            "/scheduler" => Some(Page::Scheduler),
            "/profile" => Some(Page::Profile),
            _ => None,
        };

        let Some(page) = target else {
            return Task::none();
        };

        if !self.shell.is_page_visible(page) {
            return Task::none();
        }

        self.shell.navigate(page, now);
        match page {
            Page::Users => self.load_users_task(),
            Page::Tasks => self.load_tasks_task(),
            Page::Reports => {
                let year = self.shell.reports.year;
                self.load_report_task(year, now)
            }
            Page::Scheduler => self.load_scheduler_task(now),
            Page::Documents => self.load_documents_task(now),
            Page::Payments => self.load_debtors_task(None, now),
            Page::Products => self.load_products_task(now),
            Page::Companies => self.load_companies_task(now),
            Page::Clients => self.load_clients_task(now),
            Page::Deals => {
                self.shell.orders.back_to_list(now);
                self.load_orders_page_task(now)
            }
            _ => Task::none(),
        }
    }

    /// Clears all in-memory authenticated domain data, reloads saved login credentials if
    /// Remember Me is enabled, and animates back to the login view.
    fn end_session(&mut self, now: Instant) {
        if let Some(saved) = corevia_core::credentials::load() {
            self.login.username = saved.username;
            self.login.password = saved.password;
            self.login.remember_me = true;
        } else {
            // SAFETY: string is cleared immediately after volatile zeroization.
            corevia_core::security::zeroize_bytes(unsafe { self.login.password.as_bytes_mut() });
            self.login.username.clear();
            self.login.password.clear();
            self.login.remember_me = false;
        }
        self.login.set_error("", now);
        self.shell.logout_busy = false;
        self.shell.profile.clear_sensitive();
        self.shell.users.clear();
        self.shell.tasks.clear();
        self.shell.reports.clear();
        self.shell.scheduler.clear();
        self.shell.documents.clear();
        self.shell.payments.clear();
        self.shell.products.clear();
        self.shell.companies.clear();
        self.shell.clients.clear();
        self.shell.orders.clear();
        self.shell.leads.clear();
        self.shell.quotes.clear();
        self.shell.webhooks.clear();
        self.shell.customization.clear();
        self.shell.drop_hovered = false;
        self.shell.notifications.clear();
        self.authenticated = false;
        self.focus_login_pending = true;
        self.auth_progress.go_mut(false, now);
    }

    fn load_audit_task(&mut self) -> Task<Message> {
        self.shell.audit.loading = true;
        let api = self.api.clone();
        let entity = self.shell.audit.entity_filter.clone();
        let search = self.shell.audit.search_text.clone();
        let page = self.shell.audit.page + 1;
        Task::perform(
            async move {
                let e_opt = (!entity.is_empty()).then_some(entity.as_str());
                let s_opt = (!search.trim().is_empty()).then_some(search.trim());
                api.list_audit_events_page(e_opt, s_opt, page, views::audit::AUDIT_PAGE_SIZE)
                    .await
                    .map_err(|e| e.to_string())
            },
            Message::AuditLoaded,
        )
    }

    fn load_leads_task(&mut self) -> Task<Message> {
        self.shell.leads.loading = true;
        let api = self.api.clone();
        let stage = self.shell.leads.stage_filter;
        let search = self.shell.leads.search.clone();
        let page = self.shell.leads.page + 1;
        Task::perform(
            async move {
                let q_opt = (!search.trim().is_empty()).then_some(search.trim());
                let items = api
                    .list_leads_page(stage, q_opt, page, 12)
                    .await
                    .map_err(|e| e.to_string())?;
                let pipe = api.get_pipeline().await.map_err(|e| e.to_string())?;
                Ok((items, pipe))
            },
            Message::LeadsLoaded,
        )
    }

    fn load_quotes_task(&mut self) -> Task<Message> {
        self.shell.quotes.loading = true;
        let api = self.api.clone();
        let status = self.shell.quotes.status_filter;
        let page = self.shell.quotes.page + 1;
        Task::perform(
            async move {
                api.list_quotes_page(status, None, None, page, 12)
                    .await
                    .map_err(|e| e.to_string())
            },
            Message::QuotesLoaded,
        )
    }

    fn load_webhooks_task(&mut self) -> Task<Message> {
        self.shell.webhooks.loading = true;
        let api = self.api.clone();
        let deliveries_page = self.shell.webhooks.deliveries_page + 1;
        Task::perform(
            async move {
                let keys = api.list_api_keys().await.map_err(|e| e.to_string())?;
                let subs = api.list_webhook_subscriptions().await.map_err(|e| e.to_string())?;
                let deliveries = api
                    .list_webhook_deliveries_page(None, deliveries_page, 15)
                    .await
                    .unwrap_or_default();
                let rabbitmq = api.get_rabbitmq_overview().await.ok();
                let catalog = api.get_webhook_event_catalog().await.ok();
                Ok((keys, subs, deliveries, rabbitmq, catalog))
            },
            Message::WebhooksLoaded,
        )
    }

    fn load_customization_task(&mut self) -> Task<Message> {
        self.shell.customization.loading = true;
        let api = self.api.clone();
        let api_inv = self.api.clone();
        let api_cur = self.api.clone();
        let api_exec = self.api.clone();
        let api_cal = self.api.clone();
        Task::batch([
            Task::perform(
                async move {
                    let tags = api.list_tags().await?;
                    let defs = api.list_custom_field_definitions(None).await?;
                    let trash = api.list_trash().await?;
                    let modules = api.list_module_flags().await.unwrap_or_default();
                    let roles = api.list_rbac_roles().await.unwrap_or_default();
                    let perms = api.list_rbac_permissions().await.unwrap_or_default();
                    let templates = api.list_templates().await.unwrap_or_default();
                    let auto_rules = api.list_automation_rules().await.unwrap_or_default();
                    let oidc = api.list_admin_oidc_providers().await.unwrap_or_default();
                    let rag = api.get_rag_status().await.ok();
                    Ok((tags, defs, trash, modules, roles, perms, templates, auto_rules, oidc, rag))
                },
                Message::CustomLoaded,
            ),
            Task::perform(
                async move { api_inv.list_inventory_summary().await },
                Message::CustomInventoryLoaded,
            ),
            Task::perform(
                async move {
                    let settings = api_cur.get_currency_settings().await?;
                    let rates = api_cur.list_exchange_rates().await.unwrap_or_default();
                    Ok((settings, rates))
                },
                Message::CustomCurrencyLoaded,
            ),
            Task::perform(
                async move { api_exec.list_automation_executions().await },
                Message::CustomAutoExecutionsLoaded,
            ),
            Task::perform(
                async move { api_cal.list_calendar_deadlines().await },
                Message::CustomDeadlinesLoaded,
            ),
        ])
    }

    fn load_users_task(&mut self) -> Task<Message> {
        self.shell.users.loading = true;
        let api = self.api.clone();
        let q = self.shell.users.search_text.clone();
        let field = match self.shell.users.search_field {
            UserSearchField::All => "all",
            UserSearchField::Username => "username",
            UserSearchField::Name => "name",
            UserSearchField::Role => "role",
        };
        let page = self.shell.users.page + 1;

        let api_roles = self.api.clone();
        Task::batch([
            Task::perform(
                async move {
                    api.users_page(Some(&q), Some(field), page, 18)
                        .await
                        .map_err(|e| e.to_string())
                },
                Message::UsersLoaded,
            ),
            Task::perform(
                async move { api_roles.list_rbac_roles().await },
                Message::UsersCustomRolesLoaded,
            ),
        ])
    }

    fn load_tasks_task(&mut self) -> Task<Message> {
        self.shell.tasks.loading = true;
        let api = self.api.clone();

        Task::perform(
            async move { api.my_tasks_board().await.map_err(|e| e.to_string()) },
            Message::TasksLoaded,
        )
    }

    fn load_people_task(&self) -> Task<Message> {
        let api = self.api.clone();

        Task::perform(
            async move { api.task_people().await.map_err(|e| e.to_string()) },
            Message::TaskPeopleLoaded,
        )
    }

    fn load_orders_task(&self) -> Task<Message> {
        let api = self.api.clone();

        Task::perform(
            async move { api.task_orders().await.map_err(|e| e.to_string()) },
            Message::TaskOrdersLoaded,
        )
    }

    fn load_comments_task(&self, task_id: String) -> Task<Message> {
        let api = self.api.clone();
        let id = task_id.clone();

        Task::perform(
            async move {
                let res = api
                    .load_task_comments(&id)
                    .await
                    .map_err(|e| e.to_string());
                (task_id, res)
            },
            |(id, res)| Message::TaskCommentsLoaded(id, res),
        )
    }

    fn load_report_task(&mut self, year: i32, now: Instant) -> Task<Message> {
        self.shell.reports.begin_load(now);
        let api = self.api.clone();

        Task::perform(
            async move {
                let res = api
                    .load_annual_report(year)
                    .await
                    .map_err(|e| e.to_string());
                (year, res)
            },
            |(yr, res)| Message::ReportsLoaded(yr, res),
        )
    }

    fn load_scheduler_task(&mut self, now: Instant) -> Task<Message> {
        if self.shell.scheduler.loading {
            return Task::none();
        }
        self.shell.scheduler.begin_load(now);
        let api = self.api.clone();

        let settings_task = Task::perform(
            async move { api.get_task_settings().await.map_err(|e| e.to_string()) },
            Message::SchedulerLoaded,
        );
        let backups_task = self.load_scheduler_backups_task();
        Task::batch([settings_task, backups_task])
    }

    fn load_scheduler_backups_task(&mut self) -> Task<Message> {
        if self.shell.scheduler.backups_loading {
            return Task::none();
        }
        self.shell.scheduler.backups_loading = true;
        let api = self.api.clone();
        Task::perform(
            async move { api.list_backups().await.map_err(|e| e.to_string()) },
            Message::SchedulerBackupsLoaded,
        )
    }

    fn load_documents_task(&mut self, now: Instant) -> Task<Message> {
        self.shell.documents.begin_load(now);
        let api = self.api.clone();
        let search = self.shell.documents.search_text.clone();
        let category = self.shell.documents.filter.api_key();
        let page = self.shell.documents.page + 1;

        Task::perform(
            async move {
                let s_opt = (!search.trim().is_empty()).then_some(search.trim());
                api.documents_page(s_opt, Some(category), None, page, 12)
                    .await
                    .map_err(|e| e.to_string())
            },
            Message::DocumentsLoaded,
        )
    }

    fn load_debtors_task(
        &mut self,
        refresh_invoice_id: Option<String>,
        now: Instant,
    ) -> Task<Message> {
        if self.shell.payments.loading && refresh_invoice_id.is_none() {
            return Task::none();
        }
        self.shell.payments.begin_load(now);
        let api = self.api.clone();
        let status = match self.shell.payments.filter {
            DebtorStatusFilter::All => None,
            DebtorStatusFilter::Overdue => Some("OVERDUE"),
            DebtorStatusFilter::Partial => Some("PARTIALLY_PAID"),
            DebtorStatusFilter::Unpaid => Some("UNPAID"),
        };
        let q = self.shell.payments.search_text.clone();
        let field = match self.shell.payments.search_field {
            PaymentSearchField::All => "all",
            PaymentSearchField::Invoice => "invoice",
            PaymentSearchField::Client => "client",
        };
        let page = self.shell.payments.page + 1;

        Task::perform(
            async move {
                let res = api
                    .debtors_page(status, Some(&q), Some(field), page, 18)
                    .await
                    .map_err(|e| e.to_string());
                (refresh_invoice_id, res)
            },
            |(inv_id, res)| Message::PaymentsLoaded(inv_id, res),
        )
    }

    fn load_invoice_extras_task(&mut self, debtor: &DebtorEntry) -> Task<Message> {
        self.shell.payments.history_loading = true;
        self.shell.payments.history_error.clear();

        let invoice_id = debtor.invoice_id.clone();
        let api = self.api.clone();
        let inv_for_hist = invoice_id.clone();
        let history_task = Task::perform(
            async move {
                let res = api
                    .payments_for_invoice(&inv_for_hist)
                    .await
                    .map_err(|e| e.to_string());
                (inv_for_hist, res)
            },
            |(id, res)| Message::PaymentHistoryLoaded(id, res),
        );

        let mut tasks = vec![history_task];

        if self.shell.session.can_view_finance && !debtor.client_id.is_empty() {
            let api = self.api.clone();
            let client_id = debtor.client_id.clone();
            let currency = debtor.currency.clone();
            let inv_for_adv = invoice_id;
            tasks.push(Task::perform(
                async move {
                    let res = api
                        .client_advance(&client_id, &currency)
                        .await
                        .map_err(|e| e.to_string());
                    (inv_for_adv, res)
                },
                |(id, res)| Message::PaymentAdvanceLoaded(id, res),
            ));
        }

        Task::batch(tasks)
    }

    fn load_products_task(&mut self, now: Instant) -> Task<Message> {
        self.shell.products.begin_load(now);
        let api = self.api.clone();
        let search = self.shell.products.search_text.clone();
        let field = self.shell.products.search_field.api_key();
        let sort = self.shell.products.sort.api_key();
        let page = self.shell.products.page + 1;

        Task::perform(
            async move {
                let s_opt = (!search.trim().is_empty()).then_some(search.trim());
                api.products_page(s_opt, Some(field), Some(sort), page)
                    .await
                    .map_err(|e| e.to_string())
            },
            Message::ProductsLoaded,
        )
    }

    fn load_companies_task(&mut self, now: Instant) -> Task<Message> {
        self.shell.companies.begin_load(now);
        let api = self.api.clone();
        let search = self.shell.companies.search_text.clone();
        let field = self.shell.companies.search_field.api_key();
        let sort = self.shell.companies.sort.api_key();
        let page = self.shell.companies.page + 1;

        Task::perform(
            async move {
                let s_opt = (!search.trim().is_empty()).then_some(search.trim());
                api.companies_page(s_opt, Some(field), Some(sort), page)
                    .await
                    .map_err(|e| e.to_string())
            },
            Message::CompaniesLoaded,
        )
    }

    fn load_clients_task(&mut self, now: Instant) -> Task<Message> {
        self.shell.clients.begin_load(now);
        let api = self.api.clone();
        let search = self.shell.clients.search_text.clone();
        let field = self.shell.clients.search_field.api_key();
        let sort = self.shell.clients.sort.api_key();
        let page = self.shell.clients.page + 1;

        Task::perform(
            async move {
                let s_opt = (!search.trim().is_empty()).then_some(search.trim());
                api.clients_page(s_opt, Some(field), Some(sort), page)
                    .await
                    .map_err(|e| e.to_string())
            },
            Message::ClientsLoaded,
        )
    }

    fn load_client_agreements_task(&self, client_id: String) -> Task<Message> {
        let api = self.api.clone();
        let id = client_id.clone();

        Task::perform(
            async move {
                let res = api
                    .client_agreements(&id)
                    .await
                    .map_err(|e| e.to_string());
                (client_id, res)
            },
            |(id, res)| Message::ClientAgreementsLoaded(id, res),
        )
    }

    fn load_client_details_tasks(&self, client_id: String) -> Task<Message> {
        let api_bundle = self.api.clone();
        let id_bundle = client_id.clone();
        let bundle_task = Task::perform(
            async move {
                let res = api_bundle
                    .client_details_bundle(&id_bundle)
                    .await
                    .map_err(|e| e.to_string());
                (id_bundle, res)
            },
            |(id, res)| Message::ClientDetailsBundleLoaded(id, res),
        );

        let api_flex = self.api.clone();
        let id_flex = client_id;
        let flex_task = Task::perform(
            async move {
                let res = match id_flex.parse::<i64>() {
                    Ok(cid) => {
                        let all_tags = api_flex.list_tags().await.unwrap_or_default();
                        let assigned = api_flex
                            .list_entity_tags("CLIENT", cid)
                            .await
                            .unwrap_or_default();
                        let values = api_flex
                            .list_custom_field_values("CLIENT", cid)
                            .await
                            .unwrap_or_default();
                        let revisions = api_flex
                            .list_client_revisions(cid)
                            .await
                            .unwrap_or_default();
                        let attachments = api_flex
                            .list_attachments("CLIENT", cid)
                            .await
                            .unwrap_or_default();
                        Ok((all_tags, assigned, values, revisions, attachments))
                    }
                    Err(_) => Err(crate::i18n::t("clients.invalid_client_id").to_string()),
                };
                (id_flex, res)
            },
            |(id, res)| Message::ClientFlexibilityLoaded(id, res),
        );

        Task::batch([bundle_task, flex_task])
    }

    fn load_orders_page_task(&mut self, now: Instant) -> Task<Message> {
        self.shell.orders.begin_load(now);
        let api_orders = self.api.clone();
        let search = self.shell.orders.search_text.clone();
        let field = self.shell.orders.search_field.api_key();
        let sort = self.shell.orders.sort.api_key();
        let status = self.shell.orders.status_filter.api_key();
        let page = self.shell.orders.page + 1;
        let orders_task = Task::perform(
            async move {
                let s_opt = (!search.trim().is_empty()).then_some(search.trim());
                api_orders
                    .orders_page(s_opt, Some(field), Some(sort), Some(status), page)
                    .await
                    .map_err(|e| e.to_string())
            },
            Message::OrdersLoaded,
        );

        let api_products = self.api.clone();
        let products_task = if self.shell.orders.products.is_empty() {
            Task::perform(
                async move { api_products.products().await.map_err(|e| e.to_string()) },
                Message::OrdersProductsLoaded,
            )
        } else {
            Task::none()
        };

        Task::batch([orders_task, products_task])
    }

    fn load_create_order_refs_task(&self) -> Task<Message> {
        let api = self.api.clone();
        Task::perform(
            async move { api.create_order_refs().await.map_err(|e| e.to_string()) },
            Message::OrderCreateRefsLoaded,
        )
    }

    fn sync_current_user_name(&mut self, users: &[User]) {
        if let Some(name) =
            find_user_display_name(users, &self.shell.session.id, &self.shell.session.username)
        {
            self.shell.session.display_name = name;
        }
    }

    /// Starts the smooth theme blend animation toward `light` and updates OS window chrome/icons.
    fn apply_theme(&mut self, light: bool, now: Instant) -> Task<Message> {
        self.theme_anim.go_mut(light, now);
        theme::set_blend(self.theme_anim.interpolate(0.0, 1.0, now));

        let mut tasks = Vec::new();
        for id in [self.main_window, self.splash_window].into_iter().flatten() {
            tasks.push(
                window::run(id, move |handle| {
                    native_window::apply_window_theme(handle, light);
                })
                .discard(),
            );
            if let Some(icon) = app_icon_for(light) {
                tasks.push(window::set_icon(id, icon));
            }
        }
        Task::batch(tasks)
    }

    /// Displays a transient or persistent top-level banner notice inside the shell.
    fn show_notice(
        &mut self,
        text: impl Into<String>,
        kind: NoticeKind,
        auto_hide: Option<Duration>,
        now: Instant,
    ) -> Task<Message> {
        self.shell.show_notice(text, kind, auto_hide, now);
        Task::none()
    }

    fn start_live(
        &mut self,
        key: &str,
        title_key: &'static str,
        detail: impl Into<String>,
        now: Instant,
    ) {
        self.shell
            .notifications
            .start_live_toast(key, i18n::t(title_key), detail, now);
    }

    fn finish_live_ok(&mut self, key: &str, detail: impl Into<String>, now: Instant) {
        self.shell.notifications.finish_live_toast(
            key,
            i18n::t("common.ready"),
            detail,
            ToastTone::Success,
            Duration::from_secs(4),
            now,
        );
    }

    fn finish_live_err(&mut self, key: &str, detail: impl Into<String>, now: Instant) {
        self.shell.notifications.finish_live_toast(
            key,
            i18n::t("notifications.error"),
            detail,
            ToastTone::Error,
            Duration::from_secs(6),
            now,
        );
    }

    /// Central Elm-architecture message dispatcher handling window lifecycle, input,
    /// async API responses, realtime events, and navigation.
    fn update(&mut self, message: Message) -> Task<Message> {
        let now = match &message {
            Message::Tick(frame_now) => (*frame_now).max(self.now),
            _ => Instant::now().max(self.now),
        };
        self.now = now;

        if matches!(
            &message,
            Message::PaymentsFilterSelected(_)
                | Message::OrdersStatusSelected(_)
                | Message::QuoteFilterStatus(_)
                | Message::LeadFilterStage(_)
                | Message::UsersPageSelected(_)
                | Message::DocumentsPageSelected(_)
                | Message::PaymentsPageSelected(_)
                | Message::ProductsPageSelected(_)
                | Message::CompaniesPageSelected(_)
                | Message::ClientsPageSelected(_)
                | Message::OrdersPageSelected(_)
                | Message::AuditPageSelected(_)
                | Message::LeadsPageSelected(_)
                | Message::QuotesPageSelected(_)
        ) {
            self.shell.reset_current_page_scroll(now);
        } else if matches!(
            &message,
            Message::UsersSearchChanged(_)
                | Message::TasksSearchChanged(_)
                | Message::DocumentsSearchChanged(_)
                | Message::PaymentsSearchChanged(_)
                | Message::ProductsSearchChanged(_)
                | Message::CompaniesSearchChanged(_)
                | Message::ClientsSearchChanged(_)
                | Message::OrdersSearchChanged(_)
                | Message::AuditSearchChanged(_)
                | Message::LeadSearchChanged(_)
                | Message::UsersLoaded(_)
                | Message::TasksLoaded(_)
                | Message::DocumentsLoaded(_)
                | Message::PaymentsLoaded(_, _)
                | Message::ProductsLoaded(_)
                | Message::CompaniesLoaded(_)
                | Message::ClientsLoaded(_)
                | Message::OrdersLoaded(_)
                | Message::AuditLoaded(_)
                | Message::LeadsLoaded(_)
        ) {
            self.shell.arm_search_scroll_check();
        }

        match message {
            Message::SplashOpened(id) => {
                self.splash_window = Some(id);
                self.splash_prepared = true;

                #[cfg(windows)]
                {
                    return window::run(id, |handle| native_window::prepare_splash(handle))
                        .then(move |_| window::set_mode(id, window::Mode::Windowed));
                }
                #[cfg(not(windows))]
                {
                    return window::run(id, |handle| native_window::prepare_splash(handle))
                        .discard();
                }
            }
            Message::RevealSplash => return self.reveal_splash(now),
            Message::DragSplash => {
                if let Some(id) = self.splash_window {
                    return window::drag(id);
                }
            }
            Message::SplashLibrariesVerified(ok) => {
                self.splash.on_libraries_verified(ok);
                if ok {
                    return Task::perform(
                        async {
                            let (tx, rx) = iced::futures::channel::oneshot::channel();
                            std::thread::spawn(move || {
                                corevia_core::assets::preload_keys(&[
                                    "icon_dark_png",
                                    "icon_light_png",
                                    "notification_mp3",
                                    "chat_message_mp3",
                                    "season_christmas_png",
                                    "season_new_year_png",
                                    "season_winter_png",
                                    "season_valentine_png",
                                    "season_spring_png",
                                    "season_summer_png",
                                    "season_autumn_png",
                                    "season_halloween_png",
                                ]);
                                let _ = crate::components::title_bar::current_logo();
                                let _ = tx.send(());
                            });
                            let _ = rx.await;
                        },
                        |_| Message::SplashResourcesLoaded,
                    );
                }
            }
            Message::SplashResourcesLoaded => {
                self.splash.on_resources_loaded();
            }
            Message::MainOpened(id) => {
                self.main_window = Some(id);
                self.main_prepared = true;

                #[cfg(windows)]
                {
                    return Task::batch([
                        window::run(id, |handle| {
                            native_window::prepare(handle);
                            native_window::raw_hwnd(handle)
                        })
                        .map(Message::MainHwndReady),
                        window::set_mode(id, window::Mode::Windowed),
                    ]);
                }
                #[cfg(not(windows))]
                {
                    return window::run(id, |handle| {
                        native_window::prepare(handle);
                        native_window::raw_hwnd(handle)
                    })
                    .map(Message::MainHwndReady);
                }
            }
            Message::MainHwndReady(hwnd) => {
                self.main_hwnd = hwnd;
                self.sync_taskbar_badge();
            }
            Message::MainFocused(focused) => {
                self.main_focused = focused;
                if focused {
                    self.main_minimized = false;
                }
            }
            Message::RevealMain => {
                if self.main_window.is_some() && !self.main_revealed {
                    self.main_prepared = true;
                    self.main_frames = 2;
                    self.splash.on_main_preloaded();

                    if self.splash.is_complete() {
                        return self.finish_splash(now);
                    }
                }
            }
            Message::CloseRequested(id) => {
                if self.splash_window == Some(id) || self.main_window == Some(id) {
                    return window::close(id);
                }
            }
            Message::WindowClosed(id) => {
                if self.splash_window == Some(id) {
                    self.splash_window = None;

                    if self.main_window.is_none() {
                        logging::info("app", "Splash closed without main window, exiting");
                        logging::flush();
                        return iced::exit();
                    }
                } else if self.main_window == Some(id) {
                    native_tray::cleanup();
                    desktop_notify::cleanup_desktop_notification(self.main_hwnd);
                    self.main_window = None;
                    logging::info("app", "Main window closed, shutting down");
                    logging::flush();
                    return iced::exit();
                }
            }
            Message::Tick(_) => {
                theme::set_blend(self.theme_anim.interpolate(0.0, 1.0, now));
                theme::set_season_transition(
                    self.season_prev,
                    corevia_core::season::active_season(),
                    self.season_anim.interpolate(0.0, 1.0, now),
                );
                self.shell.tick(now);
                self.shell.notifications.tick(now);
                self.splash.tick(now);
                self.sync_taskbar_badge();

                if self.splash_window.is_some() && !self.splash_revealed {
                    if self.splash_prepared {
                        self.splash_frames = self.splash_frames.saturating_add(1);

                        if self.splash_frames >= 1 {
                            return self.reveal_splash(now);
                        }
                    }

                    return Task::none();
                }

                let mut tasks = Vec::new();

                if self.splash_revealed
                    && self.main_window.is_none()
                    && self.splash.should_preload_main()
                {
                    let (main_id, open_main) = window::open(main_window_settings());
                    self.main_window = Some(main_id);
                    tasks.push(open_main.map(Message::MainOpened));
                }

                if self.main_prepared && !self.main_revealed {
                    self.main_frames = self.main_frames.saturating_add(1);
                    if self.main_frames >= 2 {
                        self.splash.on_main_preloaded();
                    }
                }

                if self.splash.is_complete()
                    && self.main_prepared
                    && self.main_frames >= 2
                    && !self.main_revealed
                {
                    tasks.push(self.finish_splash(now));
                }

                if self.splash.is_fading_out()
                    && let Some(splash_id) = self.splash_window
                {
                    if self.splash.is_fade_out_done(now) {
                        tasks.push(window::close(splash_id));
                        if let Some(main_id) = self.main_window {
                            tasks.push(window::gain_focus(main_id));
                        }
                        tasks.push(operation::focus(login::USERNAME_ID));
                    } else {
                        let opacity = self.splash.fade_out_opacity(now);
                        tasks.push(
                            window::run(splash_id, move |handle| {
                                native_window::set_window_opacity(handle, opacity);
                            })
                            .discard(),
                        );
                    }
                }

                if self.focus_login_pending
                    && !self.authenticated
                    && self.auth_progress.interpolate(0.0, 1.0, now) < 0.50
                {
                    self.focus_login_pending = false;
                    tasks.push(operation::focus(login::USERNAME_ID));
                }

                if let Some(reset_page) = self.shell.poll_search_scroll_check(now) {
                    tasks.push(operation::snap_to(
                        reset_page.scroll_id(),
                        scrollable::RelativeOffset { x: 0.0, y: 0.0 },
                    ));
                }

                if let Some(step) = self.shell.tick_scroll_glide(now) {
                    match step {
                        shell::ScrollStep::Absolute(glide_page, glide_y) => {
                            tasks.push(operation::scroll_to(
                                glide_page.scroll_id(),
                                scrollable::AbsoluteOffset { x: 0.0, y: glide_y },
                            ));
                        }
                        shell::ScrollStep::Relative(glide_page, rel_y) => {
                            tasks.push(operation::snap_to(
                                glide_page.scroll_id(),
                                scrollable::RelativeOffset { x: 0.0, y: rel_y },
                            ));
                        }
                    }
                }

                return Task::batch(tasks);
            }
            Message::Resized(id, size) => {
                if self.main_window == Some(id) {
                    self.main_minimized = size.width <= 1.0 || size.height <= 1.0;
                    return window::is_maximized(id).map(Message::Maximized);
                }
            }
            Message::Maximized(value) => self.maximized = value,
            Message::ExportDiagnostics => {
                match corevia_core::logging::export_diagnostic_report(env!("CARGO_PKG_VERSION")) {
                    Ok(path) => {
                        let msg = i18n::tf(
                            "settings.diagnostics_saved",
                            &[&path.display().to_string()],
                        );
                        self.shell.show_notice(
                            msg,
                            shell::NoticeKind::Success,
                            Some(Duration::from_secs(5)),
                            now,
                        );
                    }
                    Err(err) => {
                        self.shell.show_notice(
                            err.to_string(),
                            shell::NoticeKind::Error,
                            Some(Duration::from_secs(5)),
                            now,
                        );
                    }
                }
            }
            Message::DragWindow => {
                if let Some(id) = self.main_window {
                    return window::drag(id);
                }
            }
            Message::Minimize => {
                if let Some(id) = self.main_window {
                    self.main_minimized = true;
                    native_platform::trim_working_set();
                    return window::minimize(id, true);
                }
            }
            Message::ToggleMaximize => {
                if let Some(id) = self.main_window {
                    return window::toggle_maximize(id);
                }
            }
            Message::Close => {
                if let Some(id) = self.main_window {
                    return window::close(id);
                }
                return iced::exit();
            }
            Message::UsernameChanged(value) => {
                self.login.username = value;
                self.login.password_focused = false;
                self.login.sync_mascot(now);
            }
            Message::PasswordChanged(value) => {
                self.login.password = value;
                self.login.password_focused = true;
                self.login.sync_mascot(now);
            }
            Message::LoginTotpChanged(value) => {
                self.login.totp_code = value;
                self.login.set_error("", now);
            }
            Message::LoginPasswordFocus(focused) => {
                if self.login.password_focused != focused {
                    self.login.password_focused = focused;
                    self.login.sync_mascot(now);
                }
            }
            Message::TogglePassword => {
                self.login.show_password = !self.login.show_password;
                self.login.password_focused = true;
                self.login.sync_mascot(now);
                return operation::focus(login::PASSWORD_ID);
            }
            Message::ToggleRememberMe => {
                self.login.remember_me = !self.login.remember_me;
                if !self.login.remember_me {
                    corevia_core::credentials::clear();
                }
            }
            Message::EyeHover(value) => self.login.eye_hover = value,
            Message::Tab(back) => {
                if !self.main_revealed {
                    return Task::none();
                }

                if self.authenticated
                    && !matches!(
                        self.shell.current_page,
                        Page::Profile
                            | Page::Users
                            | Page::Tasks
                            | Page::Scheduler
                            | Page::Documents
                            | Page::Payments
                            | Page::Products
                            | Page::Companies
                            | Page::Clients
                            | Page::Deals
                    )
                {
                    return Task::none();
                }

                let focus_task = if back {
                    operation::focus_previous()
                } else {
                    operation::focus_next()
                };
                if !self.authenticated {
                    return focus_task.chain(
                        operation::is_focused(login::PASSWORD_ID).map(Message::LoginPasswordFocus),
                    );
                }
                return focus_task;
            }
            Message::Escape => {
                if self.shortcuts_open {
                    self.shortcuts_open = false;
                    return Task::none();
                }
                if self.screen_locked {
                    return Task::none();
                }
                if self.settings.handle_escape(now) {
                } else if self.authenticated {
                    if self.shell.palette.handle_escape(now)
                        || self.shell.notifications.handle_escape(now)
                    {
                    } else if self.shell.profile.confirm_delete {
                        self.shell.profile.set_confirm_delete(false, now);
                    } else if self.shell.reports.confirm_open {
                        self.shell.reports.close_confirm(now);
                        self.shell.reports.generating = false;
                    } else if self.shell.reports.year_open {
                        self.shell.reports.year_open = false;
                    } else if !self.shell.users.handle_escape(now)
                        && !self.shell.tasks.handle_escape(now)
                        && !self.shell.payments.handle_escape(now)
                        && !self.shell.products.handle_escape(now)
                        && !self.shell.companies.handle_escape(now)
                        && !self.shell.clients.handle_escape(now)
                        && !self.shell.orders.handle_escape(now)
                        && !self.shell.ai.handle_escape(now)
                        && !self.shell.chats.handle_escape(now)
                        && !self.shell.leads.handle_escape(now)
                        && !self.shell.quotes.handle_escape(now)
                    {
                        self.shell.documents.handle_escape();
                    }
                } else if self.setup.wizard_open
                    && !self.setup.admin_busy
                    && !self.setup.schedule_busy
                {
                    self.setup.exit_wizard_to_notice(now);
                }
            }
            Message::LoginLockTick => self.login.tick_lock(now),
            Message::BiometricAvailable(available) => {
                self.login.biometric_available = available;
            }
            Message::BiometricLogin => {
                if !self.login.biometric_busy && !self.login.busy {
                    self.login.biometric_busy = true;
                    return Task::perform(
                        async move {
                            let (tx, rx) = iced::futures::channel::oneshot::channel();
                            std::thread::spawn(move || {
                                let _ = tx.send(corevia_core::biometrics::verify_user(
                                    "Sign in to Corevia CRM",
                                ));
                            });
                            rx.await
                                .unwrap_or(corevia_core::biometrics::BiometricResult::Unavailable)
                        },
                        Message::BiometricVerified,
                    );
                }
            }
            Message::BiometricVerified(result) => {
                self.login.biometric_busy = false;
                if result == corevia_core::biometrics::BiometricResult::Verified {
                    return self.update(Message::Submit);
                }
            }
            Message::Submit => {
                if self.login.busy || self.authenticated || self.setup.active(now) {
                    return Task::none();
                }

                if self.login.lock_remaining(now).is_some() {
                    return Task::none();
                }

                self.login.set_error("", now);

                if self.login.username.trim().is_empty() || self.login.password.is_empty() {
                    self.login.set_error("app.enter_username_and_password", now);
                    return Task::none();
                }

                self.login.busy = true;

                let api = self.api.clone();
                let username = self.login.username.clone();
                let password = self.login.password.clone();
                let totp = self.login.totp_code.clone();

                return Task::perform(
                    async move {
                        let totp_opt = if totp.trim().is_empty() {
                            None
                        } else {
                            Some(totp.as_str())
                        };
                        api.login_with_mfa(&username, &password, totp_opt)
                            .await
                            .map_err(|error| LoginFailure {
                                retry_after_secs: error
                                    .downcast_ref::<corevia_api::LoginLocked>()
                                    .map(|locked| locked.retry_after_secs.unwrap_or(30)),
                                mfa_required: error.is::<corevia_api::MfaRequired>(),
                                message: error.to_string(),
                            })
                    },
                    Message::LoggedIn,
                );
            }
            Message::LoggedIn(result) => {
                self.login.busy = false;

                match result {
                    Ok(session) => {
                        self.login.clear_lock();
                        self.login.mfa_required = false;
                        self.login.totp_code.clear();
                        if self.login.remember_me {
                            corevia_core::credentials::save(
                                self.login.username.trim(),
                                &self.login.password,
                            );
                        } else {
                            corevia_core::credentials::clear();
                        }

                        return self.enter_authenticated_session(session, now);
                    }
                    Err(failure) => match failure.retry_after_secs {
                        Some(secs) => self.login.lock(secs, now),
                        None => {
                            self.login.clear_lock();
                            if failure.mfa_required {
                                self.login.mfa_required = true;
                            }
                            self.login.set_error(failure.message, now);
                        }
                    },
                }
            }
            Message::NavigateBack => {
                if self.authenticated && let Some(target) = self.shell.navigate_back(now) {
                    self.last_activity = now;
                    if let Ok(guard) = self.ws_page_tx.lock()
                        && let Some(tx) = guard.as_ref()
                    {
                        tx.send_page(target.presence_key());
                    }
                }
            }
            Message::NavigateForward => {
                if self.authenticated && let Some(target) = self.shell.navigate_forward(now) {
                    self.last_activity = now;
                    if let Ok(guard) = self.ws_page_tx.lock()
                        && let Some(tx) = guard.as_ref()
                    {
                        tx.send_page(target.presence_key());
                    }
                }
            }
            Message::Navigate(page) => {
                if self.authenticated {
                    self.last_activity = now;
                    let switching_page = page != self.shell.current_page;
                    let scroll_reset = if switching_page && self.settings.reset_page_on_switch {
                        self.shell.reset_page_state(page);
                        self.shell.arm_search_scroll_check();
                        iced::widget::operation::snap_to(
                            page.scroll_id(),
                            iced::widget::scrollable::RelativeOffset { x: 0.0, y: 0.0 },
                        )
                    } else {
                        Task::none()
                    };
                    self.shell.navigate(page, now);
                    if let Ok(guard) = self.ws_page_tx.lock()
                        && let Some(tx) = guard.as_ref()
                    {
                        tx.send_page(page.presence_key());
                    }

                    let load_task = if page == Page::Profile {
                        self.shell.profile.sessions_loading = true;
                        let api = self.api.clone();
                        let api_mfa = self.api.clone();
                        let api_pk = self.api.clone();
                        Task::batch([
                            Task::perform(
                                async move { api.account_sessions().await.map_err(|e| e.to_string()) },
                                Message::ProfileSessionsLoaded,
                            ),
                            Task::perform(
                                async move { api_mfa.get_mfa_status().await },
                                Message::ProfileMfaStatusLoaded,
                            ),
                            Task::perform(
                                async move { api_pk.list_passkeys().await },
                                Message::ProfilePasskeysLoaded,
                            ),
                        ])
                    } else if page == Page::Users && self.shell.session.can_administer {
                        self.load_users_task()
                    } else if page == Page::Tasks && !self.shell.tasks.loading {
                        self.load_tasks_task()
                    } else if page == Page::Reports && self.shell.session.can_view_finance {
                        let year = self.shell.reports.year;
                        self.load_report_task(year, now)
                    } else if page == Page::Scheduler && self.shell.session.can_administer {
                        self.load_scheduler_task(now)
                    } else if page == Page::Audit && self.shell.session.can_administer {
                        self.load_audit_task()
                    } else if page == Page::Documents {
                        self.load_documents_task(now)
                    } else if page == Page::Payments && self.shell.session.can_view_finance {
                        self.load_debtors_task(None, now)
                    } else if page == Page::Products {
                        self.load_products_task(now)
                    } else if page == Page::Companies {
                        self.load_companies_task(now)
                    } else if page == Page::Clients {
                        self.load_clients_task(now)
                    } else if page == Page::Deals {
                        self.shell.orders.back_to_list(now);
                        self.load_orders_page_task(now)
                    } else if page == Page::Leads {
                        self.shell.leads.restart_anim(now);
                        self.load_leads_task()
                    } else if page == Page::Quotes {
                        self.shell.quotes.restart_anim(now);
                        let mut tasks = vec![self.load_quotes_task()];
                        if self.shell.companies.items.is_empty() {
                            tasks.push(self.load_companies_task(now));
                        }
                        if self.shell.clients.items.is_empty() {
                            tasks.push(self.load_clients_task(now));
                        }
                        if self.shell.products.items.is_empty() {
                            tasks.push(self.load_products_task(now));
                        }
                        Task::batch(tasks)
                    } else if page == Page::Webhooks && self.shell.session.can_administer {
                        self.shell.webhooks.restart_anim(now);
                        self.load_webhooks_task()
                    } else if page == Page::Customization && self.shell.session.can_administer {
                        self.shell.customization.restart_anim(now);
                        self.load_customization_task()
                    } else if page == Page::Chats {
                        let api1 = self.api.clone();
                        let api2 = self.api.clone();
                        self.shell.chats.loading_list = true;
                        let mut tasks = vec![
                            Task::perform(
                                async move { api1.chat_list().await.map_err(|e| e.to_string()) },
                                Message::ChatListLoaded,
                            ),
                            Task::perform(
                                async move { api2.chat_peers().await.map_err(|e| e.to_string()) },
                                Message::ChatPeersLoaded,
                            ),
                        ];
                        if let Some(cid) = self.shell.chats.active_chat_id.clone() {
                            let api3 = self.api.clone();
                            tasks.push(Task::perform(
                                async move {
                                    let _ = api3.chat_mark_read(&cid).await;
                                    Ok(())
                                },
                                Message::ChatMessageDeleted,
                            ));
                        }
                        Task::batch(tasks)
                    } else if page == Page::Assistant {
                        let mut tasks = Vec::new();
                        if !self.shell.ai.status_loaded {
                            let api = self.api.clone();
                            tasks.push(Task::perform(
                                async move { api.ai_status().await.map_err(|e| e.to_string()) },
                                Message::AiStatusLoaded,
                            ));
                        }
                        if !self.shell.ai.sessions_loading {
                            self.shell.ai.sessions_loading = true;
                            let api = self.api.clone();
                            tasks.push(Task::perform(
                                async move {
                                    api.ai_list_sessions().await.map_err(|e| e.to_string())
                                },
                                Message::AiSessionsLoaded,
                            ));
                        }
                        Task::batch(tasks)
                    } else {
                        Task::none()
                    };
                    return Task::batch([scroll_reset, load_task]);
                }
            }
            Message::NavHover(page, hovered) => self.shell.set_nav_hover(page, hovered, now),
            Message::PageScrolled(page, viewport) => {
                self.shell.on_page_scroll(page, viewport, now);
            }
            Message::PageScrollTop => {
                self.shell.start_scroll_top(now);
            }
            Message::DashboardWidgetReorder(dragged, target) => {
                corevia_core::dashboard_layout::reorder_widgets(
                    &mut self.shell.dashboard_order,
                    dragged,
                    target,
                );
            }
            Message::DashboardWidgetCommit => {
                corevia_core::dashboard_layout::save_dashboard_layout(&self.shell.dashboard_order);
            }
            Message::DashboardResetLayout => {
                self.shell.dashboard_order =
                    corevia_core::dashboard_layout::DashboardWidget::DEFAULT_ORDER.to_vec();
                corevia_core::dashboard_layout::save_dashboard_layout(&self.shell.dashboard_order);
            }
            Message::DashboardRefresh => {
                if !self.authenticated {
                    return Task::none();
                }
                let mut tasks = vec![
                    self.load_tasks_task(),
                    self.load_notifications_task(),
                    self.load_orders_page_task(now),
                ];
                if self.shell.session.can_view_finance {
                    tasks.push(self.load_debtors_task(None, now));
                }
                return Task::batch(tasks);
            }
            Message::LogoutRequested => {
                self.settings.close_panel(now);

                if !self.authenticated || self.shell.logout_busy {
                    return Task::none();
                }

                self.shell.logout_busy = true;
                let api = self.api.clone();

                return Task::perform(
                    async move { api.logout().await.map_err(|error| error.to_string()) },
                    Message::LoggedOut,
                );
            }
            Message::LoggedOut(result) => {
                self.shell.logout_busy = false;

                match result {
                    Ok(()) => {
                        self.shell.hide_notice(now);
                        self.end_session(now);
                    }
                    Err(error) => {
                        if self.authenticated {
                            return self.show_notice(
                                format!("{}: {error}", i18n::t("app.failed_to_sign_out")),
                                NoticeKind::Error,
                                Some(Duration::from_secs(6)),
                                now,
                            );
                        }
                    }
                }
            }
            Message::SessionEvent(event) => {
                if !self.authenticated {
                    return Task::none();
                }

                return match event {
                    SessionEvent::Expired => {
                        self.end_session(now);
                        self.show_notice(
                            "app.session_expired_please_sign_in_again",
                            NoticeKind::Warning,
                            None,
                            now,
                        )
                    }
                    SessionEvent::Unreachable => {
                        self.show_notice(
                            "app.server_unreachable_check_your_connection_display",
                            NoticeKind::Error,
                            Some(Duration::from_secs(8)),
                            now,
                        )
                    }
                }
            }
            Message::NotificationsLoaded(result) => {
                if !self.authenticated {
                    return Task::none();
                }
                if let Ok((page_res, total_unread)) = result {
                    self.shell
                        .notifications
                        .apply_page(page_res, total_unread, now);
                    self.sync_taskbar_badge();
                }
            }
            Message::NotificationsPageSelected(page) => {
                self.shell.notifications.page = page;
                if self.authenticated {
                    return self.load_notifications_task();
                }
            }
            Message::PresenceToggle => {
                self.shell.presence_expanded = !self.shell.presence_expanded;
            }
            Message::SidebarToggleGroup(idx) => {
                self.shell.toggle_sidebar_group(idx, now);
            }
            Message::SidebarToggleCollapse => {
                self.shell.toggle_sidebar_collapse(now);
            }
            Message::PresenceLoaded(result) => {
                if let Ok(users) = result {
                    self.shell.online_users = users;
                }
            }
            Message::WsRealtime(event) => {
                if !self.authenticated {
                    return Task::none();
                }
                match event {
                    corevia_core::notifications::WsRealtimeEvent::Connected => {
                        self.shell.ws_connected = true;
                        let was_disconnected = self.ws_had_disconnect;
                        self.ws_had_disconnect = false;

                        let api_pres = self.api.clone();
                        let mut tasks = vec![Task::perform(
                            async move {
                                api_pres
                                    .online_presence()
                                    .await
                                    .map_err(|e| e.to_string())
                            },
                            Message::PresenceLoaded,
                        )];

                        if was_disconnected {
                            tasks.push(self.load_notifications_task());
                            tasks.push(self.refresh_active_page_task(now));
                        }
                        return Task::batch(tasks);
                    }
                    corevia_core::notifications::WsRealtimeEvent::Disconnected => {
                        self.shell.ws_connected = false;
                        self.ws_had_disconnect = true;
                    }
                    corevia_core::notifications::WsRealtimeEvent::Notification(entry) => {
                        let added = self.shell.notifications.upsert_realtime(entry.clone(), now);
                        if !added {
                            return Task::none();
                        }

                        if !self.shell.notifications.dnd_enabled {
                            desktop_notify::play_notification_sound();
                        }

                        let is_active =
                            self.main_focused && native_window::is_window_active(self.main_hwnd);
                        if !is_active && !self.shell.notifications.dnd_enabled {
                            desktop_notify::show_desktop_notification_with_target(
                                self.main_hwnd,
                                &entry.title,
                                &entry.message,
                                native_tray::NotifyTarget::Notifications,
                            );
                        }

                        self.shell.notifications.push_realtime_toast(&entry, now);
                    }
                    corevia_core::notifications::WsRealtimeEvent::NotificationSync(sync) => {
                        self.shell.notifications.apply_sync(&sync, now);
                    }
                    corevia_core::notifications::WsRealtimeEvent::Presence(users) => {
                        self.shell.online_users = users;
                    }
                    corevia_core::notifications::WsRealtimeEvent::CrmEvent(crm) => {
                        let page = self.shell.current_page;
                        let entity = crm.entity.as_str();
                        let should_refresh = match page {
                            Page::Audit => true,
                            Page::Deals => matches!(entity, "ORDER" | "PAYMENT" | "INVOICE" | "PORTAL_COMMENT" | "INVENTORY"),
                            Page::Payments => matches!(entity, "PAYMENT" | "INVOICE" | "ORDER"),
                            Page::Documents => matches!(entity, "INVOICE" | "ORDER" | "DOCUMENT"),
                            Page::Clients => entity == "CLIENT",
                            Page::Tasks => entity == "TASK",
                            Page::Products => matches!(entity, "PRODUCT" | "INVENTORY"),
                            Page::Companies => entity == "COMPANY",
                            Page::Leads => entity == "LEAD",
                            Page::Quotes => entity == "QUOTE",
                            Page::Customization => {
                                matches!(entity, "AUTOMATION" | "INVENTORY" | "CURRENCY" | "PORTAL_COMMENT")
                            }
                            Page::Dashboard => {
                                matches!(entity, "ORDER" | "PAYMENT" | "INVOICE" | "CLIENT" | "TASK" | "LEAD" | "QUOTE")
                            }
                            _ => false,
                        };
                        if should_refresh {
                            return self.refresh_active_page_task(now);
                        }
                    }
                    corevia_core::notifications::WsRealtimeEvent::ChatMessage(msg) => {
                        let is_active_window =
                            self.main_focused && native_window::is_window_active(self.main_hwnd);
                        let viewing_this_chat = is_active_window
                            && self.shell.current_page == Page::Chats
                            && self.shell.chats.active_chat_id.as_deref()
                                == Some(msg.chat_id.as_str());

                        let had_summary = self
                            .shell
                            .chats
                            .apply_incoming_message(msg.clone(), viewing_this_chat);
                        if viewing_this_chat {
                            self.shell.start_scroll_bottom(Page::Chats, false, now);
                        }

                        let mut tasks = Vec::new();
                        if !had_summary {
                            let api = self.api.clone();
                            tasks.push(Task::perform(
                                async move { api.chat_list().await.map_err(|e| e.to_string()) },
                                Message::ChatListLoaded,
                            ));
                        }

                        if !msg.own {
                            if viewing_this_chat {
                                let api = self.api.clone();
                                let cid = msg.chat_id.clone();
                                tasks.push(Task::perform(
                                    async move {
                                        let _ = api.chat_mark_read(&cid).await;
                                        Ok(())
                                    },
                                    Message::ChatMessageDeleted,
                                ));
                            } else {
                                desktop_notify::play_chat_sound();
                                let preview: String = msg.content.chars().take(120).collect();
                                if !is_active_window {
                                    desktop_notify::show_desktop_notification_with_target(
                                        self.main_hwnd,
                                        &format!("{} (@{})", msg.sender_display_name, msg.sender_username),
                                        &preview,
                                        native_tray::NotifyTarget::Chats,
                                    );
                                } else {
                                    tasks.push(self.show_notice(
                                        format!("{}: {}", msg.sender_display_name, preview),
                                        NoticeKind::Success,
                                        Some(Duration::from_secs(6)),
                                        now,
                                    ));
                                }
                            }
                        }

                        if !tasks.is_empty() {
                            return Task::batch(tasks);
                        }
                    }
                    corevia_core::notifications::WsRealtimeEvent::ChatEvent(ev) => {
                        let need_list_reload = matches!(
                            ev.kind.as_str(),
                            "GROUP_CREATED" | "PINNED" | "EDITED"
                        );
                        let need_msgs_reload = matches!(
                            ev.kind.as_str(),
                            "EDITED" | "REACTION" | "PINNED"
                        ) && self.shell.chats.active_chat_id.as_deref()
                            == Some(ev.chat_id.as_str());
                        self.shell.chats.apply_chat_event(&ev);
                        let mut tasks = Vec::new();
                        if need_list_reload {
                            let api = self.api.clone();
                            tasks.push(Task::perform(
                                async move { api.chat_list().await.map_err(|e| e.to_string()) },
                                Message::ChatListLoaded,
                            ));
                        }
                        if need_msgs_reload {
                            let api = self.api.clone();
                            let cid = ev.chat_id.clone();
                            tasks.push(Task::perform(
                                async move {
                                    let res = api.chat_messages(&cid).await.map_err(|e| e.to_string());
                                    (cid, res)
                                },
                                |(id, res)| Message::ChatMessagesLoaded(id, res),
                            ));
                        }
                        if !tasks.is_empty() {
                            return Task::batch(tasks);
                        }
                    }
                    corevia_core::notifications::WsRealtimeEvent::SecurityAlert(alert) => {
                        if self.authenticated && self.shell.session.can_manage_ai() {
                            desktop_notify::play_notification_sound();
                            let flags_str = alert
                                .risk_flags
                                .iter()
                                .map(|f| corevia_core::ai::localize_risk_flag(f))
                                .collect::<Vec<_>>()
                                .join(", ");
                            let notice_text = format!(
                                "{} · @{}: {}", i18n::t("common.ai_oversight"),
                                alert.username,
                                if flags_str.is_empty() {
                                    alert.summary.as_str()
                                } else {
                                    flags_str.as_str()
                                }
                            );
                            let is_active = self.main_focused
                                && native_window::is_window_active(self.main_hwnd);
                            if !is_active {
                                desktop_notify::show_desktop_notification_with_target(
                                    self.main_hwnd,
                                    "app.ai_security_oversight",
                                    &notice_text,
                                    native_tray::NotifyTarget::AiAssistant,
                                );
                            }
                            let mut tasks = vec![self.show_notice(
                                notice_text,
                                NoticeKind::Warning,
                                Some(Duration::from_secs(9)),
                                now,
                            )];
                            if self.shell.ai.oversight_open {
                                tasks.push(self.load_oversight_sessions_task());
                            }
                            return Task::batch(tasks);
                        }
                    }
                }
            }
            Message::NotificationsTogglePanel => {
                if self.authenticated {
                    self.settings.close_panel(now);
                    self.shell.notifications.toggle_panel(now);
                }
            }
            Message::NotificationsClosePanel => {
                self.shell.notifications.close_panel(now);
            }
            Message::SettingsTogglePanel => {
                if !self.authenticated && self.setup.active(now) {
                    return Task::none();
                }
                self.shell.notifications.close_panel(now);
                if !self.authenticated && !self.settings.panel_open {
                    self.settings.tab_opened_at = now;
                    if matches!(
                        self.settings.active_tab,
                        settings::SettingsTab::Ai | settings::SettingsTab::Mail
                    ) {
                        self.settings.active_tab = settings::SettingsTab::Appearance;
                    }
                }
                self.settings.toggle_panel(now);
            }
            Message::SettingsClosePanel => {
                self.settings.close_panel(now);
            }
            Message::SettingsSetTheme(mode) => {
                self.settings.theme_mode = mode;
                theme::save_mode(mode);

                let light = theme::resolve_light(mode, native_window::detect_system_light_theme());
                return self.apply_theme(light, now);
            }
            Message::SettingsSetLanguage(lang) => {
                self.settings.language = lang;
                i18n::set(lang);
                i18n::save(lang);
            }
            Message::SettingsSetHelpHints(enabled) => {
                self.settings.help_hints_enabled = enabled;
                components::controls::set_help_hints_enabled(enabled);
                corevia_core::settings::AppSettings::save_help_hints_for(
                    &self.shell.session.username,
                    enabled,
                );
            }
            Message::SettingsSetResetPageOnSwitch(enabled) => {
                self.settings.reset_page_on_switch = enabled;
                let mut stored = corevia_core::settings::AppSettings::load_or_create();
                stored.reset_page_on_switch = enabled;
                stored.save();
            }
            Message::SettingsSetIdleLock(minutes) => {
                self.settings.idle_lock_minutes = minutes;
                self.last_activity = now;
                let mut stored = corevia_core::settings::AppSettings::load_or_create();
                stored.idle_lock_minutes = minutes;
                stored.save();
            }
            Message::SettingsSetCompactMode(compact) => {
                self.settings.compact_mode = compact;
                theme::set_compact(compact);
                let mut stored = corevia_core::settings::AppSettings::load_or_create();
                stored.compact_mode = compact;
                stored.save();
            }
            Message::SettingsSetSeasonMode(mode) => {
                self.setup.sync_season_picker(
                    matches!(mode, corevia_core::season::SeasonMode::Fixed(_)),
                    now,
                );
                self.settings.season_mode = mode;
                let prev = corevia_core::season::active_season();
                let next = mode.resolve();
                if next != prev {
                    self.season_prev = prev;
                    corevia_core::season::set_active_season(next);
                    self.season_anim = Animation::new(false)
                        .easing(Easing::EaseInOutCubic)
                        .duration(Duration::from_millis(420));
                    self.season_anim.go_mut(true, now);
                    theme::set_season_transition(prev, next, 0.0);
                }
                let mut stored = corevia_core::settings::AppSettings::load_or_create();
                stored.seasonal_theme = mode.as_str().to_string();
                stored.save();
            }
            Message::SettingsToggleSeasonal => {
                let next = if corevia_core::season::active_season() == corevia_core::season::Season::None {
                    corevia_core::season::SeasonMode::Auto
                } else {
                    corevia_core::season::SeasonMode::Off
                };
                return self.update(Message::SettingsSetSeasonMode(next));
            }
            Message::IdleLockTick => {
                let mins = self.settings.idle_lock_minutes;
                if self.authenticated
                    && !self.screen_locked
                    && mins > 0
                    && now.saturating_duration_since(self.last_activity)
                        >= Duration::from_secs(u64::from(mins) * 60)
                {
                    return self.update(Message::ScreenLock);
                }
            }
            Message::ScreenLockBiometric => {
                if self.screen_locked && !self.lock_busy {
                    self.lock_busy = true;
                    let prompt = i18n::t("lock.unlock_biometric").to_string();
                    return Task::perform(
                        async move {
                            let (tx, rx) = iced::futures::channel::oneshot::channel();
                            std::thread::spawn(move || {
                                let _ = tx.send(corevia_core::biometrics::verify_user(&prompt));
                            });
                            rx.await
                                .unwrap_or(corevia_core::biometrics::BiometricResult::Unavailable)
                        },
                        Message::ScreenLockBiometricResult,
                    );
                }
            }
            Message::ScreenLockBiometricResult(result) => {
                self.lock_busy = false;
                if result == corevia_core::biometrics::BiometricResult::Verified {
                    self.screen_locked = false;
                    self.lock_password.clear();
                    self.lock_error.clear();
                    self.last_activity = now;
                }
            }
            Message::CustomTestRenderTemplateBinary(code) => {
                self.shell.customization.busy = true;
                let api = self.api.clone();
                let ext = self
                    .shell
                    .customization
                    .templates
                    .iter()
                    .find(|t| t.code == code)
                    .map(|t| if t.kind == "XLSX" { "xlsx" } else { "docx" })
                    .unwrap_or("docx");
                let default_name = format!("{}-test-preview.{}", code.to_lowercase(), ext);
                return Task::perform(
                    async move {
                        let bytes = api.test_render_template_binary(&code).await?;
                        let handle = rfd::AsyncFileDialog::new()
                            .set_file_name(&default_name)
                            .add_filter("Rendered document", &[ext])
                            .save_file()
                            .await;
                        let Some(file) = handle else {
                            return Err(String::new());
                        };
                        file.write(&bytes)
                            .await
                            .map_err(|e| format!("Failed to save file: {e}"))?;
                        Ok(default_name)
                    },
                    Message::CustomTemplateDownloaded,
                );
            }
            Message::CustomRefreshDiagnostics => {
                let api = self.api.clone();
                return Task::perform(
                    async move { api.system_diagnostics().await },
                    Message::CustomDiagnosticsLoaded,
                );
            }
            Message::CustomDiagnosticsLoaded(res) => {
                if let Ok(diag) = res {
                    self.shell.customization.diagnostics = Some(diag);
                }
            }
            Message::SystemThemeChanged(light) => {
                if self.settings.theme_mode == ThemeMode::System {
                    return self.apply_theme(light, now);
                }
            }
            Message::NetworkConnectivityChanged(online) => {
                if online {
                    logging::info("network", "OS reported network connectivity restored");
                    if self.authenticated {
                        let api = self.api.clone();
                        let replay = Task::perform(
                            async move {
                                let mut queue = corevia_core::offline_queue::OfflineQueue::load();
                                if queue.pending_count() > 0 {
                                    let items = queue.items.clone();
                                    for item in items {
                                        match api.replay_offline_mutation(&item).await {
                                            Ok(_) => queue.mark_synced(&item.id),
                                            Err(err) => queue.record_failure(&item.id, err.to_string()),
                                        }
                                    }
                                    let _ = queue.save();
                                }
                                queue.pending_count()
                            },
                            Message::OfflineQueueSynced,
                        );
                        return Task::batch([replay, self.load_notifications_task()]);
                    }
                } else {
                    logging::warn("network", "OS reported network offline");
                }
            }
            Message::SettingsOpenProfile => {
                self.settings.close_panel(now);
                if self.authenticated {
                    return self.update(Message::Navigate(Page::Profile));
                }
            }
            Message::SettingsOpenSubview => {
                if self.authenticated {
                    self.settings.close_panel(now);
                    self.settings.active_tab = settings::SettingsTab::Appearance;
                    self.settings.tab_opened_at = now;
                    self.shell.navigate(Page::Appearance, now);
                } else {
                    self.settings.open_settings_subview(now);
                }
            }
            Message::SettingsSearchChanged(query) => {
                self.settings.search_query = query;
                let q = self.settings.search_query.trim();
                if !q.is_empty() && !settings::settings_tab_matches(self.settings.active_tab, q) {
                    let mut all_tabs = vec![
                        settings::SettingsTab::Appearance,
                        settings::SettingsTab::Notifications,
                        settings::SettingsTab::Updates,
                    ];
                    if self.authenticated && self.shell.session.can_manage_ai() {
                        all_tabs.push(settings::SettingsTab::Ai);
                    }
                    if self.authenticated && self.shell.session.can_administer {
                        all_tabs.push(settings::SettingsTab::Mail);
                    }
                    all_tabs.push(settings::SettingsTab::About);
                    if let Some(first_match) = all_tabs
                        .into_iter()
                        .find(|t| settings::settings_tab_matches(*t, q))
                    {
                        self.settings.active_tab = first_match;
                        self.settings.tab_opened_at = now;
                    }
                }
            }
            Message::SettingsSelectTab(tab) => {
                if self.settings.active_tab != tab {
                    self.settings.active_tab = tab;
                    self.settings.tab_opened_at = now;
                }
                match tab {
                    settings::SettingsTab::About => {
                        if !matches!(self.settings.server_version, ServerVersionState::Loading) {
                            self.settings.server_version = ServerVersionState::Loading;
                            let api = self.api.clone();
                            return Task::perform(
                                async move { api.server_version().await.map_err(|e| e.to_string()) },
                                Message::SettingsServerVersionLoaded,
                            );
                        }
                    }
                    settings::SettingsTab::Updates => {
                        if matches!(
                            self.settings.update_state,
                            settings::UpdateState::Idle | settings::UpdateState::Failed(_)
                        ) {
                            return self.update(Message::SettingsCheckUpdates);
                        }
                    }
                    settings::SettingsTab::Ai if self.authenticated && self.shell.session.can_manage_ai() => {
                        self.settings.ai_loading = true;
                        let api = self.api.clone();
                        return Task::perform(
                            async move { api.ai_get_settings().await.map_err(|e| e.to_string()) },
                            Message::SettingsAiLoaded,
                        );
                    }
                    settings::SettingsTab::Mail if self.authenticated && self.shell.session.can_manage_ai() => {
                        self.settings.mail_loading = true;
                        let api = self.api.clone();
                        return Task::perform(
                            async move {
                                let settings = api
                                    .mail_get_settings()
                                    .await
                                    .map_err(|e| e.to_string())?;
                                let logs = api.mail_list_logs(20).await.unwrap_or_default();
                                Ok((settings, logs))
                            },
                            Message::SettingsMailLoaded,
                        );
                    }
                    _ => {}
                }
            }
            Message::SettingsSetSoundEnabled(enabled) => {
                self.settings.sound_enabled = enabled;
                let mut app_settings = corevia_core::settings::AppSettings::load_or_create();
                app_settings.sound_enabled = enabled;
                app_settings.save();
            }
            Message::SettingsTestSound => {
                if self.settings.sound_enabled {
                    crate::desktop_notify::play_notification_sound();
                }
            }
            Message::SettingsOpenUpdates => {
                if self.authenticated {
                    self.settings.close_panel(now);
                    self.settings.tab_opened_at = now;
                    self.shell.navigate(Page::Appearance, now);
                }
                return self.update(Message::SettingsSelectTab(settings::SettingsTab::Updates));
            }
            Message::SettingsPreviewUpdateState(kind) => {
                let next = match kind {
                    settings::UpdatePreviewKind::Available => {
                        settings::UpdateState::Available(settings::mock_update_info())
                    }
                    settings::UpdatePreviewKind::Checking => settings::UpdateState::Checking,
                    settings::UpdatePreviewKind::Downloading => {
                        settings::UpdateState::Downloading(settings::mock_update_info())
                    }
                    settings::UpdatePreviewKind::Installing => {
                        settings::UpdateState::Installing(settings::mock_update_info().version)
                    }
                    settings::UpdatePreviewKind::UpToDate => settings::UpdateState::UpToDate,
                    settings::UpdatePreviewKind::Failed => settings::UpdateState::Failed(
                        "Preview error: GitHub API rate limit exceeded (403)".to_string(),
                    ),
                };
                self.settings.set_update_state(next, now);
            }
            Message::SettingsCheckUpdates => {
                if self.settings.preview_updates {
                    self.settings.set_update_state(
                        settings::UpdateState::Available(settings::mock_update_info()),
                        now,
                    );
                    return Task::none();
                }
                if matches!(
                    self.settings.update_state,
                    settings::UpdateState::Checking
                        | settings::UpdateState::Downloading(_)
                        | settings::UpdateState::Installing(_)
                ) {
                    return Task::none();
                }
                self.settings
                    .set_update_state(settings::UpdateState::Checking, now);
                let api = self.api.clone();
                return Task::perform(
                    async move {
                        api.check_for_update_result(env!("CARGO_PKG_VERSION"))
                            .await
                            .map(|opt| opt.map(Box::new))
                    },
                    |res| Message::SettingsUpdatesChecked(res, false),
                );
            }
            Message::SettingsUpdatesChecked(result, silent) => match result {
                Ok(Some(info)) => {
                    let info = *info;
                    let ver = info.version.clone();
                    self.settings
                        .set_update_state(settings::UpdateState::Available(info), now);
                    if silent {
                        let msg = i18n::tf("settings.updates_toast_available", &[&ver]);
                        self.shell.show_notice(
                            msg,
                            shell::NoticeKind::Success,
                            Some(Duration::from_secs(7)),
                            now,
                        );
                    }
                }
                Ok(None) => {
                    self.settings
                        .set_update_state(settings::UpdateState::UpToDate, now);
                }
                Err(err) => {
                    if !silent {
                        self.settings
                            .set_update_state(settings::UpdateState::Failed(err), now);
                    }
                }
            },
            Message::SettingsInstallUpdate => {
                if self.settings.preview_updates {
                    if let settings::UpdateState::Available(info) = self.settings.update_state.clone() {
                        self.settings
                            .set_update_state(settings::UpdateState::Downloading(info), now);
                    }
                    return Task::none();
                }
                let info = match &self.settings.update_state {
                    settings::UpdateState::Available(info) => info.clone(),
                    _ => return Task::none(),
                };
                let ver = info.version.clone();
                self.settings
                    .set_update_state(settings::UpdateState::Downloading(info.clone()), now);
                self.shell.notifications.start_live_toast(
                    "update",
                    i18n::t("settings.updates_title"),
                    format!("Corevia {ver} · {}", i18n::t("common.loading")),
                    now,
                );
                let api = self.api.clone();
                return Task::perform(
                    async move { api.download_and_verify_update(&info).await },
                    Message::SettingsUpdateDownloaded,
                );
            }
            Message::SettingsUpdateDownloaded(result) => match result {
                Ok(archive_path) => {
                    let ver = match &self.settings.update_state {
                        settings::UpdateState::Downloading(info) => info.version.clone(),
                        _ => String::new(),
                    };
                    self.settings
                        .set_update_state(settings::UpdateState::Installing(ver.clone()), now);
                    match corevia_api::launch_self_update_installer(&archive_path) {
                        Ok(()) => {
                            self.shell.notifications.finish_live_toast(
                                "update",
                                i18n::t("common.ready"),
                                format!("Corevia {ver}"),
                                ToastTone::Success,
                                Duration::from_secs(4),
                                now,
                            );
                            corevia_core::logging::flush();
                            std::process::exit(0);
                        }
                        Err(err) => {
                            self.shell.notifications.finish_live_toast(
                                "update",
                                i18n::t("notifications.error"),
                                err.clone(),
                                ToastTone::Error,
                                Duration::from_secs(7),
                                now,
                            );
                            self.settings
                                .set_update_state(settings::UpdateState::Failed(err), now);
                        }
                    }
                }
                Err(err) => {
                    self.shell.notifications.finish_live_toast(
                        "update",
                        i18n::t("notifications.error"),
                        err.clone(),
                        ToastTone::Error,
                        Duration::from_secs(7),
                        now,
                    );
                    self.settings
                        .set_update_state(settings::UpdateState::Failed(err), now);
                }
            },
            Message::SettingsOpenReleaseUrl => {
                let url = match &self.settings.update_state {
                    settings::UpdateState::Available(info)
                    | settings::UpdateState::Downloading(info) => info.html_url.clone(),
                    _ => "https://github.com/skirazavr/Corevia_Client/releases".to_string(),
                };
                #[cfg(windows)]
                {
                    let _ = std::process::Command::new("cmd")
                        .args(["/C", "start", "", &url])
                        .spawn();
                }
                #[cfg(target_os = "macos")]
                {
                    let _ = std::process::Command::new("open").arg(&url).spawn();
                }
                #[cfg(all(unix, not(target_os = "macos")))]
                {
                    let _ = std::process::Command::new("xdg-open").arg(&url).spawn();
                }
            }
            Message::SettingsBackToAccount => {
                self.settings.close_settings_subview(now);
            }
            Message::SettingsOpenAppearance => {
                if self.authenticated {
                    self.settings.close_panel(now);
                    self.settings.active_tab = settings::SettingsTab::Appearance;
                    self.settings.tab_opened_at = now;
                    self.shell.navigate(Page::Appearance, now);
                }
            }
            Message::SettingsOpenAbout => {
                if self.authenticated {
                    self.settings.close_panel(now);
                    self.settings.tab_opened_at = now;
                    self.shell.navigate(Page::Appearance, now);
                }
                return self.update(Message::SettingsSelectTab(settings::SettingsTab::About));
            }
            Message::SettingsRefreshServerVersion => {
                if matches!(self.settings.server_version, ServerVersionState::Loading) {
                    return Task::none();
                }

                self.settings.server_version = ServerVersionState::Loading;

                let api = self.api.clone();
                return Task::perform(
                    async move { api.server_version().await.map_err(|e| e.to_string()) },
                    Message::SettingsServerVersionLoaded,
                );
            }
            Message::SettingsServerVersionLoaded(result) => {
                self.settings.server_version = match result {
                    Ok(version) => ServerVersionState::Loaded(version),
                    Err(error) => ServerVersionState::Failed(error),
                };
            }
            Message::NotificationOpen { id, link } => {
                if !self.authenticated {
                    return Task::none();
                }
                self.shell.notifications.close_panel(now);
                let was_unread = self
                    .shell
                    .notifications
                    .items
                    .iter()
                    .find(|n| n.id == id)
                    .map(|n| !n.read)
                    .unwrap_or(false);
                self.shell.notifications.mark_read_local(&id);
                self.sync_taskbar_badge();

                let mut tasks = Vec::new();
                if was_unread && !id.is_empty() {
                    let api = self.api.clone();
                    tasks.push(Task::perform(
                        async move {
                            let _ = api.mark_notification_read(&id).await;
                        },
                        |()| Message::Noop,
                    ));
                }
                if !link.is_empty() {
                    tasks.push(self.navigate_from_link(&link, now));
                }
                return Task::batch(tasks);
            }
            Message::NotificationDismiss(id) => {
                if !self.authenticated {
                    return Task::none();
                }
                self.shell.notifications.dismiss_local(&id, now);
                self.sync_taskbar_badge();
                let api = self.api.clone();
                return Task::perform(
                    async move {
                        let _ = api.dismiss_notification(&id).await;
                    },
                    |()| Message::Noop,
                );
            }
            Message::NotificationsReadAll => {
                if !self.authenticated || self.shell.notifications.unread_count == 0 {
                    return Task::none();
                }
                self.shell.notifications.mark_all_read_local();
                self.sync_taskbar_badge();
                let api = self.api.clone();
                return Task::perform(
                    async move {
                        let _ = api.mark_all_notifications_read().await;
                    },
                    |()| Message::Noop,
                );
            }
            Message::NotificationsClearAll => {
                if !self.authenticated || !self.shell.notifications.has_active_items() {
                    return Task::none();
                }
                self.shell.notifications.dismiss_all_local(now);
                self.sync_taskbar_badge();
                let api = self.api.clone();
                return Task::perform(
                    async move {
                        let _ = api.dismiss_all_notifications().await;
                    },
                    |()| Message::Noop,
                );
            }
            Message::NotificationToastDismiss(toast_id) => {
                self.shell.notifications.dismiss_toast(toast_id, now);
            }
            Message::NotificationToastHover(toast_id, hovered) => {
                self.shell
                    .notifications
                    .set_toast_hover(toast_id, hovered, now);
            }
            Message::NotificationToastOpen {
                toast_id,
                notification_id,
                link,
            } => {
                self.shell.notifications.dismiss_toast(toast_id, now);
                if !self.authenticated {
                    return Task::none();
                }
                let mut tasks = Vec::new();
                if !notification_id.is_empty() {
                    self.shell.notifications.mark_read_local(&notification_id);
                    self.sync_taskbar_badge();
                    let api = self.api.clone();
                    tasks.push(Task::perform(
                        async move {
                            let _ = api.mark_notification_read(&notification_id).await;
                        },
                        |()| Message::Noop,
                    ));
                }
                if !link.is_empty() {
                    tasks.push(self.navigate_from_link(&link, now));
                }
                return Task::batch(tasks);
            }

            Message::ProfileCardHover(card, hovered) => {
                self.shell.profile.set_card_hover(card, hovered, now);
            }
            Message::ProfileButtonHover(btn, hovered) => {
                self.shell.profile.set_button_hover(btn, hovered, now);
            }
            Message::ProfileButtonPress(btn, pressed) => {
                self.shell.profile.set_button_press(btn, pressed, now);
            }
            Message::ProfileAvatarLoaded(result) => {
                if !self.authenticated {
                    return Task::none();
                }

                match result {
                    Ok(rgba) => {
                        self.shell.session.has_avatar = rgba.is_some();
                        self.shell.profile.set_loaded_avatar(rgba, now);
                        if !self.shell.session.id.is_empty() {
                            if let Some(handle) = self.shell.profile.avatar.clone() {
                                self.shell
                                    .tasks
                                    .avatars
                                    .insert(self.shell.session.id.clone(), handle);
                            } else {
                                self.shell.tasks.avatars.remove(&self.shell.session.id);
                            }
                        }
                    }
                    Err(error) => self.shell.profile.set_avatar_error(error),
                }
            }
            Message::ProfilePickAvatar => {
                self.shell
                    .profile
                    .set_button_press(ProfileButton::PickAvatar, false, now);

                if !self.authenticated || self.shell.profile.avatar_busy {
                    return Task::none();
                }

                self.shell.profile.avatar_message.clear();
                return Task::perform(profile::pick_avatar_file(), Message::ProfileAvatarPicked);
            }
            Message::ProfileAvatarPicked(outcome) => {
                if !self.authenticated {
                    return Task::none();
                }

                if let Some(result) = outcome {
                    match result {
                        Ok(picked) => self.shell.profile.set_picked_avatar(picked, now),
                        Err(error) => self.shell.profile.set_avatar_error(error),
                    }
                }
            }
            Message::ProfileUploadAvatar => {
                self.shell
                    .profile
                    .set_button_press(ProfileButton::UploadAvatar, false, now);

                if !self.authenticated || self.shell.profile.avatar_busy {
                    return Task::none();
                }

                let Some(pending) = self.shell.profile.pending_avatar.clone() else {
                    self.shell.profile.set_avatar_error("app.select_a_file_first");
                    return Task::none();
                };

                self.shell.profile.avatar_busy = true;
                self.shell.profile.avatar_message.clear();
                self.start_live("profile_avatar", "profile.upload_photo", "", now);
                let api = self.api.clone();

                return Task::perform(
                    async move {
                        api.upload_avatar(pending)
                            .await
                            .map_err(|error| error.to_string())
                    },
                    Message::ProfileAvatarUploaded,
                );
            }
            Message::ProfileAvatarUploaded(result) => {
                self.shell.profile.avatar_busy = false;

                if !self.authenticated {
                    return Task::none();
                }

                match result {
                    Ok(()) => {
                        self.shell.session.has_avatar = true;
                        self.shell.profile.set_avatar_uploaded(now);
                        if !self.shell.session.id.is_empty() {
                            if let Some(handle) = self.shell.profile.avatar.clone() {
                                self.shell
                                    .tasks
                                    .avatars
                                    .insert(self.shell.session.id.clone(), handle);
                            } else {
                                self.shell.tasks.avatars.remove(&self.shell.session.id);
                            }
                        }
                        self.finish_live_ok(
                            "profile_avatar",
                            i18n::t("profile.photo_updated"),
                            now,
                        );
                    }
                    Err(error) => {
                        self.shell.profile.set_avatar_error(error.clone());
                        self.finish_live_err("profile_avatar", error, now);
                    }
                }
            }
            Message::ProfileOpenDeleteModal => {
                self.shell
                    .profile
                    .set_button_press(ProfileButton::DeleteAvatar, false, now);

                if self.authenticated
                    && !self.shell.profile.avatar_busy
                    && self.shell.profile.has_avatar
                {
                    self.shell.profile.set_confirm_delete(true, now);
                }
            }
            Message::ProfileCloseDeleteModal => {
                self.shell.profile.set_confirm_delete(false, now);
            }
            Message::ProfileConfirmDeleteAvatar => {
                self.shell.profile.set_confirm_delete(false, now);

                if !self.authenticated || self.shell.profile.avatar_busy {
                    return Task::none();
                }

                self.shell.profile.avatar_busy = true;
                self.shell.profile.avatar_message.clear();
                self.start_live("profile_avatar", "profile.remove_photo", "", now);
                let api = self.api.clone();

                return Task::perform(
                    async move { api.delete_avatar().await.map_err(|error| error.to_string()) },
                    Message::ProfileAvatarDeleted,
                );
            }
            Message::ProfileAvatarDeleted(result) => {
                self.shell.profile.avatar_busy = false;

                if !self.authenticated {
                    return Task::none();
                }

                match result {
                    Ok(()) => {
                        self.shell.session.has_avatar = false;
                        self.shell.profile.clear_avatar(now);
                        self.shell.tasks.avatars.remove(&self.shell.session.id);
                        self.shell.profile.avatar_success = true;
                        self.shell.profile.avatar_message = i18n::t("app.profile_photo_removed").to_string();
                        self.finish_live_ok(
                            "profile_avatar",
                            i18n::t("app.profile_photo_removed"),
                            now,
                        );
                    }
                    Err(error) => {
                        self.shell.profile.set_avatar_error(error.clone());
                        self.finish_live_err("profile_avatar", error, now);
                    }
                }
            }
            Message::ProfileCurrentPasswordChanged(value) => {
                self.shell.profile.current_password = value;
            }
            Message::ProfileNewPasswordChanged(value) => {
                self.shell.profile.set_new_password(value, now);
            }
            Message::ProfileConfirmPasswordChanged(value) => {
                self.shell.profile.confirm_password = value;
            }
            Message::ProfileChangePassword => {
                self.shell
                    .profile
                    .set_button_press(ProfileButton::ChangePassword, false, now);

                if !self.authenticated || self.shell.profile.password_busy {
                    return Task::none();
                }

                if self.shell.profile.current_password.is_empty() {
                    self.shell
                        .profile
                        .set_password_error("common.enter_current_password");
                    return Task::none();
                }

                if self.shell.profile.new_password != self.shell.profile.confirm_password {
                    self.shell
                        .profile
                        .set_password_error("app.new_passwords_do_not_match");
                    return Task::none();
                }

                self.shell.profile.password_busy = true;
                self.shell.profile.password_message.clear();
                self.start_live("profile_password", "profile.change_password", "", now);

                let api = self.api.clone();
                let current = self.shell.profile.current_password.clone();
                let new = self.shell.profile.new_password.clone();

                return Task::perform(
                    async move {
                        api.change_password(&current, &new)
                            .await
                            .map_err(|error| error.to_string())
                    },
                    Message::ProfilePasswordChanged,
                );
            }
            Message::ProfilePasswordChanged(result) => {
                self.shell.profile.password_busy = false;

                if !self.authenticated {
                    return Task::none();
                }

                match result {
                    Ok(()) => {
                        self.shell.profile.reset_passwords_success(now);
                        self.finish_live_ok(
                            "profile_password",
                            i18n::t("profile.password_updated"),
                            now,
                        );
                    }
                    Err(error) => {
                        self.shell.profile.set_password_error(error.clone());
                        self.finish_live_err("profile_password", error, now);
                    }
                }
            }

            Message::UsersRefresh => {
                if self.authenticated && self.shell.session.can_administer {
                    return self.load_users_task();
                }
            }
            Message::UsersPageSelected(page) => {
                self.shell.users.page = page;
                if self.authenticated && self.shell.session.can_administer {
                    return self.load_users_task();
                }
            }
            Message::UsersLoaded(result) => {
                self.shell.users.loading = false;
                if !self.authenticated {
                    return Task::none();
                }
                match result {
                    Ok(page_res) => {
                        self.sync_current_user_name(&page_res.content);
                        self.shell.users.set_users_page(page_res);
                    }
                    Err(error) => {
                        return self.show_notice(
                            error,
                            NoticeKind::Error,
                            Some(Duration::from_secs(6)),
                            now,
                        );
                    }
                }
            }
            Message::UsersSearchChanged(value) => {
                self.shell.users.set_search(value);
                self.shell.users.page = 0;
                if self.authenticated && self.shell.session.can_administer {
                    return self.load_users_task();
                }
            }
            Message::UsersToggleFieldDropdown => {
                self.shell.users.field_dropdown_open = !self.shell.users.field_dropdown_open;
            }
            Message::UsersFieldSelected(field) => {
                self.shell.users.set_search_field(field);
                self.shell.users.page = 0;
                if self.authenticated && self.shell.session.can_administer {
                    return self.load_users_task();
                }
            }
            Message::UsersOpenCreate => self.shell.users.open_create(now),
            Message::UsersOpenEdit(id) => self.shell.users.open_edit(&id, now),
            Message::UsersOpenDelete(id) => self.shell.users.open_delete(&id, now),
            Message::UsersCloseModal => self.shell.users.close_modal(now),
            Message::UsersUsernameInput(v) => self.shell.users.username_input = v,
            Message::UsersPasswordInput(v) => self.shell.users.password_input = v,
            Message::UsersToggleRoleDropdown => {
                self.shell.users.role_expanded = !self.shell.users.role_expanded;
            }
            Message::UsersRoleSelected(role) => {
                self.shell.users.role_input = role;
                self.shell.users.selected_custom_role_id = None;
                self.shell.users.role_expanded = false;
            }
            Message::UsersFirstNameInput(v) => self.shell.users.first_name_input = v,
            Message::UsersLastNameInput(v) => self.shell.users.last_name_input = v,
            Message::UsersCategoriesInput(v) => self.shell.users.categories_input = v,
            Message::UsersSubmitModal => {
                let mode = self.shell.users.modal_mode;
                let api = self.api.clone();

                match mode {
                    UsersModalMode::Create => {
                        let username = self.shell.users.username_input.trim().to_string();
                        let password = self.shell.users.password_input.clone();
                        let role = self.shell.users.role_input.clone();
                        let custom_role_ids: Vec<i64> =
                            self.shell.users.selected_custom_role_id.into_iter().collect();

                        if !(3..=100).contains(&username.chars().count()) {
                            return self.show_notice(
                                i18n::t("common.username_must_be_between_3_and_100_characters"),
                                NoticeKind::Error,
                                Some(Duration::from_secs(6)),
                                now,
                            );
                        }
                        if !(8..=255).contains(&password.chars().count()) {
                            return self.show_notice(
                                i18n::t("users.password_must_be_between_8_and_255_characters"),
                                NoticeKind::Error,
                                Some(Duration::from_secs(6)),
                                now,
                            );
                        }

                        self.shell.users.close_modal(now);
                        self.shell.users.loading = true;
                        self.shell.notifications.start_live_toast(
                            "users",
                            i18n::t("users.create_user"),
                            username.clone(),
                            now,
                        );

                        return Task::perform(
                            async move {
                                api.create_user_with_custom_roles(&username, &password, &role, &custom_role_ids)
                                    .await
                                    .map_err(|e| e.to_string())?;
                                api.users().await.map_err(|e| {
                                    format!("{}: {e}", i18n::t("app.changes_saved_but_list_failed_to_refresh"))
                                })
                            },
                            |res| Message::UsersMutated("app.user_created", res),
                        );
                    }
                    UsersModalMode::Edit => {
                        let id = self.shell.users.selected_id.clone();
                        let uname = self.shell.users.selected_username.clone();
                        let first = self.shell.users.first_name_input.clone();
                        let last = self.shell.users.last_name_input.clone();
                        let cats = parse_categories(&self.shell.users.categories_input);

                        self.shell.users.close_modal(now);
                        self.shell.users.loading = true;
                        self.shell.notifications.start_live_toast(
                            "users",
                            i18n::t("users.edit_user"),
                            uname,
                            now,
                        );

                        return Task::perform(
                            async move {
                                api.update_user(&id, &first, &last)
                                    .await
                                    .map_err(|e| e.to_string())?;
                                api.update_user_categories(&id, &cats)
                                    .await
                                    .map_err(|e| e.to_string())?;
                                api.users().await.map_err(|e| {
                                    format!("{}: {e}", i18n::t("app.changes_saved_but_list_failed_to_refresh"))
                                })
                            },
                            |res| Message::UsersMutated("app.user_updated", res),
                        );
                    }
                    UsersModalMode::Delete => {}
                }
            }
            Message::UsersConfirmDelete => {
                let id = self.shell.users.selected_id.clone();
                let uname = self.shell.users.selected_username.clone();
                self.shell.users.close_modal(now);
                self.shell.users.loading = true;
                self.shell.notifications.start_live_toast(
                    "users",
                    i18n::t("users.delete_account"),
                    uname,
                    now,
                );
                let api = self.api.clone();

                return Task::perform(
                    async move {
                        api.delete_user(&id).await.map_err(|e| e.to_string())?;
                        api.users().await.map_err(|e| {
                            format!("{}: {e}", i18n::t("app.changes_saved_but_list_failed_to_refresh"))
                        })
                    },
                    |res| Message::UsersMutated("app.user_deleted", res),
                );
            }
            Message::UsersMutated(success_text, result) => {
                self.shell.users.loading = false;
                if !self.authenticated {
                    return Task::none();
                }
                match result {
                    Ok(users) => {
                        self.sync_current_user_name(&users);
                        self.shell.users.set_users(users);
                        self.shell.notifications.finish_live_toast(
                            "users",
                            i18n::t("common.ready"),
                            i18n::t(success_text),
                            ToastTone::Success,
                            Duration::from_secs(4),
                            now,
                        );
                    }
                    Err(error) => {
                        self.shell.notifications.finish_live_toast(
                            "users",
                            i18n::t("notifications.error"),
                            error,
                            ToastTone::Error,
                            Duration::from_secs(6),
                            now,
                        );
                    }
                }
            }

            Message::TasksRefresh => {
                if self.authenticated {
                    return self.load_tasks_task();
                }
            }
            Message::TasksLoaded(result) => {
                self.shell.tasks.loading = false;
                if !self.authenticated {
                    return Task::none();
                }
                match result {
                    Ok(board) => self.shell.tasks.apply_board(board),
                    Err(error) => {
                        return self.show_notice(
                            error,
                            NoticeKind::Error,
                            Some(Duration::from_secs(6)),
                            now,
                        );
                    }
                }
            }
            Message::TasksSearchChanged(value) => self.shell.tasks.search_text = value,
            Message::TasksToggleFieldDropdown => {
                self.shell.tasks.field_dropdown_open = !self.shell.tasks.field_dropdown_open;
            }
            Message::TasksFieldSelected(field) => {
                self.shell.tasks.search_field = field;
                self.shell.tasks.field_dropdown_open = false;
            }
            Message::TaskClicked(id) => {
                if !self.authenticated {
                    return Task::none();
                }
                let api = self.api.clone();
                let my_id = self.shell.session.id.clone();
                let is_admin = self.shell.session.can_administer;
                return Task::perform(
                    async move {
                        api.get_task_detail(&id, &my_id, is_admin)
                            .await
                            .map_err(|e| e.to_string())
                    },
                    Message::TaskDetailLoaded,
                );
            }
            Message::TaskDetailLoaded(result) => {
                if !self.authenticated {
                    return Task::none();
                }
                match result {
                    Ok(detail) => {
                        let task_id = detail.id.clone();
                        self.shell.tasks.open_view(detail, now);
                        return Task::batch([
                            self.load_comments_task(task_id),
                            self.load_people_task(),
                        ]);
                    }
                    Err(error) => {
                        return self.show_notice(
                            error,
                            NoticeKind::Error,
                            Some(Duration::from_secs(6)),
                            now,
                        );
                    }
                }
            }
            Message::TaskCommentsLoaded(task_id, result) => {
                if !self.authenticated || self.shell.tasks.detail.id != task_id {
                    return Task::none();
                }
                self.shell.tasks.comments_loading = false;
                match result {
                    Ok(comments) => self.shell.tasks.comments = comments,
                    Err(_) => {
                        self.shell.tasks.view_error =
                            i18n::t("app.failed_to_load_comments").to_string();
                    }
                }
            }
            Message::TaskPeopleLoaded(result) => {
                if !self.authenticated {
                    return Task::none();
                }
                if let Ok(people) = result {
                    let my_id = self.shell.session.id.clone();
                    let all_ids: Vec<String> = people.iter().map(|p| p.id.clone()).collect();

                    self.shell
                        .tasks
                        .avatars
                        .retain(|id, _| all_ids.contains(id));
                    self.shell.tasks.people = people;

                    if !my_id.is_empty() {
                        if self.shell.profile.has_avatar {
                            if let Some(handle) = self.shell.profile.avatar.clone() {
                                self.shell.tasks.avatars.insert(my_id.clone(), handle);
                            }
                        } else {
                            self.shell.tasks.avatars.remove(&my_id);
                        }
                    }

                    let mut avatar_tasks = Vec::new();
                    for id in all_ids {
                        if id == my_id && self.shell.tasks.avatars.contains_key(&id) {
                            continue;
                        }
                        let api = self.api.clone();
                        let key = id.clone();
                        avatar_tasks.push(Task::perform(
                            async move {
                                let rgba = api.get_user_avatar_rgba(&id).await.ok().flatten();
                                (key, rgba)
                            },
                            |(k, rgba)| Message::TaskPersonAvatarLoaded(k, rgba),
                        ));
                    }
                    return Task::batch(avatar_tasks);
                }
            }
            Message::TaskPersonAvatarLoaded(id, rgba) => match rgba {
                Some(pixels) => self.shell.tasks.set_avatar(id, pixels),
                None => {
                    self.shell.tasks.avatars.remove(&id);
                }
            },
            Message::TaskOrdersLoaded(result) => {
                if !self.authenticated {
                    return Task::none();
                }
                match result {
                    Ok(orders) => self.shell.tasks.orders = orders,
                    Err(error) => {
                        self.shell.tasks.create_error =
                            format!("{}: {error}", i18n::t("app.failed_to_load_deals"));
                    }
                }
            }
            Message::TaskTogglePicker(picker) => self.shell.tasks.toggle_picker(picker),
            Message::TaskCloseView => self.shell.tasks.close_view(now),
            Message::TaskPrioritySelected(priority) => {
                self.shell.tasks.open_picker = None;
                let id = self.shell.tasks.detail.id.clone();
                if id.is_empty() {
                    return Task::none();
                }
                let api = self.api.clone();
                let my_id = self.shell.session.id.clone();
                let is_admin = self.shell.session.can_administer;
                return Task::perform(
                    async move {
                        api.change_task_priority(&id, &priority, &my_id, is_admin)
                            .await
                            .map_err(|e| e.to_string())
                    },
                    Message::TaskPriorityUpdated,
                );
            }
            Message::TaskPriorityUpdated(result) => {
                if !self.authenticated {
                    return Task::none();
                }
                match result {
                    Ok(detail) => {
                        self.shell.tasks.detail = detail;
                        self.shell.tasks.view_error.clear();
                        return self.load_tasks_task();
                    }
                    Err(error) => self.shell.tasks.view_error = error,
                }
            }
            Message::TaskCommentInput(v) => self.shell.tasks.comment_text = v,
            Message::TaskAddComment => {
                let text = self.shell.tasks.comment_text.trim().to_string();
                let id = self.shell.tasks.detail.id.clone();
                if text.is_empty() || id.is_empty() || self.shell.tasks.view_busy {
                    return Task::none();
                }
                self.shell.tasks.view_busy = true;
                self.shell.tasks.view_error.clear();
                let api = self.api.clone();
                let task_id = id.clone();

                return Task::perform(
                    async move {
                        let res = api
                            .add_task_comment(&id, &text)
                            .await
                            .map_err(|e| e.to_string());
                        (task_id, res)
                    },
                    |(tid, res)| Message::TaskCommentAdded(tid, res),
                );
            }
            Message::TaskCommentAdded(task_id, result) => {
                self.shell.tasks.view_busy = false;
                if !self.authenticated || self.shell.tasks.detail.id != task_id {
                    return Task::none();
                }
                match result {
                    Ok(comments) => {
                        self.shell.tasks.comments = comments;
                        self.shell.tasks.comment_text.clear();
                    }
                    Err(error) => self.shell.tasks.view_error = error,
                }
            }
            Message::TaskComplete => {
                let id = self.shell.tasks.detail.id.clone();
                if id.is_empty() || self.shell.tasks.view_busy {
                    return Task::none();
                }
                self.shell.tasks.view_busy = true;
                self.shell.tasks.view_error.clear();
                let api = self.api.clone();

                return Task::perform(
                    async move {
                        api.change_task_status(&id, "COMPLETED")
                            .await
                            .map_err(|e| e.to_string())
                    },
                    Message::TaskActionDone,
                );
            }
            Message::TaskDelete => {
                let id = self.shell.tasks.detail.id.clone();
                if id.is_empty() || self.shell.tasks.view_busy {
                    return Task::none();
                }
                let title = self.shell.tasks.detail.title.clone();
                self.shell.tasks.view_busy = true;
                self.shell.tasks.view_error.clear();
                self.start_live("task", "common.delete", title, now);
                let api = self.api.clone();

                return Task::perform(
                    async move { api.delete_task(&id).await.map_err(|e| e.to_string()) },
                    Message::TaskActionDone,
                );
            }
            Message::TaskActionDone(result) => {
                self.shell.tasks.view_busy = false;
                if !self.authenticated {
                    return Task::none();
                }
                match result {
                    Ok(()) => {
                        self.shell.tasks.close_view(now);
                        self.finish_live_ok("task", i18n::t("common.ready"), now);
                        return self.load_tasks_task();
                    }
                    Err(error) => {
                        self.shell.tasks.view_error = error.clone();
                        self.finish_live_err("task", error, now);
                    }
                }
            }
            Message::TaskToggleSelect(id) => {
                if !self.shell.tasks.selected_ids.remove(&id) {
                    self.shell.tasks.selected_ids.insert(id);
                }
            }
            Message::TasksBulkClear => {
                self.shell.tasks.selected_ids.clear();
            }
            Message::TasksBulkStatus(status) => {
                if !self.authenticated || self.shell.tasks.selected_ids.is_empty() {
                    return Task::none();
                }
                let ids: Vec<String> = self.shell.tasks.selected_ids.drain().collect();
                let api = self.api.clone();
                let target_status = status.to_string();
                let ops: Vec<Task<Message>> = ids
                    .into_iter()
                    .map(|task_id| {
                        let api = api.clone();
                        let st = target_status.clone();
                        Task::perform(
                            async move {
                                api.change_task_status(&task_id, &st)
                                    .await
                                    .map_err(|e| e.to_string())
                            },
                            Message::TaskActionDone,
                        )
                    })
                    .collect();
                return Task::batch(ops);
            }
            Message::TasksOpenCreate => {
                self.shell.tasks.open_create(now);
                return Task::batch([self.load_people_task(), self.load_orders_task()]);
            }
            Message::TasksCloseCreate => self.shell.tasks.close_create(now),
            Message::TaskCreateTitle(v) => self.shell.tasks.create_title = v,
            Message::TaskCreateDescription(v) => self.shell.tasks.create_description = v,
            Message::TaskCreateSelectOrder(id, title) => {
                self.shell.tasks.create_order_id = id;
                self.shell.tasks.create_order_title = title;
                self.shell.tasks.open_picker = None;
            }
            Message::TaskCreateSelectAssignee(id, title) => {
                self.shell.tasks.create_assignee_id = id;
                self.shell.tasks.create_assignee_title = title;
                self.shell.tasks.open_picker = None;
            }
            Message::TaskCreateSelectPriority(id) => {
                self.shell.tasks.create_priority_id = id;
                self.shell.tasks.open_picker = None;
            }
            Message::TaskCalYear(d) => self.shell.tasks.cal_step_year(d),
            Message::TaskCalMonth(d) => self.shell.tasks.cal_step_month(d),
            Message::TaskCalDay(d) => self.shell.tasks.cal_day = d,
            Message::TaskCalHour(d) => {
                let h = (self.shell.tasks.cal_hour as i32 + d).rem_euclid(24);
                self.shell.tasks.cal_hour = h as u32;
            }
            Message::TaskCalMinute(d) => {
                let m = (self.shell.tasks.cal_minute as i32 + d).rem_euclid(60);
                self.shell.tasks.cal_minute = m as u32;
            }
            Message::TaskCalConfirm => self.shell.tasks.cal_confirm(),
            Message::TaskCreateSubmit => {
                if self.shell.tasks.create_busy {
                    return Task::none();
                }
                let input = self.shell.tasks.create_input();
                let title = input.title.clone();
                self.shell.tasks.create_busy = true;
                self.shell.tasks.create_error.clear();
                self.start_live("task_create", "tasks.create_task", title, now);
                let api = self.api.clone();

                return Task::perform(
                    async move { api.create_task(&input).await.map_err(|e| e.to_string()) },
                    Message::TaskCreated,
                );
            }
            Message::TaskCreated(result) => {
                self.shell.tasks.create_busy = false;
                if !self.authenticated {
                    return Task::none();
                }
                match result {
                    Ok(()) => {
                        self.shell.tasks.close_create(now);
                        self.finish_live_ok("task_create", i18n::t("tasks.create_task"), now);
                        return self.load_tasks_task();
                    }
                    Err(error) => {
                        self.shell.tasks.create_error = error.clone();
                        self.finish_live_err("task_create", error, now);
                    }
                }
            }
            Message::TaskOpenReassign => {
                self.shell.tasks.open_reassign(now);
                return self.load_people_task();
            }
            Message::TaskCloseReassign => self.shell.tasks.close_reassign(now),
            Message::TaskReassignSelect(id, title) => {
                self.shell.tasks.reassign_user_id = id;
                self.shell.tasks.reassign_user_title = title;
                self.shell.tasks.open_picker = None;
            }
            Message::TaskReassignSubmit => {
                let task_id = self.shell.tasks.detail.id.clone();
                let user_id = self.shell.tasks.reassign_user_id.clone();
                if task_id.is_empty() || user_id.is_empty() || self.shell.tasks.reassign_busy {
                    return Task::none();
                }
                self.shell.tasks.reassign_busy = true;
                self.shell.tasks.reassign_error.clear();
                let api = self.api.clone();
                let my_id = self.shell.session.id.clone();
                let is_admin = self.shell.session.can_administer;

                return Task::perform(
                    async move {
                        api.reassign_task(&task_id, &user_id, &my_id, is_admin)
                            .await
                            .map_err(|e| e.to_string())
                    },
                    Message::TaskReassigned,
                );
            }
            Message::TaskReassigned(result) => {
                self.shell.tasks.reassign_busy = false;
                if !self.authenticated {
                    return Task::none();
                }
                match result {
                    Ok(detail) => {
                        self.shell.tasks.close_reassign(now);
                        self.shell.tasks.detail = detail;
                        return self.load_tasks_task();
                    }
                    Err(error) => self.shell.tasks.reassign_error = error,
                }
            }

            Message::ReportsToggleYearPicker => {
                self.shell.reports.year_open = !self.shell.reports.year_open;
            }
            Message::ReportsYearSelected(year) => {
                self.shell.reports.year = year;
                self.shell.reports.year_open = false;
                return self.load_report_task(year, now);
            }
            Message::ReportsLoaded(year, result) => {
                if !self.authenticated || self.shell.reports.year != year {
                    return Task::none();
                }
                match result {
                    Ok(data) => self.shell.reports.apply_loaded(data, now),
                    Err(error) => {
                        self.shell.reports.apply_error(now);
                        return self.show_notice(
                            error,
                            NoticeKind::Error,
                            Some(Duration::from_secs(6)),
                            now,
                        );
                    }
                }
            }
            Message::ReportsGenerate => {
                if self.shell.reports.generating {
                    return Task::none();
                }
                let year = self.shell.reports.year;
                self.shell.reports.generating = true;
                self.shell.notifications.start_live_toast(
                    "report",
                    i18n::t("common.reports"),
                    format!("{} {year}...", i18n::t("app.generating_report_for")),
                    now,
                );
                let api = self.api.clone();

                return Task::perform(
                    async move { (year, api.generate_annual_report(year, false).await) },
                    |(yr, out)| Message::ReportsGenerated(yr, out),
                );
            }
            Message::ReportsCancelConfirm => {
                self.shell.reports.close_confirm(now);
                self.shell.reports.generating = false;
                self.shell.notifications.dismiss_live_toast("report", now);
            }
            Message::ReportsConfirmRegenerate => {
                self.shell.reports.close_confirm(now);
                let year = self.shell.reports.year;
                self.shell.reports.generating = true;
                self.shell.notifications.start_live_toast(
                    "report",
                    i18n::t("common.reports"),
                    format!("{} {year}...", i18n::t("app.regenerating_report_for")),
                    now,
                );
                let api = self.api.clone();

                return Task::perform(
                    async move { (year, api.generate_annual_report(year, true).await) },
                    |(yr, out)| Message::ReportsGenerated(yr, out),
                );
            }
            Message::ReportsGenerated(year, outcome) => {
                self.shell.reports.generating = false;
                if !self.authenticated {
                    return Task::none();
                }
                match outcome {
                    GenerateOutcome::Done(data) => {
                        if self.shell.reports.year == year {
                            self.shell.reports.apply_loaded(data, now);
                        }
                        self.shell.notifications.finish_live_toast(
                            "report",
                            i18n::t("common.ready"),
                            format!("{} {year}", i18n::t("app.report_generated_for")),
                            ToastTone::Success,
                            Duration::from_secs(5),
                            now,
                        );
                    }
                    GenerateOutcome::Exists(message) => {
                        self.shell.notifications.dismiss_live_toast("report", now);
                        self.shell.reports.open_confirm(message, now);
                    }
                    GenerateOutcome::Failed(message) => {
                        self.shell.notifications.finish_live_toast(
                            "report",
                            i18n::t("notifications.error"),
                            message,
                            ToastTone::Error,
                            Duration::from_secs(7),
                            now,
                        );
                    }
                }
            }
            Message::ReportsToggleLine(chart_id, idx) => {
                self.shell.reports.toggle_line(chart_id, idx);
            }
            Message::ReportsToggleStatus(idx) => {
                self.shell.reports.toggle_status(idx);
            }
            Message::ReportsChartHover(point) => {
                self.shell.reports.hover_point = point;
            }

            Message::SchedulerLoaded(result) => {
                if !self.authenticated {
                    return Task::none();
                }
                match result {
                    Ok(settings) => self.shell.scheduler.apply_loaded(settings, now),
                    Err(error) => {
                        self.shell.scheduler.apply_load_error(error.clone());
                        return self.show_notice(
                            format!("{}: {error}", i18n::t("app.failed_to_load_schedule_settings")),
                            NoticeKind::Error,
                            Some(Duration::from_secs(6)),
                            now,
                        );
                    }
                }
            }
            Message::SchedulerBackupTimeChanged(value) => {
                self.shell.scheduler.backup_time = value
                    .chars()
                    .filter(|c| c.is_ascii_digit() || *c == ':')
                    .take(5)
                    .collect();
                self.shell.scheduler.clear_status();
            }
            Message::SchedulerReminderTimeChanged(value) => {
                self.shell.scheduler.reminder_time = value
                    .chars()
                    .filter(|c| c.is_ascii_digit() || *c == ':')
                    .take(5)
                    .collect();
                self.shell.scheduler.clear_status();
            }
            Message::SchedulerEscalationTimeChanged(value) => {
                self.shell.scheduler.escalation_time = value
                    .chars()
                    .filter(|c| c.is_ascii_digit() || *c == ':')
                    .take(5)
                    .collect();
                self.shell.scheduler.clear_status();
            }
            Message::SchedulerStepTime(field, delta) => {
                self.shell.scheduler.step_time(field, delta);
            }
            Message::SchedulerOutboxIntervalChanged(value) => {
                self.shell.scheduler.outbox_interval = value
                    .chars()
                    .filter(char::is_ascii_digit)
                    .take(4)
                    .collect();
                self.shell.scheduler.clear_status();
            }
            Message::SchedulerStepOutbox(delta) => {
                self.shell.scheduler.step_outbox(delta);
            }
            Message::SchedulerCardHover(idx, hovered) => {
                self.shell.scheduler.set_card_hover(idx, hovered, now);
            }
            Message::SchedulerReset => {
                if self.shell.scheduler.reset_to_saved() {
                    return self.show_notice(
                        "app.settings_restored",
                        NoticeKind::Success,
                        Some(Duration::from_secs(4)),
                        now,
                    );
                }
            }
            Message::SchedulerSave => {
                if !self.authenticated || self.shell.scheduler.busy() {
                    return Task::none();
                }

                let validated = match self.shell.scheduler.validate() {
                    Ok(settings) => settings,
                    Err(error) => {
                        self.shell
                            .scheduler
                            .set_status(error.clone(), SchedulerStatusKind::Error);
                        return self.show_notice(
                            error,
                            NoticeKind::Error,
                            Some(Duration::from_secs(6)),
                            now,
                        );
                    }
                };

                if self.shell.scheduler.saved.as_ref() == Some(&validated) {
                    self.shell
                        .scheduler
                        .set_status("app.no_changes_to_save", SchedulerStatusKind::Info);
                    return Task::none();
                }

                self.shell.scheduler.saving = true;
                self.shell.notifications.start_live_toast(
                    "scheduler_save",
                    i18n::t("common.scheduler"),
                    i18n::t("app.saving_settings"),
                    now,
                );
                let api = self.api.clone();

                return Task::perform(
                    async move {
                        api.update_task_settings(&validated)
                            .await
                            .map_err(|e| e.to_string())
                    },
                    Message::SchedulerSaved,
                );
            }
            Message::SchedulerSaved(result) => {
                if !self.authenticated {
                    return Task::none();
                }
                match result {
                    Ok(settings) => {
                        self.shell.scheduler.apply_saved(settings);
                        self.shell.notifications.finish_live_toast(
                            "scheduler_save",
                            i18n::t("common.ready"),
                            i18n::t("app.new_schedule_applied"),
                            ToastTone::Success,
                            Duration::from_secs(5),
                            now,
                        );
                    }
                    Err(error) => {
                        self.shell.scheduler.apply_save_error(error.clone());
                        self.shell.notifications.finish_live_toast(
                            "scheduler_save",
                            i18n::t("notifications.error"),
                            format!("{}: {error}", i18n::t("app.failed_to_update_schedule")),
                            ToastTone::Error,
                            Duration::from_secs(6),
                            now,
                        );
                    }
                }
                return Task::none();
            }
            Message::SchedulerBackupsRefresh => {
                if !self.authenticated {
                    return Task::none();
                }
                return self.load_scheduler_backups_task();
            }
            Message::SchedulerBackupsLoaded(result) => {
                self.shell.scheduler.backups_loading = false;
                if !self.authenticated {
                    return Task::none();
                }
                match result {
                    Ok(items) => {
                        self.shell.scheduler.backups = items;
                    }
                    Err(error) => {
                        return self.show_notice(
                            error,
                            NoticeKind::Error,
                            Some(Duration::from_secs(6)),
                            now,
                        );
                    }
                }
            }
            Message::SchedulerBackupCreate => {
                if !self.authenticated
                    || self.shell.scheduler.backup_creating
                    || self.shell.scheduler.backup_restoring
                {
                    return Task::none();
                }
                self.shell.scheduler.backup_creating = true;
                self.shell.notifications.start_live_toast(
                    "backup",
                    i18n::t("common.scheduler"),
                    i18n::t("common.loading"),
                    now,
                );
                let api = self.api.clone();
                return Task::perform(
                    async move { api.create_backup().await.map_err(|e| e.to_string()) },
                    Message::SchedulerBackupCreated,
                );
            }
            Message::SchedulerBackupCreated(result) => {
                self.shell.scheduler.backup_creating = false;
                if !self.authenticated {
                    return Task::none();
                }
                return match result {
                    Ok(file_name) => {
                        self.shell.notifications.finish_live_toast(
                            "backup",
                            i18n::t("common.ready"),
                            i18n::tf("scheduler.backup_created", &[&file_name]),
                            ToastTone::Success,
                            Duration::from_secs(5),
                            now,
                        );
                        self.load_scheduler_backups_task()
                    }
                    Err(error) => {
                        self.shell.notifications.finish_live_toast(
                            "backup",
                            i18n::t("notifications.error"),
                            format!("{}: {error}", i18n::t("scheduler.backup_create_failed")),
                            ToastTone::Error,
                            Duration::from_secs(6),
                            now,
                        );
                        Task::none()
                    }
                };
            }
            Message::SchedulerBackupPickFile => {
                if !self.authenticated
                    || self.shell.scheduler.backup_creating
                    || self.shell.scheduler.backup_restoring
                {
                    return Task::none();
                }
                return Task::perform(
                    async move {
                        let handle = rfd::AsyncFileDialog::new()
                            .set_title(i18n::t("scheduler.backup_choose_file"))
                            .add_filter("PostgreSQL Dump", &["dump"])
                            .pick_file()
                            .await?;
                        let name = handle.file_name();
                        let bytes = handle.read().await;
                        Some((name, bytes))
                    },
                    Message::SchedulerBackupFilePicked,
                );
            }
            Message::SchedulerBackupFilePicked(picked) => {
                if !self.authenticated {
                    return Task::none();
                }
                if let Some((file_name, bytes)) = picked {
                    self.shell.scheduler.pending_restore = Some(PendingBackupRestore::Uploaded {
                        file_name,
                        bytes,
                    });
                }
            }
            Message::SchedulerBackupRequestRestore(file_name) => {
                if !self.authenticated || self.shell.scheduler.backup_restoring {
                    return Task::none();
                }
                self.shell.scheduler.pending_restore = Some(PendingBackupRestore::Stored(file_name));
            }
            Message::SchedulerBackupCancelRestore => {
                if !self.shell.scheduler.backup_restoring {
                    self.shell.scheduler.pending_restore = None;
                }
            }
            Message::SchedulerBackupConfirmRestore => {
                if !self.authenticated || self.shell.scheduler.backup_restoring {
                    return Task::none();
                }
                let Some(target) = self.shell.scheduler.pending_restore.clone() else {
                    return Task::none();
                };
                self.shell.scheduler.backup_restoring = true;
                self.shell.notifications.start_live_toast(
                    "restore",
                    i18n::t("common.scheduler"),
                    i18n::t("common.loading"),
                    now,
                );
                let api = self.api.clone();
                return Task::perform(
                    async move {
                        match target {
                            PendingBackupRestore::Stored(file_name) => {
                                api.restore_backup(&file_name).await.map_err(|e| e.to_string())
                            }
                            PendingBackupRestore::Uploaded { file_name, bytes } => api
                                .restore_backup_from_bytes(file_name, bytes)
                                .await
                                .map_err(|e| e.to_string()),
                        }
                    },
                    Message::SchedulerBackupRestored,
                );
            }
            Message::SchedulerBackupRestored(result) => {
                self.shell.scheduler.backup_restoring = false;
                self.shell.scheduler.pending_restore = None;
                if !self.authenticated {
                    return Task::none();
                }
                return match result {
                    Ok(file_name) => {
                        self.shell.notifications.finish_live_toast(
                            "restore",
                            i18n::t("common.ready"),
                            i18n::tf("scheduler.backup_restored", &[&file_name]),
                            ToastTone::Success,
                            Duration::from_secs(6),
                            now,
                        );
                        self.load_scheduler_backups_task()
                    }
                    Err(error) => {
                        self.shell.notifications.finish_live_toast(
                            "restore",
                            i18n::t("notifications.error"),
                            format!("{}: {error}", i18n::t("scheduler.backup_restore_failed")),
                            ToastTone::Error,
                            Duration::from_secs(7),
                            now,
                        );
                        Task::none()
                    }
                };
            }

            Message::DocumentsRefresh => {
                if self.authenticated {
                    return self.load_documents_task(now);
                }
            }
            Message::DocumentsLoaded(result) => {
                if !self.authenticated {
                    return Task::none();
                }
                match result {
                    Ok(page) => self.shell.documents.apply_page(page, now),
                    Err(error) => {
                        self.shell.documents.apply_error();
                        return self.show_notice(
                            format!("{}: {error}", i18n::t("app.failed_to_load_documents")),
                            NoticeKind::Error,
                            Some(Duration::from_secs(6)),
                            now,
                        );
                    }
                }
            }
            Message::DocumentsFilterSelected(filter) => {
                if self.shell.documents.filter != filter {
                    self.shell.documents.filter = filter;
                    self.shell.documents.page = 0;
                    crate::components::animation::trigger_subtab_anim(
                        &mut self.shell.documents.content_anim,
                        now,
                    );
                }
                return self.load_documents_task(now);
            }
            Message::DocumentsSearchChanged(value) => {
                self.shell.documents.search_text = value;
                self.shell.documents.page = 0;
                return self.load_documents_task(now);
            }
            Message::DocumentsToggleFieldDropdown => {
                self.shell.documents.field_dropdown_open =
                    !self.shell.documents.field_dropdown_open;
            }
            Message::DocumentsFieldSelected(field) => {
                self.shell.documents.search_field = field;
                self.shell.documents.field_dropdown_open = false;
            }
            Message::DocumentsPageSelected(page) => {
                self.shell.documents.page = page;
                return self.load_documents_task(now);
            }
            Message::DocumentDownload {
                key,
                url,
                file_name,
            } => {
                if !self.authenticated || self.shell.documents.downloading.contains(&key) {
                    return Task::none();
                }
                self.shell.documents.downloading.insert(key.clone());
                self.start_live("document", "common.download", file_name.clone(), now);
                let api = self.api.clone();

                return Task::perform(
                    async move {
                        let outcome = match api.download_document(&url).await {
                            Ok(bytes) => documents::save_downloaded_file(file_name, bytes).await,
                            Err(error) => Err(error.to_string()),
                        };
                        (key, outcome)
                    },
                    |(k, res)| Message::DocumentDownloaded(k, res),
                );
            }
            Message::DocumentDownloaded(key, result) => {
                self.shell.documents.downloading.remove(&key);
                if !self.authenticated {
                    return Task::none();
                }
                match result {
                    Ok(Some(saved_name)) => {
                        self.finish_live_ok(
                            "document",
                            format!("{}: {saved_name}", i18n::t("app.document_saved")),
                            now,
                        );
                    }
                    Ok(None) => {
                        self.shell.notifications.dismiss_live_toast("document", now);
                    }
                    Err(error) => {
                        self.finish_live_err(
                            "document",
                            format!("{}: {error}", i18n::t("app.failed_to_download_document")),
                            now,
                        );
                    }
                }
            }
            Message::DocumentOpen {
                key,
                url,
                file_name,
            } => {
                if !self.authenticated || self.shell.documents.downloading.contains(&key) {
                    return Task::none();
                }
                self.shell.documents.downloading.insert(key.clone());
                let api = self.api.clone();
                return Task::perform(
                    async move {
                        let outcome = match api.download_document(&url).await {
                            Ok(bytes) => {
                                let safe_name = std::path::Path::new(&file_name)
                                    .file_name()
                                    .and_then(|n| n.to_str())
                                    .filter(|s| !s.is_empty())
                                    .unwrap_or("document.bin");
                                let dir = std::env::temp_dir().join("Corevia_Open");
                                match std::fs::create_dir_all(&dir) {
                                    Ok(()) => {
                                        let path = dir.join(safe_name);
                                        match std::fs::write(&path, bytes) {
                                            Ok(()) => {
                                                native_platform::open_with_default_app(&path);
                                                Ok(safe_name.to_string())
                                            }
                                            Err(e) => Err(e.to_string()),
                                        }
                                    }
                                    Err(e) => Err(e.to_string()),
                                }
                            }
                            Err(e) => Err(e.to_string()),
                        };
                        (key, outcome)
                    },
                    |(k, res)| Message::DocumentOpened { key: k, result: res },
                );
            }
            Message::DocumentOpened { key, result } => {
                self.shell.documents.downloading.remove(&key);
                if let Err(error) = result {
                    return self.show_notice(
                        format!("{}: {error}", i18n::t("app.failed_to_download_document")),
                        NoticeKind::Error,
                        Some(Duration::from_secs(6)),
                        now,
                    );
                }
            }

            Message::PaymentsRefresh => {
                if self.authenticated && self.shell.session.can_view_finance {
                    return self.load_debtors_task(None, now);
                }
            }
            Message::PaymentsPageSelected(page) => {
                self.shell.payments.page = page;
                if self.authenticated && self.shell.session.can_view_finance {
                    return self.load_debtors_task(None, now);
                }
            }
            Message::PaymentsLoaded(refresh_invoice_id, result) => {
                if !self.authenticated {
                    return Task::none();
                }
                match result {
                    Ok(list) => {
                        self.shell.payments.apply_loaded(list, now);
                        if let Some(inv_id) = refresh_invoice_id
                            && self.shell.payments.detail_open {
                                if let Some(updated) = self
                                    .shell
                                    .payments
                                    .debtors
                                    .iter()
                                    .find(|d| d.invoice_id == inv_id)
                                    .cloned()
                                {
                                    self.shell.payments.due_date_input = updated.due_date.clone();
                                    self.shell.payments.selected_invoice = Some(updated.clone());
                                    return self.load_invoice_extras_task(&updated);
                                } else {
                                    self.shell.payments.close_invoice(now);
                                }
                            }
                    }
                    Err(error) => {
                        self.shell.payments.apply_error();
                        return self.show_notice(
                            format!("{}: {error}", i18n::t("app.failed_to_load_receivables")),
                            NoticeKind::Error,
                            Some(Duration::from_secs(6)),
                            now,
                        );
                    }
                }
            }
            Message::PaymentsSearchChanged(value) => {
                self.shell.payments.search_text = value;
                self.shell.payments.page = 0;
                if self.authenticated && self.shell.session.can_view_finance {
                    return self.load_debtors_task(None, now);
                }
            }
            Message::PaymentsToggleFieldDropdown => {
                self.shell.payments.field_dropdown_open = !self.shell.payments.field_dropdown_open;
            }
            Message::PaymentsFieldSelected(field) => {
                self.shell.payments.search_field = field;
                self.shell.payments.field_dropdown_open = false;
                self.shell.payments.page = 0;
                if self.authenticated && self.shell.session.can_view_finance {
                    return self.load_debtors_task(None, now);
                }
            }
            Message::PaymentsFilterSelected(filter) => {
                if self.shell.payments.filter != filter {
                    self.shell.payments.filter = filter;
                    self.shell.payments.page = 0;
                    crate::components::animation::trigger_subtab_anim(
                        &mut self.shell.payments.content_anim,
                        now,
                    );
                }
                if self.authenticated && self.shell.session.can_view_finance {
                    return self.load_debtors_task(None, now);
                }
            }
            Message::PaymentOpenInvoice(invoice_id) => {
                if !self.authenticated {
                    return Task::none();
                }
                if let Some(debtor) = self
                    .shell
                    .payments
                    .debtors
                    .iter()
                    .find(|d| d.invoice_id == invoice_id)
                    .cloned()
                {
                    self.shell.payments.open_invoice(debtor.clone(), now);
                    return self.load_invoice_extras_task(&debtor);
                }
            }
            Message::PaymentCloseInvoice => {
                self.shell.payments.close_invoice(now);
            }
            Message::PaymentAdvanceLoaded(invoice_id, result) => {
                if !self.authenticated {
                    return Task::none();
                }
                let matches_open = self
                    .shell
                    .payments
                    .selected_invoice
                    .as_ref()
                    .is_some_and(|inv| inv.invoice_id == invoice_id);
                if !matches_open {
                    return Task::none();
                }
                self.shell.payments.selected_advance = result.unwrap_or(0.0);
            }
            Message::PaymentHistoryLoaded(invoice_id, result) => {
                if !self.authenticated {
                    return Task::none();
                }
                let matches_open = self
                    .shell
                    .payments
                    .selected_invoice
                    .as_ref()
                    .is_some_and(|inv| inv.invoice_id == invoice_id);
                if !matches_open {
                    return Task::none();
                }
                self.shell.payments.history_loading = false;
                match result {
                    Ok(list) => {
                        self.shell.payments.history = list;
                        self.shell.payments.history_error.clear();
                    }
                    Err(error) => {
                        self.shell.payments.history.clear();
                        self.shell.payments.history_error = error;
                    }
                }
            }
            Message::PaymentDueDateInput(value) => {
                self.shell.payments.due_date_input = value
                    .chars()
                    .filter(|c| c.is_ascii_digit() || *c == '-')
                    .take(10)
                    .collect();
            }
            Message::PaymentSaveDueDate => {
                if !self.authenticated || self.shell.payments.due_busy {
                    return Task::none();
                }
                let Some(inv) = self.shell.payments.selected_invoice.as_ref() else {
                    return Task::none();
                };
                let invoice_id = inv.invoice_id.clone();
                let invoice_date = inv.invoice_date.clone();
                let raw = self.shell.payments.due_date_input.trim().to_string();

                let validated = match validate_due_date(Some(&raw), &invoice_date) {
                    Ok(v) => v,
                    Err(error) => {
                        return self.show_notice(
                            error,
                            NoticeKind::Error,
                            Some(Duration::from_secs(6)),
                            now,
                        );
                    }
                };
                let had_value = validated.is_some();

                self.shell.payments.due_busy = true;
                self.shell.payments.active_calendar = None;
                self.start_live("payment", "common.save", "", now);
                let api = self.api.clone();

                return Task::perform(
                    async move {
                        let res = api
                            .update_invoice_due_date(&invoice_id, validated.as_deref())
                            .await
                            .map_err(|e| e.to_string());
                        (invoice_id, had_value, res)
                    },
                    |(id, had, res)| Message::PaymentDueDateSaved(id, had, res),
                );
            }
            Message::PaymentDuePresetDays(days) => {
                let secs = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs() as i64)
                    .unwrap_or(0);
                let z = (secs / 86_400) + days + 719_468;
                let era = z.div_euclid(146_097);
                let doe = z.rem_euclid(146_097);
                let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
                let y = yoe + era * 400;
                let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
                let mp = (5 * doy + 2) / 153;
                let d = doy - (153 * mp + 2) / 5 + 1;
                let m = if mp < 10 { mp + 3 } else { mp - 9 };
                let y = if m <= 2 { y + 1 } else { y };
                self.shell.payments.due_date_input = format!("{y:04}-{m:02}-{d:02}");
                self.shell.payments.active_calendar = None;
            }
            Message::PaymentDuePresetEndOfMonth => {
                let secs = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs() as i64)
                    .unwrap_or(0);
                let z = (secs / 86_400) + 719_468;
                let era = z.div_euclid(146_097);
                let doe = z.rem_euclid(146_097);
                let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
                let y = yoe + era * 400;
                let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
                let mp = (5 * doy + 2) / 153;
                let m = if mp < 10 { mp + 3 } else { mp - 9 };
                let y = if m <= 2 { y + 1 } else { y };
                let leap = (y % 4 == 0 && y % 100 != 0) || (y % 400 == 0);
                let last_day = match m {
                    2 => if leap { 29 } else { 28 },
                    4 | 6 | 9 | 11 => 30,
                    _ => 31,
                };
                self.shell.payments.due_date_input = format!("{y:04}-{m:02}-{last_day:02}");
                self.shell.payments.active_calendar = None;
            }
            Message::PaymentClearDueDate => {
                if !self.authenticated || self.shell.payments.due_busy {
                    return Task::none();
                }
                let Some(inv) = self.shell.payments.selected_invoice.as_ref() else {
                    return Task::none();
                };
                let invoice_id = inv.invoice_id.clone();

                self.shell.payments.due_busy = true;
                self.shell.payments.active_calendar = None;
                self.start_live("payment", "common.save", "", now);
                let api = self.api.clone();

                return Task::perform(
                    async move {
                        let res = api
                            .update_invoice_due_date(&invoice_id, None)
                            .await
                            .map_err(|e| e.to_string());
                        (invoice_id, false, res)
                    },
                    |(id, had, res)| Message::PaymentDueDateSaved(id, had, res),
                );
            }
            Message::PaymentDueDateSaved(invoice_id, had_value, result) => {
                self.shell.payments.due_busy = false;
                if !self.authenticated {
                    return Task::none();
                }
                match result {
                    Ok(()) => {
                        let msg = if had_value {
                            "app.due_date_updated"
                        } else {
                            "app.due_date_cleared"
                        };
                        self.finish_live_ok("payment", i18n::t(msg), now);
                        return self.load_debtors_task(Some(invoice_id), now);
                    }
                    Err(error) => self.finish_live_err("payment", error, now),
                }
            }
            Message::PaymentOpenCreate => {
                if self.authenticated && self.shell.session.can_view_finance {
                    self.shell.payments.open_create(now);
                }
            }
            Message::PaymentCloseCreate => {
                self.shell.payments.close_create(now);
            }
            Message::TaskDuePresetDays(days) => {
                let secs = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs() as i64)
                    .unwrap_or(0);
                let z = (secs / 86_400) + days + 719_468;
                let era = z.div_euclid(146_097);
                let doe = z.rem_euclid(146_097);
                let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
                let y = yoe + era * 400;
                let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
                let mp = (5 * doy + 2) / 153;
                let d = doy - (153 * mp + 2) / 5 + 1;
                let m = if mp < 10 { mp + 3 } else { mp - 9 };
                let y = if m <= 2 { y + 1 } else { y };
                self.shell.tasks.create_due = format!("{y:04}-{m:02}-{d:02}");
            }
            Message::TaskDuePresetEndOfMonth => {
                let secs = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs() as i64)
                    .unwrap_or(0);
                let z = (secs / 86_400) + 719_468;
                let era = z.div_euclid(146_097);
                let doe = z.rem_euclid(146_097);
                let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
                let y = yoe + era * 400;
                let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
                let mp = (5 * doy + 2) / 153;
                let m = if mp < 10 { mp + 3 } else { mp - 9 };
                let y = if m <= 2 { y + 1 } else { y };
                let leap = (y % 4 == 0 && y % 100 != 0) || (y % 400 == 0);
                let last_day = match m {
                    2 => if leap { 29 } else { 28 },
                    4 | 6 | 9 | 11 => 30,
                    _ => 31,
                };
                self.shell.tasks.create_due = format!("{y:04}-{m:02}-{last_day:02}");
            }
            Message::PaymentCreateAmountChanged(value) => {
                if value.ends_with('=')
                    && let Some(val) = corevia_core::search::eval_price_expr(&value)
                {
                    self.shell.payments.create_amount = format!("{val:.2}");
                } else {
                    self.shell.payments.create_amount = value
                        .chars()
                        .filter(|c| {
                            c.is_ascii_digit()
                                || matches!(*c, '.' | ',' | '+' | '-' | '*' | '/' | '=')
                        })
                        .take(24)
                        .collect();
                }
                self.shell.payments.create_error.clear();
            }
            Message::PaymentCreatePaidAtChanged(value) => {
                self.shell.payments.create_paid_at = value
                    .chars()
                    .filter(|c| c.is_ascii_digit() || *c == '-')
                    .take(10)
                    .collect();
                self.shell.payments.create_error.clear();
            }
            Message::PaymentCreateToggleMethod => {
                self.shell.payments.create_method_open = !self.shell.payments.create_method_open;
            }
            Message::PaymentCreateMethodSelected(code) => {
                self.shell.payments.create_method = code;
                self.shell.payments.create_method_open = false;
                self.shell.payments.create_error.clear();
            }
            Message::PaymentCreateReferenceChanged(value) => {
                self.shell.payments.create_reference = value.chars().take(200).collect();
            }
            Message::PaymentCreateNoteChanged(value) => {
                self.shell.payments.create_note = value.chars().take(4000).collect();
            }
            Message::PaymentCreateSubmit => {
                if !self.authenticated || self.shell.payments.create_busy {
                    return Task::none();
                }
                let Some(inv) = self.shell.payments.selected_invoice.as_ref() else {
                    return Task::none();
                };
                let invoice_id = inv.invoice_id.clone();
                let input = self.shell.payments.create_input();

                self.shell.payments.create_busy = true;
                self.shell.payments.create_error.clear();
                self.shell.payments.create_method_open = false;
                self.shell.payments.active_calendar = None;
                self.start_live("payment", "payments.record_payment", "", now);
                let api = self.api.clone();

                return Task::perform(
                    async move {
                        let res = api
                            .register_payment(&invoice_id, &input)
                            .await
                            .map_err(|e| e.to_string());
                        (invoice_id, res)
                    },
                    |(id, res)| Message::PaymentCreated(id, res),
                );
            }
            Message::PaymentCreated(invoice_id, result) => {
                self.shell.payments.create_busy = false;
                if !self.authenticated {
                    return Task::none();
                }
                match result {
                    Ok(outcome) => {
                        self.shell.payments.close_create(now);
                        if !self.settings.reduced_motion {
                            self.celebrate_since = Some(now);
                        }
                        let msg = if outcome.advance_amount > 0.0 {
                            format!(
                                "{}: {}", i18n::t("app.payment_recorded_credited_to_client_advance"),
                                format_price(outcome.advance_amount, &outcome.currency)
                            )
                        } else {
                            i18n::t("app.payment_recorded").to_string()
                        };
                        self.finish_live_ok("payment", msg, now);
                        return self.load_debtors_task(Some(invoice_id), now);
                    }
                    Err(error) => {
                        self.shell.payments.create_error = error.clone();
                        self.finish_live_err("payment", error, now);
                    }
                }
            }
            Message::PaymentOpenRedeem => {
                if self.authenticated && self.shell.session.can_view_finance {
                    self.shell.payments.open_redeem(now);
                }
            }
            Message::PaymentCloseRedeem => {
                self.shell.payments.close_redeem(now);
            }
            Message::PaymentConfirmRedeem => {
                if !self.authenticated || self.shell.payments.redeem_busy {
                    return Task::none();
                }
                let Some(inv) = self.shell.payments.selected_invoice.as_ref() else {
                    return Task::none();
                };
                let invoice_id = inv.invoice_id.clone();

                self.shell.payments.redeem_busy = true;
                self.start_live("payment", "payments.apply_advance", "", now);
                let api = self.api.clone();

                return Task::perform(
                    async move {
                        let res = api
                            .redeem_advance(&invoice_id)
                            .await
                            .map_err(|e| e.to_string());
                        (invoice_id, res)
                    },
                    |(id, res)| Message::PaymentRedeemed(id, res),
                );
            }
            Message::PaymentRedeemed(invoice_id, result) => {
                self.shell.payments.redeem_busy = false;
                if !self.authenticated {
                    return Task::none();
                }
                match result {
                    Ok(outcome) => {
                        self.shell.payments.close_redeem(now);
                        self.finish_live_ok(
                            "payment",
                            format!(
                                "{}: {}", i18n::t("app.applied_from_advance"),
                                format_price(outcome.amount, &outcome.currency)
                            ),
                            now,
                        );
                        return self.load_debtors_task(Some(invoice_id), now);
                    }
                    Err(error) => self.finish_live_err("payment", error, now),
                }
            }
            Message::PaymentOpenVoid(payment_id) => {
                if self.authenticated && self.shell.session.can_view_finance {
                    self.shell.payments.open_void(&payment_id, now);
                }
            }
            Message::PaymentCloseVoid => {
                self.shell.payments.close_void(now);
            }
            Message::PaymentVoidReasonChanged(value) => {
                self.shell.payments.void_reason = value.chars().take(4000).collect();
            }
            Message::PaymentConfirmVoid => {
                if !self.authenticated || self.shell.payments.void_busy {
                    return Task::none();
                }
                let payment_id = self.shell.payments.void_payment_id.clone();
                if payment_id.is_empty() {
                    return Task::none();
                }
                let invoice_id = self
                    .shell
                    .payments
                    .selected_invoice
                    .as_ref()
                    .map(|inv| inv.invoice_id.clone())
                    .unwrap_or_default();
                let reason = self.shell.payments.void_reason.clone();

                self.shell.payments.void_busy = true;
                self.start_live("payment", "payments.void_payment", "", now);
                let api = self.api.clone();

                return Task::perform(
                    async move {
                        let res = api
                            .void_payment(&payment_id, Some(&reason))
                            .await
                            .map_err(|e| e.to_string());
                        (invoice_id, res)
                    },
                    |(id, res)| Message::PaymentVoided(id, res),
                );
            }
            Message::PaymentVoided(invoice_id, result) => {
                self.shell.payments.void_busy = false;
                if !self.authenticated {
                    return Task::none();
                }
                match result {
                    Ok(()) => {
                        self.shell.payments.close_void(now);
                        self.finish_live_ok("payment", i18n::t("app.payment_voided"), now);
                        let target = if invoice_id.is_empty() {
                            None
                        } else {
                            Some(invoice_id)
                        };
                        return self.load_debtors_task(target, now);
                    }
                    Err(error) => self.finish_live_err("payment", error, now),
                }
            }
            Message::PaymentToggleCalendar(target) => {
                self.shell.payments.toggle_calendar(target);
            }
            Message::PaymentCalYear(delta) => {
                self.shell.payments.cal_step_year(delta);
            }
            Message::PaymentCalMonth(delta) => {
                self.shell.payments.cal_step_month(delta);
            }
            Message::PaymentCalDay(day) => {
                self.shell.payments.cal_pick_day(day);
            }

            Message::ProductsRefresh => {
                if self.authenticated {
                    return self.load_products_task(now);
                }
            }
            Message::ProductsLoaded(result) => {
                if !self.authenticated {
                    return Task::none();
                }
                match result {
                    Ok(page) => self.shell.products.apply_page(page, now),
                    Err(error) => {
                        self.shell.products.apply_error();
                        return self.show_notice(
                            format!("{}: {error}", i18n::t("app.failed_to_load_products")),
                            NoticeKind::Error,
                            Some(Duration::from_secs(6)),
                            now,
                        );
                    }
                }
            }
            Message::ProductsSearchChanged(value) => {
                self.shell.products.search_text = value;
                self.shell.products.page = 0;
                return self.load_products_task(now);
            }
            Message::ProductsToggleFieldDropdown => {
                self.shell.products.field_dropdown_open = !self.shell.products.field_dropdown_open;
                self.shell.products.sort_dropdown_open = false;
            }
            Message::ProductsFieldSelected(field) => {
                self.shell.products.search_field = field;
                self.shell.products.field_dropdown_open = false;
                self.shell.products.page = 0;
                return self.load_products_task(now);
            }
            Message::ProductsToggleSortDropdown => {
                self.shell.products.sort_dropdown_open = !self.shell.products.sort_dropdown_open;
                self.shell.products.field_dropdown_open = false;
            }
            Message::ProductsSortSelected(sort) => {
                self.shell.products.sort = sort;
                self.shell.products.sort_dropdown_open = false;
                self.shell.products.page = 0;
                return self.load_products_task(now);
            }
            Message::ProductsPageSelected(page) => {
                self.shell.products.page = page;
                return self.load_products_task(now);
            }
            Message::ProductOpenCreate => {
                if self.authenticated && self.shell.session.can_view_finance {
                    self.shell.products.open_create(now);
                }
            }
            Message::ProductCloseCreate => {
                self.shell.products.close_create(now);
            }
            Message::ProductCreateNameChanged(value) => {
                self.shell.products.create_name = value.chars().take(255).collect();
                self.shell.products.create_error.clear();
            }
            Message::ProductCreateSkuChanged(value) => {
                self.shell.products.create_sku = value.chars().take(255).collect();
                self.shell.products.create_error.clear();
            }
            Message::ProductCreatePriceChanged(value) => {
                self.shell.products.create_price = value
                    .chars()
                    .filter(|c| c.is_ascii_digit() || *c == '.' || *c == ',')
                    .take(20)
                    .collect();
                self.shell.products.create_error.clear();
            }
            Message::ProductCreateCurrencyChanged(value) => {
                self.shell.products.create_currency = value
                    .chars()
                    .filter(char::is_ascii_alphabetic)
                    .take(3)
                    .collect::<String>()
                    .to_uppercase();
                self.shell.products.create_error.clear();
            }
            Message::ProductCreateCategoryChanged(value) => {
                self.shell.products.create_category = value.chars().take(100).collect();
            }
            Message::ProductCreateDescriptionChanged(value) => {
                self.shell.products.create_description = value.chars().take(4000).collect();
            }
            Message::ProductCreateSubmit => {
                if !self.authenticated
                    || !self.shell.session.can_view_finance
                    || self.shell.products.create_busy
                {
                    return Task::none();
                }
                let input = self.shell.products.create_input();
                let name = input.name.clone();
                self.shell.products.create_busy = true;
                self.shell.products.create_error.clear();
                self.start_live("product", "common.create", name, now);
                let api = self.api.clone();

                return Task::perform(
                    async move { api.create_product(&input).await.map_err(|e| e.to_string()) },
                    Message::ProductCreated,
                );
            }
            Message::ProductCreated(result) => {
                self.shell.products.create_busy = false;
                if !self.authenticated {
                    return Task::none();
                }
                match result {
                    Ok(product) => {
                        self.shell.products.items.push(product);
                        self.shell.products.bump_version();
                        self.shell.products.close_create(now);
                        self.finish_live_ok("product", i18n::t("app.product_created"), now);
                    }
                    Err(error) => {
                        self.shell.products.create_error = error.clone();
                        self.finish_live_err("product", error, now);
                    }
                }
            }
            Message::ProductOpenDetail(id) => {
                if !self.authenticated {
                    return Task::none();
                }
                if let Some(product) = self
                    .shell
                    .products
                    .items
                    .iter()
                    .find(|p| p.id == id)
                    .cloned()
                {
                    self.shell.products.open_detail(product, now);
                }
            }
            Message::ProductCloseDetail => {
                self.shell.products.close_detail(now);
            }
            Message::ProductStartEdit => {
                if self.authenticated && self.shell.session.can_view_finance {
                    self.shell.products.start_edit();
                }
            }
            Message::ProductCancelEdit => {
                self.shell.products.cancel_edit();
            }
            Message::ProductEditNameChanged(value) => {
                self.shell.products.edit_name = value.chars().take(255).collect();
                self.shell.products.edit_error.clear();
            }
            Message::ProductEditSkuChanged(value) => {
                self.shell.products.edit_sku = value.chars().take(255).collect();
                self.shell.products.edit_error.clear();
            }
            Message::ProductEditPriceChanged(value) => {
                self.shell.products.edit_price = value
                    .chars()
                    .filter(|c| c.is_ascii_digit() || *c == '.' || *c == ',')
                    .take(20)
                    .collect();
                self.shell.products.edit_error.clear();
            }
            Message::ProductEditCurrencyChanged(value) => {
                self.shell.products.edit_currency = value
                    .chars()
                    .filter(char::is_ascii_alphabetic)
                    .take(3)
                    .collect::<String>()
                    .to_uppercase();
                self.shell.products.edit_error.clear();
            }
            Message::ProductEditCategoryChanged(value) => {
                self.shell.products.edit_category = value.chars().take(100).collect();
            }
            Message::ProductEditDescriptionChanged(value) => {
                self.shell.products.edit_description = value.chars().take(4000).collect();
            }
            Message::ProductSaveEdit => {
                if !self.authenticated
                    || !self.shell.session.can_view_finance
                    || self.shell.products.edit_busy
                {
                    return Task::none();
                }
                let Some(selected) = self.shell.products.selected.as_ref() else {
                    return Task::none();
                };
                let id = selected.id.clone();
                let name = selected.name.clone();
                let input = self.shell.products.edit_input();
                self.shell.products.edit_busy = true;
                self.shell.products.edit_error.clear();
                self.start_live("product", "common.save", name, now);
                let api = self.api.clone();

                return Task::perform(
                    async move {
                        api.update_product(&id, &input)
                            .await
                            .map_err(|e| e.to_string())
                    },
                    Message::ProductSaved,
                );
            }
            Message::ProductSaved(result) => {
                self.shell.products.edit_busy = false;
                if !self.authenticated {
                    return Task::none();
                }
                match result {
                    Ok(updated) => {
                        if let Some(slot) = self
                            .shell
                            .products
                            .items
                            .iter_mut()
                            .find(|p| p.id == updated.id)
                        {
                            *slot = updated.clone();
                        }
                        self.shell.products.selected = Some(updated);
                        self.shell.products.editing = false;
                        self.shell.products.edit_error.clear();
                        self.finish_live_ok("product", i18n::t("app.product_saved"), now);
                    }
                    Err(error) => {
                        self.shell.products.edit_error = error.clone();
                        self.finish_live_err("product", error, now);
                    }
                }
            }
            Message::ProductOpenDelete => {
                if self.authenticated && self.shell.session.can_administer {
                    self.shell.products.open_delete(now);
                }
            }
            Message::ProductCloseDelete => {
                self.shell.products.close_delete(now);
            }
            Message::ProductConfirmDelete => {
                if !self.authenticated
                    || !self.shell.session.can_administer
                    || self.shell.products.delete_busy
                {
                    return Task::none();
                }
                let Some(selected) = self.shell.products.selected.as_ref() else {
                    return Task::none();
                };
                let id = selected.id.clone();
                let name = selected.name.clone();
                self.shell.products.delete_busy = true;
                self.start_live("product", "common.delete", name, now);
                let api = self.api.clone();

                return Task::perform(
                    async move {
                        let res = api.delete_product(&id).await.map_err(|e| e.to_string());
                        (id, res)
                    },
                    |(id, res)| Message::ProductDeleted(id, res),
                );
            }
            Message::ProductDeleted(id, result) => {
                self.shell.products.delete_busy = false;
                if !self.authenticated {
                    return Task::none();
                }
                match result {
                    Ok(()) => {
                        self.shell.products.items.retain(|p| p.id != id);
                        self.shell.products.bump_version();
                        self.shell.products.close_detail(now);
                        self.finish_live_ok("product", i18n::t("app.product_deleted"), now);
                    }
                    Err(error) => {
                        self.shell.products.close_delete(now);
                        self.finish_live_err(
                            "product",
                            format!("{}: {error}", i18n::t("app.failed_to_delete_product")),
                            now,
                        );
                    }
                }
            }

            Message::CompaniesRefresh => {
                if self.authenticated {
                    return self.load_companies_task(now);
                }
            }
            Message::CompaniesLoaded(result) => {
                if !self.authenticated {
                    return Task::none();
                }
                match result {
                    Ok(page) => self.shell.companies.apply_page(page, now),
                    Err(error) => {
                        self.shell.companies.apply_error();
                        return self.show_notice(
                            format!("{}: {error}", i18n::t("common.failed_to_load_companies")),
                            NoticeKind::Error,
                            Some(Duration::from_secs(6)),
                            now,
                        );
                    }
                }
            }
            Message::CompaniesSearchChanged(value) => {
                self.shell.companies.search_text = value;
                self.shell.companies.page = 0;
                return self.load_companies_task(now);
            }
            Message::CompaniesToggleFieldDropdown => {
                self.shell.companies.field_dropdown_open =
                    !self.shell.companies.field_dropdown_open;
                self.shell.companies.sort_dropdown_open = false;
            }
            Message::CompaniesFieldSelected(field) => {
                self.shell.companies.search_field = field;
                self.shell.companies.field_dropdown_open = false;
                self.shell.companies.page = 0;
                return self.load_companies_task(now);
            }
            Message::CompaniesToggleSortDropdown => {
                self.shell.companies.sort_dropdown_open =
                    !self.shell.companies.sort_dropdown_open;
                self.shell.companies.field_dropdown_open = false;
            }
            Message::CompaniesSortSelected(sort) => {
                self.shell.companies.sort = sort;
                self.shell.companies.sort_dropdown_open = false;
                self.shell.companies.page = 0;
                return self.load_companies_task(now);
            }
            Message::CompaniesPageSelected(page) => {
                self.shell.companies.page = page;
                return self.load_companies_task(now);
            }
            Message::CompanyOpenCreate => {
                if self.authenticated && self.shell.session.can_administer {
                    self.shell.companies.open_create(now);
                }
            }
            Message::CompanyCloseCreate => {
                self.shell.companies.close_create(now);
            }
            Message::CompanyCreateFieldChanged(field, value) => {
                Companies::set_field(&mut self.shell.companies.create_form, field, value);
                self.shell.companies.create_error.clear();
            }
            Message::CompanyCreateSubmit => {
                if !self.authenticated
                    || !self.shell.session.can_administer
                    || self.shell.companies.create_busy
                {
                    return Task::none();
                }
                let input = self.shell.companies.create_form.clone();
                let name = input.name.clone();
                self.shell.companies.create_busy = true;
                self.shell.companies.create_error.clear();
                self.start_live("company", "common.create", name, now);
                let api = self.api.clone();

                return Task::perform(
                    async move { api.create_company(&input).await.map_err(|e| e.to_string()) },
                    Message::CompanyCreated,
                );
            }
            Message::CompanyCreated(result) => {
                self.shell.companies.create_busy = false;
                if !self.authenticated {
                    return Task::none();
                }
                match result {
                    Ok(company) => {
                        let name = company.name.clone();
                        self.shell.companies.items.push(company);
                        self.shell.companies.bump_version();
                        self.shell.companies.close_create(now);
                        self.finish_live_ok(
                            "company",
                            format!("{}: {name}", i18n::t("app.company_created")),
                            now,
                        );
                    }
                    Err(error) => {
                        self.shell.companies.create_error = error.clone();
                        self.finish_live_err("company", error, now);
                    }
                }
            }
            Message::CompanyOpenDetail(id) => {
                if !self.authenticated {
                    return Task::none();
                }
                if let Some(company) = self
                    .shell
                    .companies
                    .items
                    .iter()
                    .find(|c| c.id == id)
                    .cloned()
                {
                    self.shell.companies.open_detail(company, now);
                }
            }
            Message::CompanyCloseDetail => {
                self.shell.companies.close_detail(now);
            }
            Message::CompanyStartEdit => {
                if self.authenticated && self.shell.session.can_view_finance {
                    self.shell.companies.start_edit();
                }
            }
            Message::CompanyCancelEdit => {
                self.shell.companies.cancel_edit();
            }
            Message::CompanyEditFieldChanged(field, value) => {
                Companies::set_field(&mut self.shell.companies.edit_form, field, value);
                self.shell.companies.edit_error.clear();
            }
            Message::CompanySaveEdit => {
                if !self.authenticated
                    || !self.shell.session.can_view_finance
                    || self.shell.companies.edit_busy
                {
                    return Task::none();
                }
                let Some(selected) = self.shell.companies.selected.as_ref() else {
                    return Task::none();
                };
                let id = selected.id.clone();
                let name = selected.name.clone();
                let input = self.shell.companies.edit_form.clone();
                self.shell.companies.edit_busy = true;
                self.shell.companies.edit_error.clear();
                self.start_live("company", "common.save", name, now);
                let api = self.api.clone();

                return Task::perform(
                    async move {
                        api.update_company(&id, &input)
                            .await
                            .map_err(|e| e.to_string())
                    },
                    Message::CompanySaved,
                );
            }
            Message::CompanySaved(result) => {
                self.shell.companies.edit_busy = false;
                if !self.authenticated {
                    return Task::none();
                }
                match result {
                    Ok(updated) => {
                        if let Some(slot) = self
                            .shell
                            .companies
                            .items
                            .iter_mut()
                            .find(|c| c.id == updated.id)
                        {
                            *slot = updated.clone();
                        }
                        self.shell.companies.selected = Some(updated);
                        self.shell.companies.editing = false;
                        self.shell.companies.edit_error.clear();
                        self.finish_live_ok("company", i18n::t("app.company_details_saved"), now);
                    }
                    Err(error) => {
                        self.shell.companies.edit_error = error.clone();
                        self.finish_live_err("company", error, now);
                    }
                }
            }
            Message::CompanyOpenDelete => {
                if self.authenticated && self.shell.session.can_administer {
                    self.shell.companies.open_delete(now);
                }
            }
            Message::CompanyCloseDelete => {
                self.shell.companies.close_delete(now);
            }
            Message::CompanyConfirmDelete => {
                if !self.authenticated
                    || !self.shell.session.can_administer
                    || self.shell.companies.delete_busy
                {
                    return Task::none();
                }
                let Some(selected) = self.shell.companies.selected.as_ref() else {
                    return Task::none();
                };
                let id = selected.id.clone();
                let name = selected.name.clone();
                self.shell.companies.delete_busy = true;
                self.start_live("company", "common.delete", name, now);
                let api = self.api.clone();

                return Task::perform(
                    async move {
                        let res = api.delete_company(&id).await.map_err(|e| e.to_string());
                        (id, res)
                    },
                    |(id, res)| Message::CompanyDeleted(id, res),
                );
            }
            Message::CompanyDeleted(id, result) => {
                self.shell.companies.delete_busy = false;
                if !self.authenticated {
                    return Task::none();
                }
                match result {
                    Ok(()) => {
                        self.shell.companies.items.retain(|c| c.id != id);
                        self.shell.companies.bump_version();
                        self.shell.companies.close_detail(now);
                        self.finish_live_ok("company", i18n::t("app.company_deleted"), now);
                    }
                    Err(error) => {
                        self.shell.companies.close_delete(now);
                        self.finish_live_err(
                            "company",
                            format!("{}: {error}", i18n::t("app.failed_to_delete_company")),
                            now,
                        );
                    }
                }
            }

            Message::ClientsRefresh => {
                if self.authenticated {
                    return self.load_clients_task(now);
                }
            }
            Message::ClientsLoaded(result) => {
                if !self.authenticated {
                    return Task::none();
                }
                match result {
                    Ok(page) => self.shell.clients.apply_page(page, now),
                    Err(error) => {
                        self.shell.clients.apply_error();
                        return self.show_notice(
                            format!("{}: {error}", i18n::t("app.failed_to_load_clients")),
                            NoticeKind::Error,
                            Some(Duration::from_secs(6)),
                            now,
                        );
                    }
                }
            }
            Message::ClientsSearchChanged(value) => {
                self.shell.clients.search_text = value;
                self.shell.clients.page = 0;
                return self.load_clients_task(now);
            }
            Message::ClientsResetFilters => {
                self.shell.clients.search_text.clear();
                self.shell.clients.search_field = corevia_core::clients::ClientSearchField::All;
                self.shell.clients.page = 0;
                return self.load_clients_task(now);
            }
            Message::ClientOpenQuickView(id) => {
                self.shell.clients.open_quick_view(id, now);
            }
            Message::ClientCloseQuickView => {
                self.shell.clients.close_quick_view(now);
            }
            Message::ClientsToggleFieldDropdown => {
                self.shell.clients.field_dropdown_open = !self.shell.clients.field_dropdown_open;
                self.shell.clients.sort_dropdown_open = false;
            }
            Message::ClientsFieldSelected(field) => {
                self.shell.clients.search_field = field;
                self.shell.clients.field_dropdown_open = false;
                self.shell.clients.page = 0;
                return self.load_clients_task(now);
            }
            Message::ClientsToggleSortDropdown => {
                self.shell.clients.sort_dropdown_open = !self.shell.clients.sort_dropdown_open;
                self.shell.clients.field_dropdown_open = false;
            }
            Message::ClientsSortSelected(sort) => {
                self.shell.clients.sort = sort;
                self.shell.clients.sort_dropdown_open = false;
                self.shell.clients.page = 0;
                return self.load_clients_task(now);
            }
            Message::ClientsPageSelected(page) => {
                self.shell.clients.page = page;
                return self.load_clients_task(now);
            }
            Message::ClientOpenCreate => {
                if self.authenticated && self.shell.session.can_view_finance {
                    self.shell.clients.open_create(now);
                }
            }
            Message::ClientCloseCreate => {
                self.shell.clients.close_create(now);
            }
            Message::ClientCreateFieldChanged(field, value) => {
                Clients::set_client_field(&mut self.shell.clients.create_form, field, value);
                self.shell.clients.create_error.clear();
            }
            Message::ClientCreateSubmit => {
                if !self.authenticated
                    || !self.shell.session.can_view_finance
                    || self.shell.clients.create_busy
                {
                    return Task::none();
                }
                let input = self.shell.clients.create_form.clone();
                let name = input.name.clone();
                self.shell.clients.create_busy = true;
                self.shell.clients.create_error.clear();
                self.start_live("client", "common.create", name, now);
                let api = self.api.clone();

                return Task::perform(
                    async move { api.create_client(&input).await.map_err(|e| e.to_string()) },
                    Message::ClientCreated,
                );
            }
            Message::ClientCreated(result) => {
                self.shell.clients.create_busy = false;
                if !self.authenticated {
                    return Task::none();
                }
                match result {
                    Ok(client) => {
                        let name = client.name.clone();
                        self.shell.clients.items.push(client);
                        self.shell.clients.bump_version();
                        self.shell.clients.close_create(now);
                        self.finish_live_ok(
                            "client",
                            format!("{}: {name}", i18n::t("app.client_created")),
                            now,
                        );
                    }
                    Err(error) => {
                        self.shell.clients.create_error = error.clone();
                        self.finish_live_err("client", error, now);
                    }
                }
            }
            Message::ClientOpenDetail(id) => {
                self.shell.clients.close_quick_view(now);
                if !self.authenticated {
                    return Task::none();
                }
                if let Some(client) = self
                    .shell
                    .clients
                    .items
                    .iter()
                    .find(|c| c.id == id)
                    .cloned()
                {
                    let client_id = client.id.clone();
                    self.shell.clients.open_detail(client, now);
                    return self.load_client_details_tasks(client_id);
                }
            }
            Message::ClientCloseDetail => {
                self.shell.clients.close_detail(now);
            }
            Message::ClientDetailsBundleLoaded(client_id, result) => {
                if !self.authenticated
                    || self.shell.clients.selected.as_ref().map(|c| c.id.as_str())
                        != Some(client_id.as_str())
                {
                    return Task::none();
                }
                self.shell.clients.advance_loading = false;
                self.shell.clients.agreements_loading = false;
                self.shell.clients.orders_loading = false;
                match result {
                    Ok((amount, agreements, orders)) => {
                        self.shell.clients.advance_amount = Some(amount);
                        self.shell.clients.advance_error = false;
                        self.shell.clients.agreements = agreements;
                        self.shell.clients.agreements_error = false;
                        self.shell.clients.orders = orders;
                        self.shell.clients.orders_error = false;
                    }
                    Err(error) => {
                        self.shell.clients.advance_amount = None;
                        self.shell.clients.advance_error = true;
                        self.shell.clients.agreements.clear();
                        self.shell.clients.agreements_error = true;
                        self.shell.clients.orders.clear();
                        self.shell.clients.orders_error = true;
                        return self.show_notice(
                            format!("{}: {error}", i18n::t("app.failed_to_load_client_agreements")),
                            NoticeKind::Error,
                            Some(Duration::from_secs(6)),
                            now,
                        );
                    }
                }
            }
            Message::ClientAgreementsLoaded(client_id, result) => {
                if !self.authenticated
                    || self.shell.clients.selected.as_ref().map(|c| c.id.as_str())
                        != Some(client_id.as_str())
                {
                    return Task::none();
                }
                self.shell.clients.agreements_loading = false;
                match result {
                    Ok(list) => {
                        self.shell.clients.agreements = list;
                        self.shell.clients.agreements_error = false;
                    }
                    Err(error) => {
                        self.shell.clients.agreements.clear();
                        self.shell.clients.agreements_error = true;
                        return self.show_notice(
                            format!("{}: {error}", i18n::t("app.failed_to_load_client_agreements")),
                            NoticeKind::Error,
                            Some(Duration::from_secs(6)),
                            now,
                        );
                    }
                }
            }
            Message::ClientStartEdit => {
                if self.authenticated && self.shell.session.can_view_finance {
                    self.shell.clients.start_edit();
                }
            }
            Message::ClientCancelEdit => {
                self.shell.clients.cancel_edit();
            }
            Message::ClientEditFieldChanged(field, value) => {
                Clients::set_client_field(&mut self.shell.clients.edit_form, field, value);
                self.shell.clients.edit_error.clear();
            }
            Message::ClientSaveEdit => {
                if !self.authenticated
                    || !self.shell.session.can_view_finance
                    || self.shell.clients.edit_busy
                {
                    return Task::none();
                }
                let Some(selected) = self.shell.clients.selected.as_ref() else {
                    return Task::none();
                };
                let id = selected.id.clone();
                let name = selected.name.clone();
                let input = self.shell.clients.edit_form.clone();
                self.shell.clients.edit_busy = true;
                self.shell.clients.edit_error.clear();
                self.start_live("client", "common.save", name, now);
                let api = self.api.clone();

                return Task::perform(
                    async move {
                        api.update_client(&id, &input)
                            .await
                            .map_err(|e| e.to_string())
                    },
                    Message::ClientSaved,
                );
            }
            Message::ClientSaved(result) => {
                self.shell.clients.edit_busy = false;
                if !self.authenticated {
                    return Task::none();
                }
                match result {
                    Ok(updated) => {
                        if let Some(slot) = self
                            .shell
                            .clients
                            .items
                            .iter_mut()
                            .find(|c| c.id == updated.id)
                        {
                            *slot = updated.clone();
                        }
                        self.shell.clients.selected = Some(updated);
                        self.shell.clients.editing = false;
                        self.shell.clients.edit_error.clear();
                        self.finish_live_ok("client", i18n::t("app.client_details_saved"), now);
                    }
                    Err(error) => {
                        self.shell.clients.edit_error = error.clone();
                        self.finish_live_err("client", error, now);
                    }
                }
            }
            Message::ClientOpenDelete => {
                if self.authenticated && self.shell.session.can_administer {
                    self.shell.clients.open_delete(now);
                }
            }
            Message::ClientCloseDelete => {
                self.shell.clients.close_delete(now);
            }
            Message::ClientConfirmDelete => {
                if !self.authenticated
                    || !self.shell.session.can_administer
                    || self.shell.clients.delete_busy
                {
                    return Task::none();
                }
                let Some(selected) = self.shell.clients.selected.as_ref() else {
                    return Task::none();
                };
                let id = selected.id.clone();
                let name = selected.name.clone();
                self.shell.clients.delete_busy = true;
                self.start_live("client", "common.delete", name, now);
                let api = self.api.clone();

                return Task::perform(
                    async move {
                        let res = api.delete_client(&id).await.map_err(|e| e.to_string());
                        (id, res)
                    },
                    |(id, res)| Message::ClientDeleted(id, res),
                );
            }
            Message::ClientDeleted(id, result) => {
                self.shell.clients.delete_busy = false;
                if !self.authenticated {
                    return Task::none();
                }
                match result {
                    Ok(()) => {
                        let name = self
                            .shell
                            .clients
                            .selected
                            .as_ref()
                            .map(|c| c.name.clone())
                            .unwrap_or_default();
                        self.shell.clients.items.retain(|c| c.id != id);
                        self.shell.clients.bump_version();
                        self.shell.clients.close_detail(now);
                        let msg = if name.is_empty() {
                            i18n::t("app.client_deleted").to_string()
                        } else {
                            format!("{}: {name}", i18n::t("app.client_deleted"))
                        };
                        self.finish_live_ok("client", msg, now);
                    }
                    Err(error) => {
                        self.shell.clients.close_delete(now);
                        self.finish_live_err(
                            "client",
                            format!("{}: {error}", i18n::t("app.failed_to_delete_client")),
                            now,
                        );
                    }
                }
            }
            Message::ClientOpenAgreement => {
                if !self.authenticated || self.shell.clients.selected.is_none() {
                    return Task::none();
                }
                self.shell.clients.open_agreement(now);
                let api = self.api.clone();

                return Task::perform(
                    async move { api.companies().await.map_err(|e| e.to_string()) },
                    Message::ClientAgreementCompaniesLoaded,
                );
            }
            Message::ClientCloseAgreement => {
                self.shell.clients.close_agreement(now);
            }
            Message::ClientAgreementCompaniesLoaded(result) => {
                if !self.authenticated {
                    return Task::none();
                }
                self.shell.clients.agreement_companies_loading = false;
                match result {
                    Ok(list) => {
                        self.shell.clients.agreement_companies = list;
                        self.shell.clients.agreement_companies_error = false;
                    }
                    Err(error) => {
                        self.shell.clients.agreement_companies.clear();
                        self.shell.clients.agreement_companies_error = true;
                        return self.show_notice(
                            format!("{}: {error}", i18n::t("common.failed_to_load_companies")),
                            NoticeKind::Error,
                            Some(Duration::from_secs(6)),
                            now,
                        );
                    }
                }
            }
            Message::ClientAgreementToggleCompanyDropdown => {
                self.shell.clients.agreement_company_dropdown_open =
                    !self.shell.clients.agreement_company_dropdown_open;
                self.shell.clients.agreement_cal_open = false;
            }
            Message::ClientAgreementCompanySelected(company_id) => {
                self.shell.clients.select_agreement_company(&company_id);
            }
            Message::ClientAgreementFieldChanged(field, value) => {
                self.shell.clients.set_agreement_field(field, value);
            }
            Message::ClientAgreementToggleCalendar => {
                self.shell.clients.toggle_agreement_calendar();
            }
            Message::ClientAgreementCalYear(delta) => {
                self.shell.clients.cal_step_year(delta);
            }
            Message::ClientAgreementCalMonth(delta) => {
                self.shell.clients.cal_step_month(delta);
            }
            Message::ClientAgreementCalDay(day) => {
                self.shell.clients.cal_pick_day(day);
            }
            Message::ClientAgreementSubmit => {
                if !self.authenticated || self.shell.clients.agreement_busy {
                    return Task::none();
                }
                let Some(selected) = self.shell.clients.selected.as_ref() else {
                    return Task::none();
                };
                let client_id = selected.id.clone();
                let input = self.shell.clients.agreement_form.clone();
                let number = input.agreement_number.trim().to_string();
                self.shell.clients.agreement_busy = true;
                self.shell.clients.agreement_error.clear();
                self.shell.clients.agreement_company_dropdown_open = false;
                self.shell.clients.agreement_cal_open = false;
                self.start_live("client_agreement", "common.create", number, now);
                let api = self.api.clone();

                return Task::perform(
                    async move {
                        let res = api
                            .create_client_agreement(&client_id, &input)
                            .await
                            .map_err(|e| e.to_string());
                        (client_id, res)
                    },
                    |(id, res)| Message::ClientAgreementCreated(id, res),
                );
            }
            Message::ClientAgreementCreated(client_id, result) => {
                self.shell.clients.agreement_busy = false;
                if !self.authenticated {
                    return Task::none();
                }
                match result {
                    Ok(created) => {
                        let number = if created.agreement_number.trim().is_empty() {
                            self.shell.clients.agreement_form.agreement_number.trim().to_string()
                        } else {
                            created.agreement_number.clone()
                        };
                        self.shell.clients.close_agreement(now);
                        self.finish_live_ok(
                            "client_agreement",
                            format!("{}: {number}", i18n::t("app.agreement_created")),
                            now,
                        );
                        if self.shell.clients.selected.as_ref().map(|c| c.id.as_str())
                            == Some(client_id.as_str())
                        {
                            self.shell.clients.agreements_loading = true;
                            return self.load_client_agreements_task(client_id);
                        }
                    }
                    Err(error) => {
                        self.shell.clients.agreement_error = error.clone();
                        self.finish_live_err(
                            "client_agreement",
                            format!("{}: {error}", i18n::t("app.failed_to_create_agreement")),
                            now,
                        );
                    }
                }
            }

            Message::OrdersRefresh => {
                if self.authenticated {
                    return self.load_orders_page_task(now);
                }
            }
            Message::OrdersLoaded(result) => {
                if !self.authenticated {
                    return Task::none();
                }
                match result {
                    Ok(page) => self.shell.orders.apply_page(page, now),
                    Err(error) => {
                        self.shell.orders.apply_error();
                        return self.show_notice(
                            format!("{}: {error}", i18n::t("app.failed_to_load_deals")),
                            NoticeKind::Error,
                            Some(Duration::from_secs(6)),
                            now,
                        );
                    }
                }
            }
            Message::OrdersProductsLoaded(result) => {
                if !self.authenticated {
                    return Task::none();
                }
                if let Ok(list) = result {
                    self.shell.orders.products = list;
                }
            }
            Message::OrdersSearchChanged(value) => {
                self.shell.orders.search_text = value;
                self.shell.orders.page = 0;
                return self.load_orders_page_task(now);
            }
            Message::OrdersResetFilters => {
                self.shell.orders.search_text.clear();
                self.shell.orders.search_field = corevia_core::orders::OrderSearchField::All;
                self.shell.orders.status_filter = corevia_core::orders::OrderStatusFilter::All;
                self.shell.orders.page = 0;
                return self.load_orders_page_task(now);
            }
            Message::OrdersToggleFieldDropdown => {
                let next = !self.shell.orders.field_dropdown_open;
                self.shell.orders.close_list_dropdowns();
                self.shell.orders.field_dropdown_open = next;
            }
            Message::OrdersFieldSelected(field) => {
                self.shell.orders.search_field = field;
                self.shell.orders.field_dropdown_open = false;
                self.shell.orders.page = 0;
                return self.load_orders_page_task(now);
            }
            Message::OrdersToggleStatusDropdown => {
                let next = !self.shell.orders.status_dropdown_open;
                self.shell.orders.close_list_dropdowns();
                self.shell.orders.status_dropdown_open = next;
            }
            Message::OrdersStatusSelected(status) => {
                self.shell.orders.status_filter = status;
                self.shell.orders.status_dropdown_open = false;
                self.shell.orders.page = 0;
                return self.load_orders_page_task(now);
            }
            Message::OrdersToggleSortDropdown => {
                let next = !self.shell.orders.sort_dropdown_open;
                self.shell.orders.close_list_dropdowns();
                self.shell.orders.sort_dropdown_open = next;
            }
            Message::OrdersSortSelected(sort) => {
                self.shell.orders.sort = sort;
                self.shell.orders.sort_dropdown_open = false;
                self.shell.orders.page = 0;
                return self.load_orders_page_task(now);
            }
            Message::OrdersPageSelected(page) => {
                self.shell.orders.page = page;
                return self.load_orders_page_task(now);
            }
            Message::OrderOpenDetail(id) => {
                if !self.authenticated {
                    return Task::none();
                }
                if let Some(order) = self
                    .shell
                    .orders
                    .items
                    .iter()
                    .find(|o| o.id == id)
                    .cloned()
                {
                    let oid = order.id.parse::<i64>().ok();
                    self.shell.orders.revisions.clear();
                    self.shell.orders.attachments.clear();
                    self.shell.orders.open_detail(order, now);
                    if let Some(order_id) = oid {
                        let api1 = self.api.clone();
                        let api2 = self.api.clone();
                        return Task::batch([
                            Task::perform(
                                async move {
                                    let res = api1.list_attachments("ORDER", order_id).await;
                                    ("ORDER".to_string(), order_id, res)
                                },
                                |(et, eid, res)| Message::EntityAttachmentsLoaded(et, eid, res),
                            ),
                            Task::perform(
                                async move {
                                    let res = api2.list_order_revisions(order_id).await;
                                    (order_id, res)
                                },
                                |(eid, res)| Message::OrderRevisionsLoaded(eid, res),
                            ),
                        ]);
                    }
                }
            }
            Message::OrderCloseDetail => {
                self.shell.orders.close_detail(now);
            }
            Message::OrderDownloadDocument(faktura) => {
                if !self.authenticated || self.shell.orders.doc_downloading.is_some() {
                    return Task::none();
                }
                let Some(order) = self.shell.orders.selected.as_ref() else {
                    return Task::none();
                };
                let order_id = order.id.clone();
                let order_number = order.order_number.clone();
                self.shell.orders.doc_downloading = Some(faktura);
                self.start_live("order_doc", "common.download", order_number.clone(), now);
                let api = self.api.clone();

                return Task::perform(
                    async move {
                        let res = match api
                            .download_order_invoice(&order_id, &order_number, faktura)
                            .await
                        {
                            Ok((file_name, bytes)) => {
                                documents::save_downloaded_file(file_name, bytes).await
                            }
                            Err(e) => Err(e.to_string()),
                        };
                        (faktura, res)
                    },
                    |(f, res)| Message::OrderDocumentDownloaded(f, res),
                );
            }
            Message::OrderDocumentDownloaded(faktura, result) => {
                self.shell.orders.doc_downloading = None;
                if !self.authenticated {
                    return Task::none();
                }
                match result {
                    Ok(Some(file_name)) => {
                        let kind = if faktura {
                            i18n::t("common.final_invoice")
                        } else {
                            i18n::t("common.proforma_invoice")
                        };
                        self.finish_live_ok(
                            "order_doc",
                            format!("{kind} {}: {file_name}", i18n::t("app.saved")),
                            now,
                        );
                    }
                    Ok(None) => {
                        self.shell.notifications.dismiss_live_toast("order_doc", now);
                    }
                    Err(error) => {
                        self.finish_live_err(
                            "order_doc",
                            format!("{}: {error}", i18n::t("app.failed_to_download_document")),
                            now,
                        );
                    }
                }
            }
            Message::OrderOpenEdit => {
                if self.authenticated && self.shell.session.can_view_finance {
                    self.shell.orders.open_edit(now);
                }
            }
            Message::OrderCloseEdit => {
                self.shell.orders.close_edit(now);
            }
            Message::OrderEditToggleProductDropdown(idx) => {
                self.shell.orders.edit_open_product_row =
                    if self.shell.orders.edit_open_product_row == Some(idx) {
                        None
                    } else {
                        Some(idx)
                    };
            }
            Message::OrderEditItemProductSelected(idx, product_id) => {
                let products = self.shell.orders.products.clone();
                Orders::select_product_for_row(
                    &mut self.shell.orders.edit_items,
                    &products,
                    idx,
                    product_id,
                );
                self.shell.orders.edit_open_product_row = None;
                self.shell.orders.edit_error.clear();
            }
            Message::OrderEditItemFieldChanged(idx, field, value) => {
                Orders::set_row_field(&mut self.shell.orders.edit_items, idx, field, value);
                self.shell.orders.edit_error.clear();
            }
            Message::OrderEditAddItem => {
                self.shell.orders.edit_items.push(OrderItemDraft::new_for_edit());
                self.shell.orders.edit_error.clear();
            }
            Message::OrderEditRemoveItem(idx) => {
                if idx < self.shell.orders.edit_items.len() {
                    self.shell.orders.edit_items.remove(idx);
                    self.shell.orders.edit_open_product_row = None;
                    self.shell.orders.edit_error.clear();
                }
            }
            Message::OrderEditSubmit => {
                if !self.authenticated
                    || !self.shell.session.can_view_finance
                    || self.shell.orders.edit_busy
                {
                    return Task::none();
                }
                let order_id = self.shell.orders.edit_order_id.clone();
                let items = self.shell.orders.edit_items.clone();
                self.shell.orders.edit_busy = true;
                self.shell.orders.edit_error.clear();
                self.shell.orders.edit_open_product_row = None;
                let api = self.api.clone();

                return Task::perform(
                    async move {
                        api.update_order(&order_id, &items)
                            .await
                            .map_err(|e| e.to_string())
                    },
                    Message::OrderEdited,
                );
            }
            Message::OrderEdited(result) => {
                self.shell.orders.edit_busy = false;
                if !self.authenticated {
                    return Task::none();
                }
                return match result {
                    Ok(updated) => {
                        self.shell.orders.close_edit(now);
                        self.shell.orders.selected = Some(updated);
                        let notice = self.show_notice(
                            "app.deal_changes_saved",
                            NoticeKind::Success,
                            Some(Duration::from_secs(5)),
                            now,
                        );
                        Task::batch([notice, self.load_orders_page_task(now)])
                    }
                    Err(error) => {
                        self.shell.orders.edit_error = error.clone();
                        self.show_notice(
                            error,
                            NoticeKind::Error,
                            Some(Duration::from_secs(6)),
                            now,
                        )
                    }
                }
            }
            Message::OrderOpenConfirm(kind) => {
                if !self.authenticated {
                    return Task::none();
                }
                let allowed = match kind {
                    OrderConfirmKind::CreateFaktura => true,
                    OrderConfirmKind::Close | OrderConfirmKind::Cancel => {
                        self.shell.session.can_view_finance
                    }
                    OrderConfirmKind::Delete => self.shell.session.can_administer,
                };
                if allowed {
                    self.shell.orders.open_confirm(kind, now);
                }
            }
            Message::OrderCloseConfirm => {
                self.shell.orders.close_confirm(now);
            }
            Message::OrderConfirmAction => {
                if !self.authenticated || self.shell.orders.confirm_busy {
                    return Task::none();
                }
                let (Some(kind), Some(order)) = (
                    self.shell.orders.confirm_kind,
                    self.shell.orders.selected.as_ref(),
                ) else {
                    return Task::none();
                };
                let order_id = order.id.clone();
                self.shell.orders.confirm_busy = true;
                let api = self.api.clone();

                return Task::perform(
                    async move {
                        let res = match kind {
                            OrderConfirmKind::CreateFaktura => {
                                api.create_faktura(&order_id).await.map_err(|e| e.to_string())
                            }
                            OrderConfirmKind::Close => api
                                .close_order(&order_id)
                                .await
                                .map(|_| ())
                                .map_err(|e| e.to_string()),
                            OrderConfirmKind::Cancel => api
                                .cancel_order(&order_id)
                                .await
                                .map(|_| ())
                                .map_err(|e| e.to_string()),
                            OrderConfirmKind::Delete => {
                                api.delete_order(&order_id).await.map_err(|e| e.to_string())
                            }
                        };
                        (kind, res)
                    },
                    |(k, res)| Message::OrderActionDone(k, res),
                );
            }
            Message::OrderActionDone(kind, result) => {
                self.shell.orders.confirm_busy = false;
                if !self.authenticated {
                    return Task::none();
                }
                return match result {
                    Ok(()) => {
                        self.shell.orders.close_confirm(now);
                        if kind == OrderConfirmKind::Delete {
                            self.shell.orders.close_detail(now);
                        }
                        let msg = match kind {
                            OrderConfirmKind::CreateFaktura => "app.final_invoice_created",
                            OrderConfirmKind::Close => "app.deal_closed",
                            OrderConfirmKind::Cancel => "app.deal_cancelled",
                            OrderConfirmKind::Delete => "app.deal_deleted",
                        };
                        let notice = self.show_notice(
                            msg,
                            NoticeKind::Success,
                            Some(Duration::from_secs(5)),
                            now,
                        );
                        Task::batch([notice, self.load_orders_page_task(now)])
                    }
                    Err(error) => {
                        self.shell.orders.close_confirm(now);
                        self.show_notice(
                            error,
                            NoticeKind::Error,
                            Some(Duration::from_secs(6)),
                            now,
                        )
                    }
                }
            }
            Message::OrdersOpenCreateView => {
                if !self.authenticated {
                    return Task::none();
                }
                self.shell.orders.open_create_view(now);
                return self.load_create_order_refs_task();
            }
            Message::OrdersBackToList => {
                self.shell.orders.back_to_list(now);
            }
            Message::OrderCreateRefsLoaded(result) => {
                if !self.authenticated {
                    return Task::none();
                }
                self.shell.orders.create_refs_loading = false;
                match result {
                    Ok((companies, clients, products, managers)) => {
                        self.shell.orders.create_companies = companies;
                        self.shell.orders.create_clients = clients;
                        self.shell.orders.products = products;
                        let avatar_ids: Vec<String> = managers
                            .iter()
                            .filter(|m| {
                                m.has_avatar
                                    && !self.shell.orders.manager_avatars.contains_key(&m.id)
                            })
                            .map(|m| m.id.clone())
                            .collect();
                        self.shell.orders.create_managers = managers;
                        let tasks: Vec<Task<Message>> = avatar_ids
                            .into_iter()
                            .map(|id| {
                                let api = self.api.clone();
                                let key = id.clone();
                                Task::perform(
                                    async move {
                                        let rgba = api.get_user_avatar_rgba(&id).await.ok().flatten();
                                        (key, rgba)
                                    },
                                    |(k, data)| Message::OrderManagerAvatarLoaded(k, data),
                                )
                            })
                            .collect();
                        if !tasks.is_empty() {
                            return Task::batch(tasks);
                        }
                    }
                    Err(error) => {
                        return self.show_notice(
                            format!("{}: {error}", i18n::t("common.failed_to_load_companies")),
                            NoticeKind::Error,
                            Some(Duration::from_secs(6)),
                            now,
                        );
                    }
                }
            }
            Message::OrderManagerAvatarLoaded(id, data) => {
                if let Some(rgba) = data {
                    self.shell.orders.manager_avatars.insert(
                        id,
                        iced::widget::image::Handle::from_rgba(
                            AVATAR_PIXEL_SIZE,
                            AVATAR_PIXEL_SIZE,
                            rgba,
                        ),
                    );
                }
            }
            Message::OrderCreateToggleCompanyDropdown => {
                let next = !self.shell.orders.create_company_open;
                self.shell.orders.close_create_dropdowns();
                self.shell.orders.create_company_open = next;
            }
            Message::OrderCreateCompanySelected(id) => {
                self.shell.orders.create_company_id = id;
                self.shell.orders.create_company_open = false;
                self.shell.orders.create_error.clear();
            }
            Message::OrderCreateToggleClientDropdown => {
                let next = !self.shell.orders.create_client_open;
                self.shell.orders.close_create_dropdowns();
                self.shell.orders.create_client_open = next;
            }
            Message::OrderCreateClientSelected(id) => {
                self.shell.orders.create_client_id = id;
                self.shell.orders.create_client_open = false;
                self.shell.orders.create_error.clear();
            }
            Message::OrderCreateToggleManagerDropdown => {
                let next = !self.shell.orders.create_manager_open;
                self.shell.orders.close_create_dropdowns();
                self.shell.orders.create_manager_open = next;
            }
            Message::OrderCreateManagerSelected(id) => {
                self.shell.orders.create_manager_id = id;
                self.shell.orders.create_manager_open = false;
            }
            Message::OrderCreateOpenPreview(kind) => {
                self.shell.orders.open_preview(kind, now);
            }
            Message::OrderCreateClosePreview => {
                self.shell.orders.close_preview(now);
            }
            Message::OrderCreateAddItem => {
                self.shell
                    .orders
                    .create_items
                    .push(OrderItemDraft::new_for_create());
                self.shell.orders.create_error.clear();
            }
            Message::OrderCreateRemoveItem(idx) => {
                if idx < self.shell.orders.create_items.len() {
                    self.shell.orders.create_items.remove(idx);
                    self.shell.orders.create_open_product_row = None;
                    self.shell.orders.create_error.clear();
                }
            }
            Message::OrderCreateToggleProductDropdown(idx) => {
                let next = if self.shell.orders.create_open_product_row == Some(idx) {
                    None
                } else {
                    Some(idx)
                };
                self.shell.orders.close_create_dropdowns();
                self.shell.orders.create_open_product_row = next;
            }
            Message::OrderCreateItemProductSelected(idx, product_id) => {
                let products = self.shell.orders.products.clone();
                Orders::select_product_for_row(
                    &mut self.shell.orders.create_items,
                    &products,
                    idx,
                    product_id,
                );
                self.shell.orders.create_open_product_row = None;
                self.shell.orders.create_error.clear();
            }
            Message::OrderCreateItemFieldChanged(idx, field, value) => {
                Orders::set_row_field(&mut self.shell.orders.create_items, idx, field, value);
                self.shell.orders.create_error.clear();
            }
            Message::OrderCreateSubmit => {
                if !self.authenticated || self.shell.orders.create_busy {
                    return Task::none();
                }
                let input = self.shell.orders.create_input();
                self.shell.orders.create_busy = true;
                self.shell.orders.create_error.clear();
                self.shell.orders.close_create_dropdowns();
                self.start_live("order", "orders.create_deal", "", now);
                let api = self.api.clone();

                return Task::perform(
                    async move {
                        api.create_order_with_invoice(&input)
                            .await
                            .map_err(|e| e.to_string())
                    },
                    Message::OrderCreated,
                );
            }
            Message::OrderCreated(result) => {
                self.shell.orders.create_busy = false;
                if !self.authenticated {
                    return Task::none();
                }
                match result {
                    Ok(order) => {
                        let num = order.order_number.clone();
                        self.shell.orders.back_to_list(now);
                        self.finish_live_ok(
                            "order",
                            format!("{}: {num}", i18n::t("app.deal_created")),
                            now,
                        );
                        return self.load_orders_page_task(now);
                    }
                    Err(error) => {
                        self.shell.orders.create_error = error.clone();
                        self.finish_live_err(
                            "order",
                            format!("{}: {error}", i18n::t("app.failed_to_create_deal")),
                            now,
                        );
                    }
                }
            }

            Message::SetupCheckStatus => {
                if !self.authenticated {
                    return self.check_setup_status_task();
                }
            }
            Message::SetupStatusLoaded(result) => {
                self.setup.checking = false;
                if self.authenticated || self.setup.preview_mode {
                    return Task::none();
                }
                match result {
                    Ok(SetupStatus::Required(step)) => {
                        self.settings.close_panel(now);
                        self.setup.mark_required(step, now);
                    }
                    Ok(SetupStatus::Completed) => {
                        let was_required = self.setup.required;
                        self.setup.mark_completed(now);
                        if was_required {
                            return self.show_notice(
                                "app.crm_is_already_configured_you_can_sign_in",
                                NoticeKind::Success,
                                Some(Duration::from_secs(5)),
                                now,
                            );
                        }
                    }
                    Err(error) => {
                        if self.setup.notice_open || self.setup.wizard_open {
                            return self.show_notice(
                                error,
                                NoticeKind::Error,
                                Some(Duration::from_secs(6)),
                                now,
                            );
                        }
                    }
                }
            }
            Message::SetupStartWizard => {
                if !self.authenticated {
                    self.setup.enter_wizard(now);
                }
            }
            Message::SetupBackToNotice => {
                if !self.authenticated && !self.setup.admin_busy && !self.setup.schedule_busy {
                    self.setup.exit_wizard_to_notice(now);
                }
            }
            Message::SetupGoToLogin => {
                if !self.authenticated {
                    self.setup.dismiss_to_login(now);
                    return operation::focus(login::USERNAME_ID);
                }
            }
            Message::SetupGoToStage(stage) => {
                self.setup.go_to_stage(stage, now);
            }
            Message::SetupServerUrlChanged(url) => {
                self.setup.server_url_input = url;
            }
            Message::SetupToggleShowPasswords => {
                self.setup.show_passwords = !self.setup.show_passwords;
            }
            Message::SetupGeneratePassword => {
                self.setup.generate_strong_password();
            }
            Message::SetupAdminFieldChanged(field, value) => {
                self.setup.set_admin_field(field, value);
            }
            Message::SetupCompanyFieldChanged(field, value) => {
                self.setup.set_company_field(field, value);
            }
            Message::SetupSetCurrency(code) => {
                self.setup.company_form.base_currency = code.to_string();
            }
            Message::SetupSetRateSource(src) => {
                self.setup.company_form.rate_source = src.to_string();
            }
            Message::SetupApplySchedulePreset(preset) => {
                self.setup.apply_schedule_preset(preset);
            }
            Message::SetupToggleModule(key) => match key {
                "leads" => self.setup.modules_form.leads = !self.setup.modules_form.leads,
                "quotes" => self.setup.modules_form.quotes = !self.setup.modules_form.quotes,
                "ai" => self.setup.modules_form.ai = !self.setup.modules_form.ai,
                "webhooks" => self.setup.modules_form.webhooks = !self.setup.modules_form.webhooks,
                _ => {}
            },
            Message::SetupSubmitAdministrator => {
                if self.authenticated || self.setup.admin_busy {
                    return Task::none();
                }
                if self.setup.preview_mode {
                    if let Err(msg) = corevia_core::setup::build_setup_admin_payload(&self.setup.admin_form) {
                        self.setup.admin_error = msg;
                        return Task::none();
                    }
                    self.setup.advance_to_schedules(now);
                    return Task::none();
                }
                if self.setup.admin_created {
                    self.setup.go_to_stage(WizardStage::Company, now);
                    return Task::none();
                }
                let input = self.setup.admin_form.clone();
                self.setup.admin_busy = true;
                self.setup.admin_error.clear();
                let api = self.api.clone();

                return Task::perform(
                    async move { api.setup_create_administrator(&input).await },
                    Message::SetupAdministratorCreated,
                );
            }
            Message::SetupAdministratorCreated(result) => {
                self.setup.admin_busy = false;
                if self.authenticated {
                    return Task::none();
                }
                match result {
                    Ok(username) => {
                        self.setup.advance_to_schedules(now);
                        return self.show_notice(
                            format!("{}: {username}", i18n::t("app.superuser_created")),
                            NoticeKind::Success,
                            Some(Duration::from_secs(4)),
                            now,
                        );
                    }
                    Err(err) => {
                        if err.code == "ADMINISTRATOR_ALREADY_CREATED" {
                            self.setup.advance_to_schedules(now);
                            return self.show_notice(
                                err.message,
                                NoticeKind::Warning,
                                Some(Duration::from_secs(5)),
                                now,
                            );
                        }
                        if err.code == "SETUP_ALREADY_COMPLETED" {
                            self.setup.mark_completed(now);
                            return self.show_notice(
                                err.message,
                                NoticeKind::Success,
                                Some(Duration::from_secs(5)),
                                now,
                            );
                        }
                        self.setup.admin_error = err.message;
                    }
                }
            }
            Message::SetupScheduleFieldChanged(field, value) => {
                self.setup.set_schedule_field(field, value);
            }
            Message::SetupScheduleStep(field, delta) => {
                self.setup.step_schedule_time(field, delta);
            }
            Message::SetupSubmitSchedules => {
                if self.authenticated || self.setup.schedule_busy {
                    return Task::none();
                }
                if self.setup.preview_mode {
                    if let Err(msg) = corevia_core::setup::build_setup_schedule_payload(&self.setup.schedule_form) {
                        self.setup.schedule_error = msg;
                        return Task::none();
                    }
                    self.setup.mark_completed(now);
                    return self.show_notice(
                        "setup.preview_done",
                        NoticeKind::Success,
                        Some(Duration::from_secs(5)),
                        now,
                    );
                }
                let input = self.setup.schedule_form.clone();
                let base_currency = self.setup.company_form.base_currency.clone();
                let rate_source = self.setup.company_form.rate_source.clone();
                self.setup.schedule_busy = true;
                self.setup.schedule_error.clear();
                self.setup.session_expired = false;
                let api = self.api.clone();

                return Task::perform(
                    async move {
                        let res = api.setup_complete_schedules(&input).await;
                        if res.is_ok() {
                            let _ = api
                                .update_currency_settings(&base_currency, &rate_source, true)
                                .await;
                        }
                        res
                    },
                    Message::SetupSchedulesCompleted,
                );
            }
            Message::SetupSchedulesCompleted(result) => {
                self.setup.schedule_busy = false;
                if self.authenticated {
                    return Task::none();
                }
                match result {
                    Ok(session) => {
                        let enter_task = self.enter_authenticated_session(session, now);
                        let notice = self.show_notice(
                            "app.initial_corevia_setup_completed",
                            NoticeKind::Success,
                            Some(Duration::from_secs(5)),
                            now,
                        );
                        return Task::batch([enter_task, notice]);
                    }
                    Err(err) => {
                        if err.code == "SETUP_ALREADY_COMPLETED" {
                            self.setup.mark_completed(now);
                            return self.show_notice(
                                err.message,
                                NoticeKind::Success,
                                Some(Duration::from_secs(5)),
                                now,
                            );
                        }
                        if err.code == "SETUP_SESSION_EXPIRED" {
                            self.setup.session_expired = true;
                        }
                        self.setup.schedule_error = err.message;
                    }
                }
            }

            Message::AiInputChanged(value) => {
                self.shell.ai.input = value;
            }
            Message::AiQuickPrompt(prompt) => {
                if !self.shell.ai.busy && self.shell.ai.status.configured {
                    let history = self.shell.ai.history_for_api();
                    let session_id = self.shell.ai.active_session_id.clone();
                    let use_rag = self.shell.ai.use_rag;
                    let effort = self.shell.ai.reasoning_effort.clone();
                    self.shell.ai.push_user_message(prompt.clone());
                    let (task, handle) = spawn_ai_stream_with_rag(
                        self.api.clone(),
                        prompt,
                        history,
                        session_id,
                        use_rag,
                        effort,
                    )
                    .abortable();
                    if let Some(prev) = self.ai_stream_handle.replace(handle) {
                        prev.abort();
                    }
                    native_platform::set_taskbar_busy(self.main_hwnd, true);
                    return task;
                }
            }
            Message::AiOpenHistory => {
                if self.authenticated && self.shell.ai.status.configured {
                    self.shell.ai.open_history(now);
                    if !self.shell.ai.sessions_loading {
                        self.shell.ai.sessions_loading = true;
                        let api = self.api.clone();
                        return Task::perform(
                            async move { api.ai_list_sessions().await.map_err(|e| e.to_string()) },
                            Message::AiSessionsLoaded,
                        );
                    }
                }
            }
            Message::AiCloseHistory => {
                self.shell.ai.close_history(now);
            }
            Message::AiToggleSection(key) => {
                self.shell.ai.toggle_section(key);
            }
            Message::AiLinkClicked(target) => {
                if let Some(code) = target.strip_prefix("copy:") {
                    self.shell.notifications.push_toast(
                        None,
                        i18n::t("common.copied").to_string(),
                        views::notifications::ToastTone::Success,
                        Some(Duration::from_secs(2)),
                        None,
                        String::new(),
                        now,
                    );
                    return iced::clipboard::write(code.to_string());
                }
                if let Some(order_num) = target.strip_prefix("order:") {
                    let needle = order_num.trim().trim_start_matches('#').to_string();
                    self.shell.navigate(Page::Deals, now);
                    self.shell.orders.back_to_list(now);
                    if let Some(found) = self
                        .shell
                        .orders
                        .items
                        .iter()
                        .find(|o| o.order_number.eq_ignore_ascii_case(&needle))
                        .cloned()
                    {
                        self.shell.orders.open_detail(found, now);
                    } else {
                        self.shell.orders.search_text = needle;
                        self.shell.orders.page = 0;
                        return self.load_orders_page_task(now);
                    }
                } else if let Some(inv_num) = target.strip_prefix("invoice:") {
                    self.shell.navigate(Page::Documents, now);
                    self.shell.documents.search_text = inv_num.trim().to_string();
                    return self.load_documents_task(now);
                }
            }
            Message::AiNewChat => {
                if !self.shell.ai.busy {
                    self.shell.ai.close_history(now);
                    self.shell.ai.start_new_chat(now);
                    return operation::scroll_to(
                        Page::Assistant.scroll_id(),
                        operation::AbsoluteOffset { x: 0.0, y: 0.0 },
                    );
                }
            }
            Message::AiRetry => {
                if !self.shell.ai.busy && self.shell.ai.status.configured {
                    let history = self.shell.ai.history_for_retry();
                    let session_id = self.shell.ai.active_session_id.clone();
                    let use_rag = self.shell.ai.use_rag;
                    let effort = self.shell.ai.reasoning_effort.clone();
                    if let Some(prompt) = self.shell.ai.prepare_retry() {
                        let (task, handle) = spawn_ai_stream_with_rag(
                            self.api.clone(),
                            prompt,
                            history,
                            session_id,
                            use_rag,
                            effort,
                        )
                        .abortable();
                        if let Some(prev) = self.ai_stream_handle.replace(handle) {
                            prev.abort();
                        }
                        return task;
                    }
                }
            }
            Message::AiStatusLoaded(result) => match result {
                Ok(status) => self.shell.ai.apply_status(status),
                Err(_) => self.shell.ai.apply_status_error(),
            },
            Message::AiSessionsLoaded(result) => match result {
                Ok(sessions) => self.shell.ai.apply_sessions(sessions),
                Err(error) => self.shell.ai.apply_sessions_error(error),
            },
            Message::AiSelectSession(session_id) => {
                self.shell.ai.close_history(now);
                if !self.shell.ai.busy
                    && self.shell.ai.active_session_id.as_deref() != Some(session_id.as_str())
                {
                    let api = self.api.clone();
                    return Task::perform(
                        async move {
                            api.ai_get_session(&session_id)
                                .await
                                .map_err(|e| e.to_string())
                        },
                        Message::AiSessionLoaded,
                    );
                }
            }
            Message::AiSessionLoaded(result) => {
                return match result {
                    Ok(detail) => {
                        self.shell.ai.apply_session_detail(detail, now);
                        operation::scroll_to(
                            Page::Assistant.scroll_id(),
                            operation::AbsoluteOffset { x: 0.0, y: 0.0 },
                        )
                    }
                    Err(error) => self.show_notice(
                        corevia_core::ai::localize_ai_error(&error),
                        NoticeKind::Error,
                        Some(Duration::from_secs(5)),
                        now,
                    ),
                };
            }
            Message::AiDeleteSession(session_id) => {
                if !self.shell.ai.busy {
                    let api = self.api.clone();
                    return Task::perform(
                        async move {
                            let res = api
                                .ai_delete_session(&session_id)
                                .await
                                .map_err(|e| e.to_string());
                            (session_id, res)
                        },
                        |(id, res)| Message::AiSessionDeleted(id, res),
                    );
                }
            }
            Message::AiSessionDeleted(session_id, result) => match result {
                Ok(()) => {
                    self.shell.ai.remove_session(&session_id, now);
                }
                Err(error) => {
                    return self.show_notice(
                        corevia_core::ai::localize_ai_error(&error),
                        NoticeKind::Error,
                        Some(Duration::from_secs(5)),
                        now,
                    );
                }
            },
            Message::AiOpenOversight => {
                if self.authenticated && self.shell.session.can_manage_ai() {
                    self.shell.ai.open_oversight(now);
                    return self.load_oversight_sessions_task();
                }
            }
            Message::AiCloseOversight => {
                self.shell.ai.close_oversight(now);
            }
            Message::AiOversightSearchChanged(value) => {
                self.shell.ai.oversight_search = value;
            }
            Message::AiOversightToggleFlagged => {
                self.shell.ai.oversight_flagged_only = !self.shell.ai.oversight_flagged_only;
                return self.load_oversight_sessions_task();
            }
            Message::AiOversightRefresh => {
                return self.load_oversight_sessions_task();
            }
            Message::AiOversightSessionsLoaded(result) => {
                self.shell.ai.oversight_loading = false;
                match result {
                    Ok(list) => {
                        self.shell.ai.oversight_sessions = list;
                        self.shell.ai.oversight_error.clear();
                    }
                    Err(err) => {
                        self.shell.ai.oversight_error =
                            corevia_core::ai::localize_ai_error(&err);
                    }
                }
            }
            Message::AiOversightSelectSession(session_id) => {
                if self.authenticated && self.shell.session.can_manage_ai() {
                    self.shell.ai.oversight_detail_loading = true;
                    let api = self.api.clone();
                    return Task::perform(
                        async move {
                            api.ai_admin_get_session(&session_id)
                                .await
                                .map_err(|e| e.to_string())
                        },
                        Message::AiOversightDetailLoaded,
                    );
                }
            }
            Message::AiOversightDetailLoaded(result) => {
                self.shell.ai.oversight_detail_loading = false;
                match result {
                    Ok(detail) => {
                        self.shell.ai.oversight_selected = Some(detail);
                        self.shell.ai.oversight_error.clear();
                    }
                    Err(err) => {
                        self.shell.ai.oversight_error =
                            corevia_core::ai::localize_ai_error(&err);
                    }
                }
            }
            Message::AiOversightBackToList => {
                self.shell.ai.oversight_selected = None;
            }
            Message::ChatTogglePeers => {
                self.shell.chats.show_peers = !self.shell.chats.show_peers;
                if self.shell.chats.show_peers && self.shell.chats.peers.is_empty() {
                    let api = self.api.clone();
                    return Task::perform(
                        async move { api.chat_peers().await.map_err(|e| e.to_string()) },
                        Message::ChatPeersLoaded,
                    );
                }
            }
            Message::ChatSearchChanged(value) => {
                self.shell.chats.search = value;
            }
            Message::ChatInputChanged(value) => {
                self.shell.chats.input = value;
                if let Some(cid) = self.shell.chats.active_chat_id.as_deref() {
                    let should_send = self
                        .shell
                        .chats
                        .last_typing_sent
                        .map(|t| now.duration_since(t) >= Duration::from_secs(2))
                        .unwrap_or(true);
                    if should_send {
                        self.shell.chats.last_typing_sent = Some(now);
                        if let Ok(guard) = self.ws_page_tx.lock()
                            && let Some(tx) = guard.as_ref()
                        {
                            tx.send_typing(cid);
                        }
                    }
                }
            }
            Message::ChatOpenDirect(peer_id) => {
                let api = self.api.clone();
                return Task::perform(
                    async move {
                        api.chat_open_direct(peer_id)
                            .await
                            .map_err(|e| e.to_string())
                    },
                    Message::ChatOpened,
                );
            }
            Message::ChatOpened(result) => return match result {
                Ok(summary) => {
                    let cid = summary.id.clone();
                    self.shell.chats.apply_opened_chat(summary, now);
                    let api = self.api.clone();
                    Task::perform(
                        async move {
                            let res = api.chat_messages(&cid).await.map_err(|e| e.to_string());
                            let _ = api.chat_mark_read(&cid).await;
                            (cid, res)
                        },
                        |(id, res)| Message::ChatMessagesLoaded(id, res),
                    )
                }
                Err(err) => {
                    self.show_notice(
                        err,
                        NoticeKind::Error,
                        Some(Duration::from_secs(5)),
                        now,
                    )
                }
            },
            Message::ChatListLoaded(result) => match result {
                Ok(list) => self.shell.chats.apply_list(list),
                Err(err) => {
                    self.shell.chats.loading_list = false;
                    return self.show_notice(
                        err,
                        NoticeKind::Error,
                        Some(Duration::from_secs(6)),
                        now,
                    );
                }
            },
            Message::ChatPeersLoaded(result) => {
                if let Ok(peers) = result {
                    self.shell.chats.apply_peers(peers);
                }
            }
            Message::ChatSelect(chat_id) => {
                let changed = self.shell.chats.active_chat_id.as_deref() != Some(chat_id.as_str());
                if changed {
                    if let Some(prev_id) = self.shell.chats.active_chat_id.clone()
                        && self.shell.chats.editing_msg_id.is_none()
                    {
                        let draft = self.shell.chats.input.clone();
                        if draft.trim().is_empty() {
                            self.shell.chats.drafts.remove(&prev_id);
                        } else {
                            self.shell.chats.drafts.insert(prev_id, draft);
                        }
                    }
                    self.shell.chats.editing_msg_id = None;
                    self.shell.chats.reply_to = None;
                    self.shell.chats.in_chat_search.clear();
                    self.shell.chats.input = self
                        .shell
                        .chats
                        .drafts
                        .get(&chat_id)
                        .cloned()
                        .unwrap_or_default();
                    crate::components::animation::trigger_subtab_anim(
                        &mut self.shell.chats.content_anim,
                        now,
                    );
                }
                self.shell.chats.active_chat_id = Some(chat_id.clone());
                self.shell.chats.loading_messages = true;
                let api = self.api.clone();
                return Task::perform(
                    async move {
                        let res = api
                            .chat_messages(&chat_id)
                            .await
                            .map_err(|e| e.to_string());
                        let _ = api.chat_mark_read(&chat_id).await;
                        (chat_id, res)
                    },
                    |(id, res)| Message::ChatMessagesLoaded(id, res),
                );
            }
            Message::ChatMessagesLoaded(chat_id, result) => match result {
                Ok(messages) => {
                    self.shell.chats.apply_messages(&chat_id, messages);
                    self.shell.start_scroll_bottom(Page::Chats, true, now);
                }
                Err(err) => {
                    self.shell.chats.loading_messages = false;
                    return self.show_notice(
                        err,
                        NoticeKind::Error,
                        Some(Duration::from_secs(6)),
                        now,
                    );
                }
            },
            Message::ChatSend => {
                if !self.shell.chats.sending
                    && let Some(cid) = self.shell.chats.active_chat_id.clone()
                {
                    let content = self.shell.chats.input.trim().to_string();
                    if !content.is_empty() {
                        if let Some(edit_id) = self.shell.chats.editing_msg_id.take() {
                            self.shell.chats.input.clear();
                            self.shell.chats.sending = true;
                            let api = self.api.clone();
                            return Task::perform(
                                async move {
                                    api.chat_edit_message(&cid, &edit_id, &content)
                                        .await
                                        .map_err(|e| e.to_string())
                                },
                                Message::ChatMessageEdited,
                            );
                        }
                        self.shell.chats.drafts.remove(&cid);
                        let reply_id = self
                            .shell
                            .chats
                            .reply_to
                            .take()
                            .map(|r| r.message_id);
                        self.shell.chats.input.clear();
                        self.shell.chats.sending = true;
                        self.shell.start_scroll_bottom(Page::Chats, true, now);
                        let api = self.api.clone();
                        return Task::perform(
                            async move {
                                api.chat_send_message(&cid, &content, reply_id.as_deref(), None)
                                    .await
                                    .map_err(|e| e.to_string())
                            },
                            Message::ChatSent,
                        );
                    }
                }
            }
            Message::ChatSent(result) => {
                self.shell.chats.sending = false;
                match result {
                    Ok(msg) => {
                        self.shell.chats.apply_incoming_message(msg, true);
                        self.shell.start_scroll_bottom(Page::Chats, true, now);
                    }
                    Err(err) => {
                        return self.show_notice(
                            err,
                            NoticeKind::Error,
                            Some(Duration::from_secs(5)),
                            now,
                        );
                    }
                }
            }
            Message::ChatContextMenu(msg_id) => {
                self.shell.chats.set_context_menu(msg_id, now);
            }
            Message::ChatDismissContextMenu => {
                self.shell.chats.set_context_menu(None, now);
                self.shell.tasks.dragging_task_id = None;
                self.shell.tasks.drag_over_status = None;
                self.shell.leads.dragging_lead_id = None;
                self.shell.leads.drag_over_stage = None;
                if !self.authenticated {
                    return operation::is_focused(login::PASSWORD_ID)
                        .map(Message::LoginPasswordFocus);
                }
            }
            Message::ChatStartReply(msg_id) => {
                self.shell.chats.set_context_menu(None, now);
                if let Some(msg) = self.shell.chats.find_message(&msg_id).cloned() {
                    let preview: String = msg.content.chars().take(72).collect();
                    self.shell.chats.reply_to = Some(views::chats::ReplyTarget {
                        message_id: msg.id,
                        sender_name: msg.sender_display_name,
                        preview,
                    });
                }
            }
            Message::ChatCancelReply => {
                self.shell.chats.reply_to = None;
            }
            Message::ChatCopyMessage(content) => {
                self.shell.chats.set_context_menu(None, now);
                return Task::batch([
                    iced::clipboard::write(content),
                    self.show_notice(
                        "app.message_copied",
                        NoticeKind::Success,
                        Some(Duration::from_secs(2)),
                        now,
                    ),
                ]);
            }
            Message::ChatOpenForward(msg_id) => {
                if let Some(msg) = self.shell.chats.find_message(&msg_id).cloned() {
                    self.shell.chats.open_forward(&msg, now);
                    if self.shell.chats.peers.is_empty() {
                        let api = self.api.clone();
                        return Task::perform(
                            async move { api.chat_peers().await.map_err(|e| e.to_string()) },
                            Message::ChatPeersLoaded,
                        );
                    }
                }
            }
            Message::ChatForwardSearchChanged(value) => {
                self.shell.chats.forward_search = value;
            }
            Message::ChatForwardToChat(target_chat_id) => {
                if let Some(target) = self.shell.chats.forward_target.clone() {
                    self.shell.chats.close_forward(now);
                    let api = self.api.clone();
                    return Task::batch([
                        Task::perform(
                            async move {
                                api.chat_send_message(
                                    &target_chat_id,
                                    &target.content,
                                    None,
                                    Some(&target.sender_name),
                                )
                                .await
                                .map_err(|e| e.to_string())
                            },
                            Message::ChatSent,
                        ),
                        self.show_notice(
                            "app.message_forwarded",
                            NoticeKind::Success,
                            Some(Duration::from_secs(3)),
                            now,
                        ),
                    ]);
                }
            }
            Message::ChatForwardToPeer(peer_id) => {
                if let Some(target) = self.shell.chats.forward_target.clone() {
                    self.shell.chats.close_forward(now);
                    let api = self.api.clone();
                    return Task::batch([
                        Task::perform(
                            async move {
                                let summary = api
                                    .chat_open_direct(peer_id)
                                    .await
                                    .map_err(|e| e.to_string())?;
                                api.chat_send_message(
                                    &summary.id,
                                    &target.content,
                                    None,
                                    Some(&target.sender_name),
                                )
                                .await
                                .map_err(|e| e.to_string())
                            },
                            Message::ChatSent,
                        ),
                        self.show_notice(
                            "app.message_forwarded",
                            NoticeKind::Success,
                            Some(Duration::from_secs(3)),
                            now,
                        ),
                    ]);
                }
            }
            Message::ChatCloseForward => {
                self.shell.chats.close_forward(now);
            }
            Message::ChatOpenDeleteConfirm(msg_id) => {
                if let Some(msg) = self.shell.chats.find_message(&msg_id).cloned() {
                    self.shell.chats.open_delete_confirm(&msg, now);
                }
            }
            Message::ChatToggleDeleteForEveryone => {
                if let Some(target) = &mut self.shell.chats.delete_target
                    && target.own
                {
                    target.for_everyone = !target.for_everyone;
                }
            }
            Message::ChatConfirmDelete => {
                if let Some(target) = self.shell.chats.delete_target.clone() {
                    self.shell.chats.close_delete_confirm(now);
                    let api = self.api.clone();
                    let for_everyone = target.own && target.for_everyone;
                    return Task::perform(
                        async move {
                            api.chat_delete_message(
                                &target.chat_id,
                                &target.message_id,
                                for_everyone,
                            )
                            .await
                            .map_err(|e| e.to_string())
                        },
                        Message::ChatMessageDeleted,
                    );
                }
            }
            Message::ChatCloseDeleteConfirm => {
                self.shell.chats.close_delete_confirm(now);
            }
            Message::ChatMessageDeleted(_) => {}
            Message::ChatSetFilterTab(tab) => {
                self.shell.chats.filter_tab = tab;
            }
            Message::ChatInChatSearchChanged(query) => {
                self.shell.chats.in_chat_search = query;
            }
            Message::ChatStartEdit(msg_id) => {
                self.shell.chats.set_context_menu(None, now);
                self.shell.chats.reply_to = None;
                if let Some(msg) = self.shell.chats.find_message(&msg_id).cloned() {
                    self.shell.chats.editing_msg_id = Some(msg.id);
                    self.shell.chats.input = msg.content;
                }
            }
            Message::ChatCancelEdit => {
                self.shell.chats.editing_msg_id = None;
                self.shell.chats.input.clear();
            }
            Message::ChatMessageEdited(res) => {
                self.shell.chats.sending = false;
                match res {
                    Ok(updated) => {
                        if let Some(slot) = self
                            .shell
                            .chats
                            .messages
                            .iter_mut()
                            .find(|m| m.id == updated.id)
                        {
                            *slot = updated;
                        }
                    }
                    Err(err) => {
                        return self.show_notice(
                            err,
                            NoticeKind::Error,
                            Some(Duration::from_secs(5)),
                            now,
                        );
                    }
                }
            }
            Message::ChatToggleReaction(chat_id, msg_id, emoji) => {
                self.shell.chats.set_context_menu(None, now);
                let api = self.api.clone();
                return Task::perform(
                    async move {
                        api.chat_toggle_reaction(&chat_id, &msg_id, &emoji)
                            .await
                            .map_err(|e| e.to_string())
                    },
                    Message::ChatActionDone,
                );
            }
            Message::ChatPinMessage(chat_id, msg_id) => {
                self.shell.chats.set_context_menu(None, now);
                let api = self.api.clone();
                return Task::perform(
                    async move {
                        api.chat_pin_message(&chat_id, &msg_id)
                            .await
                            .map_err(|e| e.to_string())
                    },
                    Message::ChatActionDone,
                );
            }
            Message::ChatUnpinMessage(chat_id) => {
                let api = self.api.clone();
                return Task::perform(
                    async move {
                        api.chat_unpin_message(&chat_id)
                            .await
                            .map_err(|e| e.to_string())
                    },
                    Message::ChatActionDone,
                );
            }
            Message::ChatCreateTaskFromMessage(content) => {
                self.shell.chats.set_context_menu(None, now);
                let title: String = content.trim().chars().take(90).collect();
                self.shell.tasks.create_title = title;
                self.shell.tasks.create_description = content;
                self.shell.tasks.open_create(now);
                return self.update(Message::Navigate(Page::Tasks));
            }
            Message::ChatSummarizeWithAi => {
                let mut transcript = String::from(
                    "Summarize the key decisions, open questions, and action items from this team chat:\n\n",
                );
                let recent = self.shell.chats.messages.iter().rev().take(25).rev();
                for m in recent {
                    if !m.deleted && !m.content.trim().is_empty() {
                        transcript.push_str(&format!("{}: {}\n", m.sender_display_name, m.content.trim()));
                    }
                }
                self.shell.ai.input = transcript;
                return self.update(Message::Navigate(Page::Assistant));
            }
            Message::ChatActionDone(res) => {
                if let Err(err) = res {
                    return self.show_notice(
                        err,
                        NoticeKind::Error,
                        Some(Duration::from_secs(5)),
                        now,
                    );
                }
                let api = self.api.clone();
                let mut tasks = vec![Task::perform(
                    async move { api.chat_list().await.map_err(|e| e.to_string()) },
                    Message::ChatListLoaded,
                )];
                if let Some(cid) = self.shell.chats.active_chat_id.clone() {
                    let api2 = self.api.clone();
                    tasks.push(Task::perform(
                        async move {
                            let r = api2.chat_messages(&cid).await.map_err(|e| e.to_string());
                            (cid, r)
                        },
                        |(id, r)| Message::ChatMessagesLoaded(id, r),
                    ));
                }
                return Task::batch(tasks);
            }
            Message::AiSend => {
                if !self.shell.ai.busy && self.shell.ai.status.configured {
                    let prompt = self.shell.ai.input.trim().to_string();
                    if !prompt.is_empty() {
                        let history = self.shell.ai.history_for_api();
                        let session_id = self.shell.ai.active_session_id.clone();
                        let use_rag = self.shell.ai.use_rag;
                        self.shell.ai.input.clear();
                        let effort = self.shell.ai.reasoning_effort.clone();
                        self.shell.ai.push_user_message(prompt.clone());
                        self.shell.start_scroll_bottom(Page::Assistant, true, now);
                        let (task, handle) = spawn_ai_stream_with_rag(
                            self.api.clone(),
                            prompt,
                            history,
                            session_id,
                            use_rag,
                            effort,
                        )
                        .abortable();
                        if let Some(prev) = self.ai_stream_handle.replace(handle) {
                            prev.abort();
                        }
                        return task;
                    }
                }
            }
            Message::AiCancel => {
                if let Some(handle) = self.ai_stream_handle.take() {
                    handle.abort();
                }
                native_platform::set_taskbar_busy(self.main_hwnd, false);
                self.shell.ai.cancel_generation();
            }
            Message::AiCopilotRefresh => {
                if !self.shell.ai.copilot_loading {
                    self.shell.ai.copilot_loading = true;
                    let api = self.api.clone();
                    return Task::perform(
                        async move {
                            let val = api
                                .refresh_copilot_insights()
                                .await
                                .map_err(|e| e.to_string())?;
                            let items = val
                                .as_array()
                                .map(|arr| {
                                    arr.iter()
                                        .filter_map(|v| {
                                            Some(views::ai_chat::CopilotInsightItem {
                                                id: v.get("id")?.as_i64()?,
                                                kind: v.get("kind").and_then(|s| s.as_str()).unwrap_or("INSIGHT").to_string(),
                                                severity: v.get("severity").and_then(|s| s.as_str()).unwrap_or("MEDIUM").to_string(),
                                                summary: v.get("summary").and_then(|s| s.as_str()).unwrap_or("").to_string(),
                                            })
                                        })
                                        .collect()
                                })
                                .unwrap_or_default();
                            Ok(items)
                        },
                        Message::AiCopilotLoaded,
                    );
                }
            }
            Message::AiCopilotLoaded(res) => {
                self.shell.ai.copilot_loading = false;
                match res {
                    Ok(items) => self.shell.ai.copilot_insights = items,
                    Err(err) => {
                        return self.show_notice(err, NoticeKind::Error, Some(Duration::from_secs(5)), now);
                    }
                }
            }
            Message::AiCopilotDismiss(id) => {
                self.shell.ai.copilot_insights.retain(|i| i.id != id);
                let api = self.api.clone();
                return Task::perform(
                    async move {
                        let _ = api.dismiss_copilot_insight(id).await;
                    },
                    |()| Message::Noop,
                );
            }
            Message::DocumentVerifyIssue {
                doc_type,
                entity_id,
                doc_number,
                client_name,
            } => {
                let api = self.api.clone();
                let base_url = api.base_url().to_string();
                return Task::perform(
                    async move {
                        let res = api
                            .issue_document_verification(
                                &doc_type,
                                entity_id,
                                &doc_number,
                                &client_name,
                                0.0,
                                "EUR",
                            )
                            .await
                            .map_err(|e| e.to_string())?;
                        let path = res
                            .get("verifyPath")
                            .and_then(|v| v.as_str())
                            .ok_or_else(|| "Missing verifyPath".to_string())?;
                        Ok(format!("{base_url}{path}"))
                    },
                    Message::DocumentVerifyIssued,
                );
            }
            Message::DocumentVerifyIssued(res) => match res {
                Ok(url) => {
                    return Task::batch([
                        iced::clipboard::write(url.clone()),
                        self.show_notice(
                            format!("{}: {url}", i18n::t("documents.verify_copied")),
                            NoticeKind::Success,
                            Some(Duration::from_secs(6)),
                            now,
                        ),
                    ]);
                }
                Err(err) => {
                    return self.show_notice(err, NoticeKind::Error, Some(Duration::from_secs(5)), now);
                }
            },
            Message::DocumentVerifyRevoke {
                doc_type,
                entity_id,
            } => {
                let api = self.api.clone();
                return Task::perform(
                    async move {
                        api.revoke_document_verification(&doc_type, entity_id)
                            .await
                            .map(|_| ())
                            .map_err(|e| e.to_string())
                    },
                    Message::DocumentVerifyRevoked,
                );
            }
            Message::DocumentVerifyRevoked(res) => match res {
                Ok(()) => {
                    return self.show_notice(
                        i18n::t("documents.verify_revoked"),
                        NoticeKind::Success,
                        Some(Duration::from_secs(5)),
                        now,
                    );
                }
                Err(err) => {
                    return self.show_notice(err, NoticeKind::Error, Some(Duration::from_secs(5)), now);
                }
            },
            Message::OrderAiIntakeChanged(val) => {
                self.shell.orders.intake_text = val;
            }
            Message::OrderAiIntakeParse => {
                let text = self.shell.orders.intake_text.trim().to_string();
                if !text.is_empty() && !self.shell.orders.intake_busy {
                    self.shell.orders.intake_busy = true;
                    let api = self.api.clone();
                    return Task::perform(
                        async move { api.intake_order_text(&text).await.map_err(|e| e.to_string()) },
                        Message::OrderAiIntakeLoaded,
                    );
                }
            }
            Message::OrderAiIntakeLoaded(res) => {
                self.shell.orders.intake_busy = false;
                match res {
                    Ok(val) => {
                        if let Some(cid) = val.get("matchedClientId").and_then(|v| v.as_i64()) {
                            self.shell.orders.create_client_id = cid.to_string();
                        }
                        if let Some(arr) = val.get("items").and_then(|v| v.as_array())
                            && !arr.is_empty()
                        {
                            let parsed: Vec<OrderItemDraft> = arr
                                .iter()
                                .filter_map(|it| {
                                    let pid = it.get("productId")?.as_i64()?.to_string();
                                    let qty = it.get("quantity").and_then(|v| v.as_f64()).unwrap_or(1.0);
                                    let price = it.get("unitPrice").and_then(|v| v.as_f64()).unwrap_or(0.0);
                                    let vat = it.get("vatRate").and_then(|v| v.as_f64()).unwrap_or(21.0);
                                    Some(OrderItemDraft {
                                        product_id: pid,
                                        quantity: qty.to_string(),
                                        unit_price: format!("{price:.2}"),
                                        vat_rate: vat.to_string(),
                                    })
                                })
                                .collect();
                            if !parsed.is_empty() {
                                self.shell.orders.create_items = parsed;
                            }
                        }
                        let conf = val.get("confidencePercent").and_then(|v| v.as_i64()).unwrap_or(0);
                        return self.show_notice(
                            format!("AI Intake: {conf}%"),
                            NoticeKind::Success,
                            Some(Duration::from_secs(4)),
                            now,
                        );
                    }
                    Err(err) => {
                        return self.show_notice(err, NoticeKind::Error, Some(Duration::from_secs(5)), now);
                    }
                }
            }
            Message::OrderMarginPreview => {
                if !self.shell.orders.margin_busy && !self.shell.orders.create_items.is_empty() {
                    self.shell.orders.margin_busy = true;
                    let company_id = self.shell.orders.create_company_id.parse::<i64>().ok();
                    let items: Vec<serde_json::Value> = self
                        .shell
                        .orders
                        .create_items
                        .iter()
                        .filter_map(|it| {
                            let pid = it.product_id.parse::<i64>().ok()?;
                            let qty = it.quantity.replace(',', ".").parse::<f64>().unwrap_or(1.0);
                            let price = it.unit_price.replace(',', ".").parse::<f64>().unwrap_or(0.0);
                            let vat = it.vat_rate.replace(',', ".").parse::<f64>().unwrap_or(21.0);
                            Some(serde_json::json!({
                                "productId": pid,
                                "quantity": qty,
                                "unitPrice": price,
                                "vatRate": vat,
                            }))
                        })
                        .collect();
                    let api = self.api.clone();
                    return Task::perform(
                        async move {
                            let res = api
                                .preview_order_margin(company_id, serde_json::Value::Array(items))
                                .await
                                .map_err(|e| e.to_string())?;
                            let pct = res.get("marginPercent").and_then(|v| v.as_f64()).unwrap_or(0.0);
                            let req = res.get("requiresApproval").and_then(|v| v.as_bool()).unwrap_or(false);
                            Ok((pct, req))
                        },
                        Message::OrderMarginPreviewLoaded,
                    );
                }
            }
            Message::OrderMarginPreviewLoaded(res) => {
                self.shell.orders.margin_busy = false;
                match res {
                    Ok(summary) => self.shell.orders.margin_preview = Some(summary),
                    Err(err) => {
                        return self.show_notice(err, NoticeKind::Error, Some(Duration::from_secs(5)), now);
                    }
                }
            }
            Message::AiStreamEvent(event) => match event {
                corevia_core::ai::AiStreamEvent::Chunk(delta) => {
                    if self.shell.ai.busy {
                        self.shell.ai.append_stream_chunk(&delta);
                        self.shell.start_scroll_bottom(Page::Assistant, false, now);
                    }
                }
                corevia_core::ai::AiStreamEvent::Done(reply) => {
                    self.ai_stream_handle = None;
                    native_platform::set_taskbar_busy(self.main_hwnd, false);
                    if !self.shell.ai.busy {
                        return Task::none();
                    }
                    let preview = corevia_core::ai::strip_markdown_preview(&reply.reply, 110);
                    self.shell.ai.apply_reply(reply);
                    self.shell.start_scroll_bottom(Page::Assistant, false, now);

                    let api = self.api.clone();
                    let refresh_sessions = Task::perform(
                        async move { api.ai_list_sessions().await.map_err(|e| e.to_string()) },
                        Message::AiSessionsLoaded,
                    );

                    let is_active =
                        self.main_focused && native_window::is_window_active(self.main_hwnd);
                    if !is_active {
                        desktop_notify::play_notification_sound();
                        desktop_notify::show_desktop_notification_with_target(
                            self.main_hwnd,
                            i18n::t("app.ai_assistant_replied"),
                            &preview,
                            native_tray::NotifyTarget::AiAssistant,
                        );
                        let notice_task = self.show_notice(
                            format!("{}: «{preview}»", i18n::t("app.ai_replied")),
                            NoticeKind::Success,
                            Some(Duration::from_secs(6)),
                            now,
                        );
                        return Task::batch([notice_task, refresh_sessions]);
                    }

                    return refresh_sessions;
                }
                corevia_core::ai::AiStreamEvent::Error(error) => {
                    self.ai_stream_handle = None;
                    native_platform::set_taskbar_busy(self.main_hwnd, false);
                    if self.shell.ai.busy {
                        self.shell.ai.apply_chat_error(error);
                    }
                }
            },
            Message::AuditLoaded(result) => match result {
                Ok(page) => self.shell.audit.apply_page(page),
                Err(error) => {
                    self.shell.audit.apply_error();
                    return self.show_notice(
                        error,
                        NoticeKind::Error,
                        Some(Duration::from_secs(6)),
                        now,
                    );
                }
            },
            Message::AuditFilterChanged(filter) => {
                if self.shell.audit.entity_filter != filter {
                    self.shell.audit.entity_filter = filter;
                    self.shell.audit.page = 0;
                    crate::components::animation::trigger_subtab_anim(
                        &mut self.shell.audit.content_anim,
                        now,
                    );
                }
                if self.authenticated && self.shell.session.can_administer {
                    return self.load_audit_task();
                }
            }
            Message::AuditSearchChanged(query) => {
                self.shell.audit.search_text = query;
                self.shell.audit.page = 0;
                if self.authenticated && self.shell.session.can_administer {
                    return self.load_audit_task();
                }
            }
            Message::AuditPageSelected(page) => {
                self.shell.audit.page = page;
                if self.authenticated && self.shell.session.can_administer {
                    return self.load_audit_task();
                }
            }
            Message::AuditRefresh => {
                if self.authenticated && self.shell.session.can_administer {
                    return self.load_audit_task();
                }
            }
            Message::AuditVerifyIntegrity => {
                if self.authenticated && self.shell.session.can_administer {
                    self.start_live("audit_verify", "audit.verify_integrity", "", now);
                    let api = self.api.clone();
                    return Task::perform(
                        async move { api.verify_audit_integrity().await.map_err(|e| e.to_string()) },
                        Message::AuditIntegrityVerified,
                    );
                }
            }
            Message::AuditIntegrityVerified(res) => match res {
                Ok((true, count, _)) => {
                    self.finish_live_ok(
                        "audit_verify",
                        i18n::tf("audit.integrity_ok", &[&count.to_string()]),
                        now,
                    );
                }
                Ok((false, _, broken)) => {
                    let id_str = broken.map(|id| id.to_string()).unwrap_or_else(|| "?".into());
                    self.finish_live_err(
                        "audit_verify",
                        i18n::tf("audit.integrity_broken", &[&id_str]),
                        now,
                    );
                }
                Err(e) => self.finish_live_err("audit_verify", e, now),
            },
            Message::UiScaleDelta(delta) => {
                let next = ((self.ui_scale + delta) * 20.0).round() / 20.0;
                self.ui_scale = next.clamp(0.85, 1.25);
                self.settings.ui_scale = self.ui_scale;
                let mut cfg = corevia_core::settings::AppSettings::load_or_create();
                cfg.ui_scale = self.ui_scale;
                cfg.save();
                let pct = (self.ui_scale * 100.0).round() as i32;
                self.shell.notifications.push_toast(
                    None,
                    i18n::tf("ui.zoom_level", &[&pct.to_string()]),
                    views::notifications::ToastTone::Info,
                    Some(Duration::from_secs(2)),
                    None,
                    String::new(),
                    now,
                );
            }
            Message::UiScaleReset => {
                self.ui_scale = 1.0;
                self.settings.ui_scale = 1.0;
                let mut cfg = corevia_core::settings::AppSettings::load_or_create();
                cfg.ui_scale = 1.0;
                cfg.save();
                self.shell.notifications.push_toast(
                    None,
                    i18n::tf("ui.zoom_level", &["100"]),
                    views::notifications::ToastTone::Info,
                    Some(Duration::from_secs(2)),
                    None,
                    String::new(),
                    now,
                );
            }
            Message::SettingsSetUiScale(scale) => {
                self.ui_scale = scale.clamp(0.85, 1.25);
                self.settings.ui_scale = self.ui_scale;
                let mut cfg = corevia_core::settings::AppSettings::load_or_create();
                cfg.ui_scale = self.ui_scale;
                cfg.save();
                let pct = (self.ui_scale * 100.0).round() as i32;
                self.shell.notifications.push_toast(
                    None,
                    i18n::tf("ui.zoom_level", &[&pct.to_string()]),
                    views::notifications::ToastTone::Info,
                    Some(Duration::from_secs(2)),
                    None,
                    String::new(),
                    now,
                );
            }
            Message::SettingsSetReducedMotion(enabled) => {
                self.settings.reduced_motion = enabled;
                let mut cfg = corevia_core::settings::AppSettings::load_or_create();
                cfg.reduced_motion = enabled;
                cfg.save();
            }
            Message::NotificationsToggleDnd => {
                self.shell.notifications.dnd_enabled = !self.shell.notifications.dnd_enabled;
                let enabled = self.shell.notifications.dnd_enabled;
                let mut cfg = corevia_core::settings::AppSettings::load_or_create();
                cfg.dnd_enabled = enabled;
                cfg.save();
                let key = if enabled {
                    "notifications.dnd_on"
                } else {
                    "notifications.dnd_off"
                };
                self.shell.notifications.push_toast(
                    None,
                    i18n::t(key).to_string(),
                    views::notifications::ToastTone::Info,
                    Some(Duration::from_secs(2)),
                    None,
                    String::new(),
                    now,
                );
            }
            Message::SettingsOpenAi => {
                if self.authenticated && self.shell.session.can_manage_ai() {
                    self.settings.close_panel(now);
                    self.settings.tab_opened_at = now;
                    self.shell.navigate(Page::Appearance, now);
                    return self.update(Message::SettingsSelectTab(settings::SettingsTab::Ai));
                }
            }
            Message::SettingsAiProviderSelected(provider) => {
                self.settings.select_ai_provider(provider);
            }
            Message::SettingsAiFieldChanged(field, value) => match field {
                settings::AiSettingsField::BaseUrl => self.settings.ai_base_url = value,
                settings::AiSettingsField::ApiKey => self.settings.ai_api_key = value,
                settings::AiSettingsField::Model => self.settings.ai_model = value,
            },
            Message::SettingsAiLoaded(result) => match result {
                Ok(loaded) => self.settings.apply_ai_settings(loaded, false),
                Err(error) => self.settings.apply_ai_error(error),
            },
            Message::SettingsAiSave => {
                if self.authenticated
                    && self.shell.session.can_manage_ai()
                    && !self.settings.ai_saving
                {
                    self.settings.ai_saving = true;
                    self.settings.ai_status_text.clear();
                    let api = self.api.clone();
                    let provider = self.settings.ai_provider;
                    let base_url = self.settings.ai_base_url.clone();
                    let api_key = self.settings.ai_api_key.clone();
                    let model = self.settings.ai_model.clone();
                    return Task::perform(
                        async move {
                            api.ai_save_settings(provider, &base_url, &api_key, &model, false)
                                .await
                                .map_err(|e| e.to_string())
                        },
                        Message::SettingsAiSaved,
                    );
                }
            }
            Message::SettingsAiSaved(result) => match result {
                Ok(saved) => {
                    self.settings.apply_ai_settings(saved, true);
                    let api = self.api.clone();
                    return Task::perform(
                        async move { api.ai_status().await.map_err(|e| e.to_string()) },
                        Message::AiStatusLoaded,
                    );
                }
                Err(error) => self.settings.apply_ai_error(error),
            },
            Message::SettingsAiCheck => {
                if self.authenticated
                    && self.shell.session.can_manage_ai()
                    && !self.settings.ai_checking
                {
                    self.settings.ai_checking = true;
                    self.settings.ai_status_text.clear();
                    self.shell.notifications.start_live_toast(
                        "ai_check",
                        i18n::t("settings.ai_section"),
                        i18n::t("common.loading"),
                        now,
                    );
                    let api = self.api.clone();
                    let provider = self.settings.ai_provider;
                    let base_url = self.settings.ai_base_url.clone();
                    let api_key = self.settings.ai_api_key.clone();
                    let model = self.settings.ai_model.clone();
                    return Task::perform(
                        async move {
                            api.ai_check_connection(provider, &base_url, &api_key, &model)
                                .await
                                .map_err(|e| e.to_string())
                        },
                        Message::SettingsAiChecked,
                    );
                }
            }
            Message::SettingsAiChecked(result) => match result {
                Ok(check) => {
                    let ok = check.connected;
                    self.settings.apply_ai_check(check);
                    self.shell.notifications.finish_live_toast(
                        "ai_check",
                        if ok {
                            i18n::t("common.ready")
                        } else {
                            i18n::t("notifications.error")
                        },
                        self.settings.ai_status_text.clone(),
                        if ok {
                            ToastTone::Success
                        } else {
                            ToastTone::Error
                        },
                        Duration::from_secs(5),
                        now,
                    );
                }
                Err(error) => {
                    self.settings.apply_ai_error(error);
                    self.shell.notifications.finish_live_toast(
                        "ai_check",
                        i18n::t("notifications.error"),
                        self.settings.ai_status_text.clone(),
                        ToastTone::Error,
                        Duration::from_secs(6),
                        now,
                    );
                }
            },
            Message::SettingsOpenMail => {
                if self.authenticated && self.shell.session.can_administer {
                    self.settings.close_panel(now);
                    self.settings.tab_opened_at = now;
                    self.shell.navigate(Page::Appearance, now);
                    return self.update(Message::SettingsSelectTab(settings::SettingsTab::Mail));
                }
            }
            Message::SettingsMailFieldChanged(field, value) => match field {
                settings::MailSettingsField::Host => self.settings.mail_host = value,
                settings::MailSettingsField::Port => self.settings.mail_port = value,
                settings::MailSettingsField::Username => self.settings.mail_username = value,
                settings::MailSettingsField::Password => self.settings.mail_password = value,
                settings::MailSettingsField::FromAddress => self.settings.mail_from_address = value,
                settings::MailSettingsField::FromName => self.settings.mail_from_name = value,
                settings::MailSettingsField::PublicBaseUrl => {
                    self.settings.mail_public_base_url = value
                }
                settings::MailSettingsField::TestRecipient => {
                    self.settings.mail_test_recipient = value
                }
            },
            Message::SettingsMailToggle(toggle) => match toggle {
                settings::MailSettingsToggle::Enabled => {
                    self.settings.mail_enabled = !self.settings.mail_enabled
                }
                settings::MailSettingsToggle::StartTls => {
                    self.settings.mail_starttls = !self.settings.mail_starttls
                }
                settings::MailSettingsToggle::SslEnabled => {
                    self.settings.mail_ssl_enabled = !self.settings.mail_ssl_enabled
                }
            },
            Message::SettingsMailLoaded(result) => match result {
                Ok((cfg, logs)) => {
                    self.settings.apply_mail_settings(cfg, false);
                    self.settings.mail_logs = logs;
                }
                Err(error) => self.settings.apply_mail_error(error),
            },
            Message::SettingsMailSave => {
                if self.authenticated
                    && self.shell.session.can_administer
                    && !self.settings.mail_saving
                {
                    let port = self.settings.mail_port.trim().parse::<u16>().unwrap_or(587);
                    let password = if self.settings.mail_password.trim().is_empty() {
                        None
                    } else {
                        Some(self.settings.mail_password.clone())
                    };
                    let input = corevia_core::mail::UpdateMailSettingsInput {
                        enabled: self.settings.mail_enabled,
                        host: self.settings.mail_host.clone(),
                        port,
                        username: self.settings.mail_username.clone(),
                        password,
                        clear_password: false,
                        from_address: self.settings.mail_from_address.clone(),
                        from_name: self.settings.mail_from_name.clone(),
                        starttls: self.settings.mail_starttls,
                        ssl_enabled: self.settings.mail_ssl_enabled,
                        public_base_url: self.settings.mail_public_base_url.clone(),
                    };
                    self.settings.mail_saving = true;
                    self.settings.mail_status_text.clear();
                    let api = self.api.clone();
                    return Task::perform(
                        async move {
                            api.mail_save_settings(&input)
                                .await
                                .map_err(|e| e.to_string())
                        },
                        Message::SettingsMailSaved,
                    );
                }
            }
            Message::SettingsMailSaved(result) => match result {
                Ok(saved) => self.settings.apply_mail_settings(saved, true),
                Err(error) => self.settings.apply_mail_error(error),
            },
            Message::SettingsMailSendTest => {
                if self.authenticated
                    && self.shell.session.can_administer
                    && !self.settings.mail_testing
                    && !self.settings.mail_test_recipient.trim().is_empty()
                {
                    self.settings.mail_testing = true;
                    self.settings.mail_status_text.clear();
                    self.shell.notifications.start_live_toast(
                        "mail_test",
                        i18n::t("settings.mail_section"),
                        i18n::t("common.loading"),
                        now,
                    );
                    let api = self.api.clone();
                    let recipient = self.settings.mail_test_recipient.clone();
                    return Task::perform(
                        async move {
                            api.mail_send_test(&recipient)
                                .await
                                .map_err(|e| e.to_string())
                        },
                        Message::SettingsMailTestSent,
                    );
                }
            }
            Message::SettingsMailTestSent(result) => match result {
                Ok(entry) => {
                    self.settings.mail_testing = false;
                    self.settings.mail_status_ok = Some(true);
                    let msg = format!("{}: {}", i18n::t("mail.test_sent"), entry.recipient_email);
                    self.settings.mail_status_text = msg.clone();
                    self.settings.mail_logs.insert(0, entry);
                    self.shell.notifications.finish_live_toast(
                        "mail_test",
                        i18n::t("common.ready"),
                        msg,
                        ToastTone::Success,
                        Duration::from_secs(5),
                        now,
                    );
                }
                Err(error) => {
                    self.settings.apply_mail_error(error.clone());
                    self.shell.notifications.finish_live_toast(
                        "mail_test",
                        i18n::t("notifications.error"),
                        error,
                        ToastTone::Error,
                        Duration::from_secs(6),
                        now,
                    );
                }
            },

            Message::UpdateChecked(Some(info)) => {
                logging::info(
                    "updater",
                    &format!("Update available: {} ({})", info.version, info.html_url),
                );
                return self.show_notice(
                    format!(
                        "Corevia {} · {}",
                        info.version,
                        i18n::t("app.new_corevia_version_available_download_on_github")
                    ),
                    NoticeKind::Success,
                    Some(Duration::from_secs(10)),
                    now,
                );
            }
            Message::UpdateChecked(None) => {}

            Message::GlobalSearchOpen => {
                if self.authenticated {
                    self.shell.palette.open_search(now);
                    let focus = operation::focus(views::command_palette::SEARCH_INPUT_ID);
                    if self.shell.palette.pins.is_empty() {
                        let api = self.api.clone();
                        return Task::batch([
                            focus,
                            Task::perform(
                                async move { api.list_pins().await.map_err(|e| e.to_string()) },
                                Message::PinsLoaded,
                            ),
                        ]);
                    }
                    return focus;
                }
            }
            Message::GlobalSearchClose => {
                self.shell.palette.close_search(now);
            }
            Message::GlobalSearchChanged(query) => {
                self.shell.palette.query = query.clone();
                self.shell.palette.selected_idx = 0;
                if query.trim().len() < 2 {
                    self.shell.palette.results.clear();
                    self.shell.palette.loading = false;
                } else {
                    self.shell.palette.loading = true;
                    let api = self.api.clone();
                    return Task::perform(
                        async move { api.global_search(&query).await.map_err(|e| e.to_string()) },
                        Message::GlobalSearchLoaded,
                    );
                }
            }
            Message::GlobalSearchLoaded(res) => {
                self.shell.palette.loading = false;
                self.shell.palette.selected_idx = 0;
                if let Ok(items) = res {
                    self.shell.palette.results = items;
                }
            }
            Message::GlobalSearchMove(delta) => {
                if self.shell.palette.open {
                    self.shell.palette.step_selection(delta);
                }
            }
            Message::GlobalSearchConfirm => {
                if self.shell.palette.open
                    && let Some(msg) = self.shell.palette.activate_selected()
                {
                    return self.update(msg);
                }
            }
            Message::GlobalSearchSelect(item) => {
                self.shell.palette.push_recent(item.clone());
                self.shell.palette.close_search(now);
                if item.category == "CLIENT"
                    && let Ok(cid) = item.id.parse::<i64>()
                {
                    return self.update(Message::ClientOpenTimeline(cid, item.title));
                }
                let target_page = match item.category.as_str() {
                    "CLIENT" => Page::Clients,
                    "ORDER" => Page::Deals,
                    "TASK" => Page::Tasks,
                    "PRODUCT" => Page::Products,
                    "COMPANY" => Page::Companies,
                    _ => Page::Dashboard,
                };
                return self.update(Message::Navigate(target_page));
            }

            Message::ClientOpenTimeline(client_id, client_name) => {
                if self.authenticated {
                    self.shell.clients.close_detail(now);
                    self.shell
                        .palette
                        .open_timeline(client_id, client_name, now);
                    let api = self.api.clone();
                    return Task::perform(
                        async move {
                            api.client_timeline(client_id)
                                .await
                                .map_err(|e| e.to_string())
                        },
                        Message::ClientTimelineLoaded,
                    );
                }
            }
            Message::ClientTimelineLoaded(res) => {
                self.shell.palette.timeline_loading = false;
                if let Ok(entries) = res {
                    self.shell.palette.timeline_entries = entries;
                }
            }
            Message::ClientNoteInputChanged(v) => {
                self.shell.palette.note_input = v;
            }
            Message::ClientNoteSubmit => {
                if let Some(cid) = self.shell.palette.timeline_client_id {
                    let content = self.shell.palette.note_input.trim().to_string();
                    if !content.is_empty() && !self.shell.palette.note_saving {
                        self.shell.palette.note_saving = true;
                        let api = self.api.clone();
                        return Task::perform(
                            async move {
                                api.add_client_note(cid, &content)
                                    .await
                                    .map_err(|e| e.to_string())
                            },
                            Message::ClientNoteSaved,
                        );
                    }
                }
            }
            Message::ClientNoteSaved(res) => {
                self.shell.palette.note_saving = false;
                match res {
                    Ok(()) => {
                        self.shell.palette.note_input.clear();
                        if let Some(cid) = self.shell.palette.timeline_client_id {
                            let api = self.api.clone();
                            return Task::perform(
                                async move {
                                    api.client_timeline(cid).await.map_err(|e| e.to_string())
                                },
                                Message::ClientTimelineLoaded,
                            );
                        }
                    }
                    Err(err) => {
                        return self.show_notice(
                            err,
                            NoticeKind::Error,
                            Some(Duration::from_secs(5)),
                            now,
                        );
                    }
                }
            }
            Message::ClientTimelineClose => {
                self.shell.palette.close_timeline(now);
            }

            Message::ChatPickAttachment => {
                if !self.shell.chats.sending && self.shell.chats.active_chat_id.is_some() {
                    return Task::perform(
                        async move {
                            let handle = rfd::AsyncFileDialog::new()
                                .set_title(i18n::t("app.choose_a_file_to_send_up_to_15_mb"))
                                .pick_file()
                                .await?;
                            let name = handle.file_name();
                            let bytes = handle.read().await;
                            Some((name, bytes))
                        },
                        Message::ChatAttachmentPicked,
                    );
                }
            }
            Message::ChatAttachmentPicked(picked) => {
                if let (Some((file_name, bytes)), Some(cid)) =
                    (picked, self.shell.chats.active_chat_id.clone())
                {
                    if bytes.len() > 15 * 1024 * 1024 {
                        return self.show_notice(
                            "app.file_exceeds_the_15_mb_limit",
                            NoticeKind::Error,
                            Some(Duration::from_secs(5)),
                            now,
                        );
                    }
                    let caption = self.shell.chats.input.trim().to_string();
                    self.shell.chats.input.clear();
                    self.shell.chats.sending = true;
                    let api = self.api.clone();
                    return Task::perform(
                        async move {
                            api.chat_upload_attachment(&cid, file_name, bytes, &caption)
                                .await
                                .map_err(|e| e.to_string())
                        },
                        Message::ChatSent,
                    );
                }
            }
            Message::ChatDownloadAttachment(chat_id, msg_id, file_name) => {
                let api = self.api.clone();
                return Task::perform(
                    async move {
                        let bytes = api
                            .chat_download_attachment(&chat_id, &msg_id)
                            .await
                            .map_err(|e| e.to_string())?;
                        let save = rfd::AsyncFileDialog::new()
                            .set_title(i18n::t("app.save_attachment"))
                            .set_file_name(&file_name)
                            .save_file()
                            .await;
                        match save {
                            Some(handle) => {
                                std::fs::write(handle.path(), &bytes)
                                    .map_err(|e| format!("{}: {e}", i18n::t("common.failed_to_save_file")))?;
                                Ok(format!("{}: {file_name}", i18n::t("app.file_saved")))
                            }
                            None => Ok(String::new()),
                        }
                    },
                    Message::ChatAttachmentDownloaded,
                );
            }
            Message::ChatAttachmentDownloaded(res) => match res {
                Ok(msg) if !msg.is_empty() => {
                    return self.show_notice(
                        msg,
                        NoticeKind::Success,
                        Some(Duration::from_secs(4)),
                        now,
                    );
                }
                Ok(_) => {}
                Err(err) => {
                    return self.show_notice(
                        err,
                        NoticeKind::Error,
                        Some(Duration::from_secs(5)),
                        now,
                    );
                }
            },

            Message::ExportExcel(kind) => {
                if self.authenticated {
                    let api = self.api.clone();
                    let default_name = format!("corevia-{kind}.xlsx");
                    return Task::perform(
                        async move {
                            let bytes = api.export_excel(&kind).await.map_err(|e| e.to_string())?;
                            let save = rfd::AsyncFileDialog::new()
                                .set_title(i18n::t("app.export_to_excel_xlsx"))
                                .set_file_name(&default_name)
                                .add_filter("Excel", &["xlsx"])
                                .save_file()
                                .await;
                            match save {
                                Some(handle) => {
                                    std::fs::write(handle.path(), &bytes)
                                        .map_err(|e| format!("{}: {e}", i18n::t("common.failed_to_save_file")))?;
                                    native_platform::reveal_in_file_manager(handle.path());
                                    Ok(format!("{}: {default_name}", i18n::t("app.export_saved")))
                                }
                                None => Ok(String::new()),
                            }
                        },
                        Message::ExportFinished,
                    );
                }
            }
            Message::ExportFinished(res) => match res {
                Ok(msg) if !msg.is_empty() => {
                    return self.show_notice(
                        msg,
                        NoticeKind::Success,
                        Some(Duration::from_secs(4)),
                        now,
                    );
                }
                Ok(_) => {}
                Err(err) => {
                    return self.show_notice(
                        err,
                        NoticeKind::Error,
                        Some(Duration::from_secs(5)),
                        now,
                    );
                }
            },

            Message::ProfileSessionsLoaded(res) => {
                self.shell.profile.sessions_loading = false;
                if let Ok(list) = res {
                    self.shell.profile.sessions = list;
                }
            }
            Message::ProfileMfaStatusLoaded(res) => {
                if let Ok(st) = res {
                    self.shell.profile.mfa_enabled = st.enabled;
                    self.shell.profile.mfa_remaining_codes = st.remaining_recovery_codes;
                }
            }
            Message::ProfilePasskeysLoaded(res) => {
                if let Ok(list) = res {
                    self.shell.profile.passkeys = list;
                }
            }
            Message::ProfilePasskeyLabelChanged(v) => {
                self.shell.profile.passkey_label = v;
            }
            Message::ProfilePasskeyAdd => {
                if !self.shell.profile.passkey_busy {
                    self.shell.profile.passkey_busy = true;
                    self.shell.profile.passkey_error.clear();
                    let api = self.api.clone();
                    let label = {
                        let raw = self.shell.profile.passkey_label.trim().to_string();
                        if raw.is_empty() {
                            "Passkey / Security Key".to_string()
                        } else {
                            raw
                        }
                    };
                    return Task::perform(
                        async move {
                            let opts = api.begin_passkey_register().await?;
                            let origin = api.origin_url().to_string();
                            let (tx, rx) = iced::futures::channel::oneshot::channel();
                            let opts_bg = opts.clone();
                            std::thread::spawn(move || {
                                let res = corevia_core::webauthn::make_credential(
                                    &opts_bg.rp_id,
                                    &opts_bg.rp_name,
                                    &origin,
                                    &opts_bg.challenge,
                                    &opts_bg.user_id,
                                    &opts_bg.username,
                                    &opts_bg.display_name,
                                    &opts_bg.exclude_credentials,
                                );
                                let _ = tx.send(res);
                            });
                            let created = rx
                                .await
                                .map_err(|_| "WebAuthn ceremony aborted".to_string())??;
                            api.finish_passkey_register(&opts.request_id, &label, &created)
                                .await
                        },
                        Message::ProfilePasskeyAdded,
                    );
                }
            }
            Message::ProfilePasskeyAdded(res) => {
                self.shell.profile.passkey_busy = false;
                match res {
                    Ok(entry) => {
                        self.shell.profile.passkeys.push(entry);
                        self.shell.profile.passkey_label.clear();
                        return self.show_notice(
                            i18n::t("profile.passkey_added").to_string(),
                            NoticeKind::Success,
                            Some(Duration::from_secs(3)),
                            now,
                        );
                    }
                    Err(e) => self.shell.profile.passkey_error = e,
                }
            }
            Message::ProfilePasskeyDelete(credential_id) => {
                if !self.shell.profile.passkey_busy {
                    self.shell.profile.passkey_busy = true;
                    self.shell.profile.passkey_error.clear();
                    let api = self.api.clone();
                    return Task::perform(
                        async move {
                            api.delete_passkey(&credential_id).await?;
                            Ok(credential_id)
                        },
                        Message::ProfilePasskeyDeleted,
                    );
                }
            }
            Message::ProfilePasskeyDeleted(res) => {
                self.shell.profile.passkey_busy = false;
                match res {
                    Ok(cid) => {
                        self.shell
                            .profile
                            .passkeys
                            .retain(|k| k.credential_id != cid);
                        return self.show_notice(
                            i18n::t("profile.passkey_deleted").to_string(),
                            NoticeKind::Success,
                            Some(Duration::from_secs(3)),
                            now,
                        );
                    }
                    Err(e) => self.shell.profile.passkey_error = e,
                }
            }
            Message::ProfileMfaBeginSetup => {
                self.shell.profile.mfa_busy = true;
                self.shell.profile.mfa_error.clear();
                let api = self.api.clone();
                return Task::perform(
                    async move { api.begin_mfa_setup().await },
                    Message::ProfileMfaSetupLoaded,
                );
            }
            Message::ProfileMfaSetupLoaded(res) => {
                self.shell.profile.mfa_busy = false;
                match res {
                    Ok(setup) => {
                        self.shell.profile.set_mfa_setup(setup.secret, setup.otpauth_uri);
                    }
                    Err(e) => self.shell.profile.mfa_error = e,
                }
            }
            Message::ProfileMfaCodeChanged(v) => self.shell.profile.mfa_code_input = v,
            Message::ProfileMfaConfirm => {
                let code = self.shell.profile.mfa_code_input.trim().to_string();
                if !code.is_empty() {
                    self.shell.profile.mfa_busy = true;
                    self.shell.profile.mfa_error.clear();
                    let api = self.api.clone();
                    return Task::perform(
                        async move { api.confirm_mfa_setup(&code).await },
                        Message::ProfileMfaConfirmed,
                    );
                }
            }
            Message::ProfileMfaConfirmed(res) => {
                self.shell.profile.mfa_busy = false;
                match res {
                    Ok(confirmed) => {
                        self.shell.profile.mfa_enabled = confirmed.enabled;
                        self.shell.profile.mfa_remaining_codes = confirmed.recovery_codes.len() as i64;
                        self.shell.profile.mfa_recovery_codes = confirmed.recovery_codes;
                        self.shell.profile.clear_mfa_setup();
                        return self.show_notice(
                            i18n::t("profile.mfa_enabled_ok").to_string(),
                            NoticeKind::Success,
                            Some(Duration::from_secs(4)),
                            now,
                        );
                    }
                    Err(e) => self.shell.profile.mfa_error = e,
                }
            }
            Message::ProfileMfaDisable => {
                let code = self.shell.profile.mfa_code_input.trim().to_string();
                if !code.is_empty() {
                    self.shell.profile.mfa_busy = true;
                    self.shell.profile.mfa_error.clear();
                    let api = self.api.clone();
                    return Task::perform(
                        async move { api.disable_mfa(&code).await },
                        Message::ProfileMfaDisabled,
                    );
                }
            }
            Message::ProfileMfaDisabled(res) => {
                self.shell.profile.mfa_busy = false;
                match res {
                    Ok(()) => {
                        self.shell.profile.mfa_enabled = false;
                        self.shell.profile.mfa_remaining_codes = 0;
                        self.shell.profile.mfa_recovery_codes.clear();
                        self.shell.profile.mfa_code_input.clear();
                        return self.show_notice(
                            i18n::t("profile.mfa_disabled_ok").to_string(),
                            NoticeKind::Success,
                            Some(Duration::from_secs(4)),
                            now,
                        );
                    }
                    Err(e) => self.shell.profile.mfa_error = e,
                }
            }
            Message::ProfileRevokeSession(session_id) => {
                self.shell.profile.sessions_loading = true;
                let api = self.api.clone();
                return Task::perform(
                    async move {
                        api.revoke_session(&session_id)
                            .await
                            .map_err(|e| e.to_string())
                    },
                    Message::ProfileSessionRevoked,
                );
            }
            Message::ProfileRevokeOtherSessions => {
                self.shell.profile.sessions_loading = true;
                let api = self.api.clone();
                return Task::perform(
                    async move {
                        api.revoke_other_sessions()
                            .await
                            .map_err(|e| e.to_string())
                    },
                    Message::ProfileSessionRevoked,
                );
            }
            Message::ProfileSessionRevoked(res) => {
                let api = self.api.clone();
                let reload = Task::perform(
                    async move { api.account_sessions().await.map_err(|e| e.to_string()) },
                    Message::ProfileSessionsLoaded,
                );
                return match res {
                    Ok(()) => {
                        Task::batch([
                            reload,
                            self.show_notice(
                                "app.session_revoked",
                                NoticeKind::Success,
                                Some(Duration::from_secs(3)),
                                now,
                            ),
                        ])
                    }
                    Err(err) => {
                        Task::batch([
                            reload,
                            self.show_notice(
                                err,
                                NoticeKind::Error,
                                Some(Duration::from_secs(5)),
                                now,
                            ),
                        ])
                    }
                }
            }

            Message::TasksToggleKanban => {
                self.shell.tasks.toggle_kanban(now);
            }
            Message::TasksCalStepMonth(delta) => {
                self.shell.tasks.board_cal_step_month(delta);
            }
            Message::TasksCalSelectDay(day) => {
                self.shell.tasks.board_cal_toggle_day(day);
            }
            Message::TasksCalToday => {
                self.shell.tasks.board_cal_jump_today();
            }
            Message::TaskQuickStatus(task_id, status) => {
                let is_done = matches!(status.as_str(), "COMPLETED" | "DONE");
                self.shell.tasks.animate_check(&task_id, is_done, now);
                let api = self.api.clone();
                return Task::perform(
                    async move {
                        api.change_task_status(&task_id, &status)
                            .await
                            .map_err(|e| e.to_string())
                    },
                    Message::TaskActionDone,
                );
            }
            Message::TaskDragStart(id) => {
                self.shell.tasks.dragging_task_id = Some(id);
                self.shell.tasks.drag_over_status = None;
            }
            Message::TaskDragHover(st) => {
                if self.shell.tasks.dragging_task_id.is_some() {
                    self.shell.tasks.drag_over_status = st;
                }
            }
            Message::TaskDragDrop(st) => {
                self.shell.tasks.drag_over_status = None;
                if let Some(id) = self.shell.tasks.dragging_task_id.take() {
                    return self.update(Message::TaskQuickStatus(id, st.to_string()));
                }
            }

            Message::ChatOpenGroupModal => {
                self.shell.chats.open_group_modal(now);
                if self.shell.chats.peers.is_empty() {
                    let api = self.api.clone();
                    return Task::perform(
                        async move { api.chat_peers().await.map_err(|e| e.to_string()) },
                        Message::ChatPeersLoaded,
                    );
                }
            }
            Message::ChatCloseGroupModal => {
                self.shell.chats.close_group_modal(now);
            }
            Message::ChatGroupTitleChanged(v) => {
                self.shell.chats.group_title = v;
            }
            Message::ChatGroupToggleMember(peer_id) => {
                self.shell.chats.toggle_group_member(peer_id);
            }
            Message::ChatCreateGroupSubmit => {
                if !self.shell.chats.group_creating {
                    let title = self.shell.chats.group_title.trim().to_string();
                    let members = self.shell.chats.group_member_ids.clone();
                    if !title.is_empty() && !members.is_empty() {
                        self.shell.chats.group_creating = true;
                        self.shell.chats.close_group_modal(now);
                        let api = self.api.clone();
                        return Task::perform(
                            async move {
                                api.chat_create_group(&title, &members)
                                    .await
                                    .map_err(|e| e.to_string())
                            },
                            Message::ChatOpened,
                        );
                    }
                }
            }

            Message::PinsLoaded(res) => {
                if let Ok(pins) = res {
                    self.shell.palette.pins = pins;
                }
            }
            Message::PinToggle {
                entity_type,
                entity_id,
                title,
                subtitle,
            } => {
                let api = self.api.clone();
                return Task::perform(
                    async move {
                        api.toggle_pin(&entity_type, &entity_id, &title, &subtitle)
                            .await
                            .map_err(|e| e.to_string())
                    },
                    Message::PinsLoaded,
                );
            }
            Message::PinOpen(pin) => {
                self.shell.palette.close_search(now);
                let item = corevia_core::platform::GlobalSearchResult {
                    category: pin.entity_type,
                    id: pin.entity_id,
                    title: pin.title,
                    subtitle: pin.subtitle,
                    link: String::new(),
                };
                return self.update(Message::GlobalSearchSelect(item));
            }

            // ── Leads & Pipeline ──
            Message::LeadsRefresh => return self.load_leads_task(),
            Message::LeadsLoaded(res) => {
                self.shell.leads.loading = false;
                match res {
                    Ok((page, pipe)) => {
                        self.shell.leads.total_elements = page.total_elements;
                        self.shell.leads.total_pages = page.total_pages.max(1);
                        self.shell.leads.page = page.zero_based_page();
                        self.shell.leads.items = page.content;
                        self.shell.leads.pipeline = pipe;
                    }
                    Err(e) => {
                        return self.show_notice(
                            e,
                            NoticeKind::Error,
                            Some(Duration::from_secs(6)),
                            now,
                        );
                    }
                }
            }
            Message::LeadFilterStage(stage) => {
                if self.shell.leads.stage_filter != stage {
                    self.shell.leads.stage_filter = stage;
                    self.shell.leads.page = 0;
                    crate::components::animation::trigger_subtab_anim(
                        &mut self.shell.leads.content_anim,
                        now,
                    );
                }
                return self.load_leads_task();
            }
            Message::LeadSearchChanged(v) => {
                self.shell.leads.search = v;
                self.shell.leads.page = 0;
                return self.load_leads_task();
            }
            Message::LeadsResetFilters => {
                self.shell.leads.search.clear();
                self.shell.leads.stage_filter = None;
                self.shell.leads.page = 0;
                return self.load_leads_task();
            }
            Message::LeadsPageSelected(page) => {
                self.shell.leads.page = page;
                return self.load_leads_task();
            }
            Message::LeadOpenCreate => self.shell.leads.open_create(now),
            Message::LeadCloseCreate => self.shell.leads.close_create(now),
            Message::LeadFormTitle(v) => self.shell.leads.form_title = v,
            Message::LeadFormContact(v) => self.shell.leads.form_contact = v,
            Message::LeadFormCompany(v) => self.shell.leads.form_company = v,
            Message::LeadFormEmail(v) => self.shell.leads.form_email = v,
            Message::LeadFormPhone(v) => self.shell.leads.form_phone = v,
            Message::LeadFormSource(v) => self.shell.leads.form_source = v,
            Message::LeadFormValue(v) => self.shell.leads.form_value = v,
            Message::LeadFormNotes(v) => self.shell.leads.form_notes = v,
            Message::LeadSubmitCreate => {
                let title = self.shell.leads.form_title.trim().to_string();
                if title.is_empty() {
                    self.shell.leads.form_error = i18n::t("common.required").to_string();
                    return Task::none();
                }
                let expected_value = self
                    .shell
                    .leads
                    .form_value
                    .trim()
                    .replace(',', ".")
                    .parse::<f64>()
                    .unwrap_or(0.0)
                    .max(0.0);
                let opt = |s: &str| {
                    let t = s.trim();
                    (!t.is_empty()).then(|| t.to_string())
                };
                let input = corevia_core::growth::CreateLeadInput {
                    title,
                    contact_name: opt(&self.shell.leads.form_contact),
                    company_name: opt(&self.shell.leads.form_company),
                    email: opt(&self.shell.leads.form_email),
                    phone: opt(&self.shell.leads.form_phone),
                    source: opt(&self.shell.leads.form_source),
                    stage: "NEW".to_string(),
                    expected_value,
                    currency: self.shell.leads.form_currency.clone(),
                    notes: opt(&self.shell.leads.form_notes),
                };
                self.shell.leads.busy = true;
                self.shell.leads.form_error.clear();
                self.start_live("lead", "leads.create_lead", input.title.clone(), now);
                let api = self.api.clone();
                return Task::perform(
                    async move {
                        api.create_lead(&input)
                            .await
                            .map(|_| "leads.created")
                            .map_err(|e| e.to_string())
                    },
                    Message::LeadMutated,
                );
            }
            Message::LeadAdvanceStage(id, stage) => {
                self.shell.leads.busy = true;
                self.start_live("lead", "common.save", "", now);
                let api = self.api.clone();
                return Task::perform(
                    async move {
                        api.update_lead_stage(id, stage)
                            .await
                            .map(|_| "common.saved")
                            .map_err(|e| e.to_string())
                    },
                    Message::LeadMutated,
                );
            }
            Message::LeadDragStart(id) => {
                self.shell.leads.dragging_lead_id = Some(id);
                self.shell.leads.drag_over_stage = None;
            }
            Message::LeadDragHover(stage) => {
                if self.shell.leads.dragging_lead_id.is_some() {
                    self.shell.leads.drag_over_stage = stage;
                }
            }
            Message::LeadDragDrop(stage) => {
                self.shell.leads.drag_over_stage = None;
                if let Some(id) = self.shell.leads.dragging_lead_id.take() {
                    return self.update(Message::LeadAdvanceStage(id, stage));
                }
            }
            Message::LeadConvert(id) => {
                self.shell.leads.busy = true;
                self.start_live("lead", "leads.convert", "", now);
                let api = self.api.clone();
                return Task::perform(
                    async move {
                        api.convert_lead_to_client(id)
                            .await
                            .map(|_| "leads.converted")
                            .map_err(|e| e.to_string())
                    },
                    Message::LeadMutated,
                );
            }
            Message::LeadDelete(id) => {
                self.shell.leads.busy = true;
                self.start_live("lead", "common.delete", "", now);
                let api = self.api.clone();
                return Task::perform(
                    async move {
                        api.delete_lead(id)
                            .await
                            .map(|_| "leads.deleted")
                            .map_err(|e| e.to_string())
                    },
                    Message::LeadMutated,
                );
            }
            Message::LeadMutated(res) => {
                self.shell.leads.busy = false;
                match res {
                    Ok(key) => {
                        self.shell.leads.close_create(now);
                        self.finish_live_ok("lead", i18n::t(key), now);
                        return self.load_leads_task();
                    }
                    Err(e) => {
                        self.shell.leads.form_error = e.clone();
                        self.finish_live_err("lead", e, now);
                    }
                }
            }

            // ── Commercial Quotes ──
            Message::QuotesRefresh => return self.load_quotes_task(),
            Message::QuotesLoaded(res) => {
                self.shell.quotes.loading = false;
                match res {
                    Ok(page) => {
                        self.shell.quotes.total_elements = page.total_elements;
                        self.shell.quotes.total_pages = page.total_pages.max(1);
                        self.shell.quotes.page = page.zero_based_page();
                        self.shell.quotes.items = page.content;
                    }
                    Err(e) => {
                        return self.show_notice(
                            e,
                            NoticeKind::Error,
                            Some(Duration::from_secs(6)),
                            now,
                        );
                    }
                }
            }
            Message::QuoteFilterStatus(st) => {
                if self.shell.quotes.status_filter != st {
                    self.shell.quotes.status_filter = st;
                    self.shell.quotes.page = 0;
                    crate::components::animation::trigger_subtab_anim(
                        &mut self.shell.quotes.content_anim,
                        now,
                    );
                }
                return self.load_quotes_task();
            }
            Message::QuotesPageSelected(page) => {
                self.shell.quotes.page = page;
                return self.load_quotes_task();
            }
            Message::QuoteOpenCreate => {
                self.shell.quotes.open_create(now);
                let mut tasks = Vec::new();
                if self.shell.companies.items.is_empty() {
                    tasks.push(self.load_companies_task(now));
                }
                if self.shell.clients.items.is_empty() {
                    tasks.push(self.load_clients_task(now));
                }
                if self.shell.products.items.is_empty() {
                    tasks.push(self.load_products_task(now));
                }
                if !tasks.is_empty() {
                    return Task::batch(tasks);
                }
            }
            Message::QuoteCloseCreate => self.shell.quotes.close_create(now),
            Message::QuoteCycleCompany => {
                let len = self.shell.companies.items.len();
                if len > 0 {
                    self.shell.quotes.selected_company_idx = (self.shell.quotes.selected_company_idx + 1) % len;
                }
            }
            Message::QuoteCycleClient => {
                let len = self.shell.clients.items.len();
                if len > 0 {
                    self.shell.quotes.selected_client_idx = (self.shell.quotes.selected_client_idx + 1) % len;
                }
            }
            Message::QuoteCycleProduct => {
                let len = self.shell.products.items.len();
                if len > 0 {
                    self.shell.quotes.selected_product_idx = (self.shell.quotes.selected_product_idx + 1) % len;
                }
            }
            Message::QuoteFormQty(v) => self.shell.quotes.form_qty = v,
            Message::QuoteFormVat(v) => self.shell.quotes.form_vat = v,
            Message::QuoteFormDiscount(v) => self.shell.quotes.form_discount = v,
            Message::QuoteFormNotes(v) => self.shell.quotes.form_notes = v,
            Message::QuoteSubmitCreate => {
                let company_id = self
                    .shell
                    .companies
                    .items
                    .get(self.shell.quotes.selected_company_idx)
                    .and_then(|c| c.id.parse::<i64>().ok());
                let client_id = self
                    .shell
                    .clients
                    .items
                    .get(self.shell.quotes.selected_client_idx)
                    .and_then(|c| c.id.parse::<i64>().ok());
                let product_id = self
                    .shell
                    .products
                    .items
                    .get(self.shell.quotes.selected_product_idx)
                    .and_then(|p| p.id.parse::<i64>().ok());
                let (Some(company_id), Some(client_id), Some(product_id)) = (company_id, client_id, product_id) else {
                    self.shell.quotes.form_error = i18n::t("orders.check_selected_products_quantity_and_vat_rate").to_string();
                    return Task::none();
                };
                let quantity = self.shell.quotes.form_qty.trim().replace(',', ".").parse::<f64>().unwrap_or(1.0).max(0.01);
                let vat_rate = self.shell.quotes.form_vat.trim().replace(',', ".").parse::<f64>().unwrap_or(0.0).clamp(0.0, 100.0);
                let discount_percent = self.shell.quotes.form_discount.trim().replace(',', ".").parse::<f64>().unwrap_or(0.0).clamp(0.0, 100.0);
                let notes = {
                    let t = self.shell.quotes.form_notes.trim();
                    (!t.is_empty()).then(|| t.to_string())
                };
                let input = corevia_core::growth::CreateQuoteInput {
                    company_id,
                    client_id,
                    currency: "EUR".to_string(),
                    discount_percent,
                    notes,
                    items: vec![corevia_core::growth::CreateQuoteItemInput {
                        product_id,
                        quantity,
                        vat_rate,
                    }],
                };
                self.shell.quotes.busy = true;
                self.shell.quotes.form_error.clear();
                self.start_live("quote", "common.create", "", now);
                let api = self.api.clone();
                return Task::perform(
                    async move {
                        api.create_quote(&input)
                            .await
                            .map(|_| "quotes.created")
                            .map_err(|e| e.to_string())
                    },
                    Message::QuoteMutated,
                );
            }
            Message::QuoteSetStatus(id, st) => {
                self.shell.quotes.busy = true;
                self.start_live("quote", "common.save", "", now);
                let api = self.api.clone();
                return Task::perform(
                    async move {
                        api.update_quote_status(id, st)
                            .await
                            .map(|_| "common.saved")
                            .map_err(|e| e.to_string())
                    },
                    Message::QuoteMutated,
                );
            }
            Message::QuoteConvertToOrder(id) => {
                self.shell.quotes.busy = true;
                self.start_live("quote", "quotes.convert", "", now);
                let api = self.api.clone();
                return Task::perform(
                    async move {
                        api.convert_quote_to_order(id)
                            .await
                            .map(|_| "quotes.converted")
                            .map_err(|e| e.to_string())
                    },
                    Message::QuoteMutated,
                );
            }
            Message::QuoteDelete(id) => {
                self.shell.quotes.busy = true;
                self.start_live("quote", "common.delete", "", now);
                let api = self.api.clone();
                return Task::perform(
                    async move {
                        api.delete_quote(id)
                            .await
                            .map(|_| "quotes.deleted")
                            .map_err(|e| e.to_string())
                    },
                    Message::QuoteMutated,
                );
            }
            Message::QuoteCopyPortalLink(id) => {
                self.shell.quotes.busy = true;
                let api = self.api.clone();
                return Task::perform(
                    async move { api.quote_portal_link(id).await.map_err(|e| e.to_string()) },
                    Message::PortalLinkReady,
                );
            }
            Message::QuoteSendEmail(id) => {
                self.shell.quotes.busy = true;
                self.start_live("mail", "mail.send", "", now);
                let api = self.api.clone();
                return Task::perform(
                    async move {
                        api.quote_send_email(id, None)
                            .await
                            .map(|entry| (entry, true))
                            .map_err(|e| e.to_string())
                    },
                    Message::EmailActionDone,
                );
            }
            Message::OrderCopyPortalLink(id_str) => {
                if let Ok(id) = id_str.parse::<i64>() {
                    let api = self.api.clone();
                    return Task::perform(
                        async move { api.order_portal_link(id).await.map_err(|e| e.to_string()) },
                        Message::PortalLinkReady,
                    );
                }
            }
            Message::PaymentSendReminder(id_str) => {
                if let Ok(id) = id_str.parse::<i64>() {
                    let api = self.api.clone();
                    return Task::perform(
                        async move {
                            api.invoice_send_reminder(id, None)
                                .await
                                .map(|entry| (entry, false))
                                .map_err(|e| e.to_string())
                        },
                        Message::EmailActionDone,
                    );
                }
            }
            Message::PortalLinkReady(res) => {
                self.shell.quotes.busy = false;
                return match res {
                    Ok(link) => {
                        self.clipboard_secret_seq = self.clipboard_secret_seq.wrapping_add(1);
                        let seq = self.clipboard_secret_seq;
                        let copy = iced::clipboard::write(link.url.clone());
                        let clear_later = Task::perform(
                            async move {
                                corevia_api::sleep_ms(45_000).await;
                                seq
                            },
                            Message::ClearClipboardIfUnchanged,
                        );
                        let notice = self.show_notice(
                            format!("{}: {}", i18n::t("portal.link_copied"), link.url),
                            NoticeKind::Success,
                            Some(Duration::from_secs(5)),
                            now,
                        );
                        Task::batch([copy, notice, clear_later])
                    }
                    Err(e) => {
                        self.show_notice(e, NoticeKind::Error, Some(Duration::from_secs(5)), now)
                    }
                }
            }
            Message::EmailActionDone(res) => {
                self.shell.quotes.busy = false;
                match res {
                    Ok((entry, reload_quotes)) => {
                        self.finish_live_ok(
                            "mail",
                            format!("{}: {}", i18n::t("mail.email_sent"), entry.recipient_email),
                            now,
                        );
                        if reload_quotes {
                            return self.load_quotes_task();
                        }
                    }
                    Err(e) => self.finish_live_err("mail", e, now),
                }
            }
            Message::QuoteMutated(res) => {
                self.shell.quotes.busy = false;
                match res {
                    Ok(key) => {
                        self.shell.quotes.close_create(now);
                        self.finish_live_ok("quote", i18n::t(key), now);
                        return self.load_quotes_task();
                    }
                    Err(e) => {
                        self.shell.quotes.form_error = e.clone();
                        self.finish_live_err("quote", e, now);
                    }
                }
            }

            // ── Webhooks & API Keys ──
            Message::WebhooksRefresh => return self.load_webhooks_task(),
            Message::WebhooksLoaded(res) => {
                self.shell.webhooks.loading = false;
                match res {
                    Ok((keys, subs, deliveries_page, rabbitmq, catalog)) => {
                        self.shell.webhooks.api_keys = keys;
                        self.shell.webhooks.subscriptions = subs;
                        self.shell.webhooks.deliveries_total_elements = deliveries_page.total_elements;
                        self.shell.webhooks.deliveries_total_pages = deliveries_page.total_pages.max(1);
                        self.shell.webhooks.deliveries_page = deliveries_page.zero_based_page();
                        self.shell.webhooks.deliveries = deliveries_page.content;
                        self.shell.webhooks.rabbitmq = rabbitmq;
                        self.shell.webhooks.event_catalog = catalog;
                    }
                    Err(e) => {
                        return self.show_notice(
                            e,
                            NoticeKind::Error,
                            Some(Duration::from_secs(6)),
                            now,
                        );
                    }
                }
            }
            Message::WebhookDeliveriesPageSelected(page) => {
                self.shell.webhooks.deliveries_page = page;
                return self.load_webhooks_task();
            }
            Message::WebhookKeyNameChanged(v) => self.shell.webhooks.new_key_name = v,
            Message::WebhookCreateKey => {
                let name = self.shell.webhooks.new_key_name.trim().to_string();
                if !name.is_empty() {
                    self.shell.webhooks.busy = true;
                    self.start_live("webhook", "common.create", name.clone(), now);
                    let api = self.api.clone();
                    return Task::perform(
                        async move { api.create_api_key(&name).await.map_err(|e| e.to_string()) },
                        Message::WebhookKeyCreated,
                    );
                }
            }
            Message::WebhookKeyCreated(res) => {
                self.shell.webhooks.busy = false;
                match res {
                    Ok(created) => {
                        self.shell.webhooks.new_key_name.clear();
                        self.shell.webhooks.revealed_secret = Some(created.raw_key);
                        self.finish_live_ok("webhook", i18n::t("webhooks.key_created"), now);
                        return self.load_webhooks_task();
                    }
                    Err(e) => self.finish_live_err("webhook", e, now),
                }
            }
            Message::WebhookRevokeKey(id) => {
                self.shell.webhooks.busy = true;
                self.start_live("webhook", "common.delete", "", now);
                let api = self.api.clone();
                return Task::perform(
                    async move {
                        api.revoke_api_key(id)
                            .await
                            .map(|_| "webhooks.key_revoked")
                            .map_err(|e| e.to_string())
                    },
                    Message::WebhookMutated,
                );
            }
            Message::WebhookSubNameChanged(v) => self.shell.webhooks.new_sub_name = v,
            Message::WebhookSubUrlChanged(v) => self.shell.webhooks.new_sub_url = v,
            Message::WebhookSubEventsChanged(v) => self.shell.webhooks.new_sub_events = v,
            Message::WebhookAppendEvent(ev) => {
                let current = self.shell.webhooks.new_sub_events.trim();
                if current.is_empty() || current == "crm.#" || current == "*" {
                    self.shell.webhooks.new_sub_events = ev;
                } else if !current.split(',').any(|p| p.trim() == ev) {
                    self.shell.webhooks.new_sub_events = format!("{current}, {ev}");
                }
            }
            Message::WebhookCreateSub => {
                let name = self.shell.webhooks.new_sub_name.trim().to_string();
                let url = self.shell.webhooks.new_sub_url.trim().to_string();
                let events = self.shell.webhooks.new_sub_events.trim().to_string();
                if !name.is_empty() && !url.is_empty() {
                    self.shell.webhooks.busy = true;
                    self.start_live("webhook", "common.create", name.clone(), now);
                    let api = self.api.clone();
                    return Task::perform(
                        async move {
                            api.create_webhook_subscription(&name, &url, &events)
                                .await
                                .map_err(|e| e.to_string())
                        },
                        Message::WebhookSubCreated,
                    );
                }
            }
            Message::WebhookSubCreated(res) => {
                self.shell.webhooks.busy = false;
                match res {
                    Ok(created) => {
                        self.shell.webhooks.new_sub_name.clear();
                        self.shell.webhooks.new_sub_url.clear();
                        self.shell.webhooks.revealed_secret = Some(created.signing_secret);
                        self.finish_live_ok("webhook", i18n::t("webhooks.sub_created"), now);
                        return self.load_webhooks_task();
                    }
                    Err(e) => self.finish_live_err("webhook", e, now),
                }
            }
            Message::WebhookDeleteSub(id) => {
                self.shell.webhooks.busy = true;
                self.start_live("webhook", "common.delete", "", now);
                let api = self.api.clone();
                return Task::perform(
                    async move {
                        api.delete_webhook_subscription(id)
                            .await
                            .map(|_| "webhooks.sub_deleted")
                            .map_err(|e| e.to_string())
                    },
                    Message::WebhookMutated,
                );
            }
            Message::WebhookTestSub(id) => {
                self.shell.webhooks.busy = true;
                self.start_live("webhook", "webhooks.test", "", now);
                let api = self.api.clone();
                return Task::perform(
                    async move {
                        api.test_webhook_subscription(id)
                            .await
                            .map(|_| "webhooks.test_sent")
                            .map_err(|e| e.to_string())
                    },
                    Message::WebhookMutated,
                );
            }
            Message::WebhookRetryDelivery(id) => {
                self.shell.webhooks.busy = true;
                self.start_live("webhook", "common.retry", "", now);
                let api = self.api.clone();
                return Task::perform(
                    async move {
                        api.retry_webhook_delivery(id)
                            .await
                            .map(|_| "webhooks.delivery_retried")
                            .map_err(|e| e.to_string())
                    },
                    Message::WebhookMutated,
                );
            }
            Message::RabbitMqReplayDlq(queue_name) => {
                self.shell.webhooks.busy = true;
                self.start_live("webhook", "common.retry", queue_name.clone(), now);
                let api = self.api.clone();
                return Task::perform(
                    async move {
                        api.replay_rabbitmq_dlq(&queue_name, 50)
                            .await
                            .map(|_| "rabbitmq.dlq_replayed")
                            .map_err(|e| e.to_string())
                    },
                    Message::WebhookMutated,
                );
            }
            Message::RabbitMqPurgeDlq(queue_name) => {
                self.shell.webhooks.busy = true;
                self.start_live("webhook", "common.delete", queue_name.clone(), now);
                let api = self.api.clone();
                return Task::perform(
                    async move {
                        api.purge_rabbitmq_dlq(&queue_name)
                            .await
                            .map(|_| "rabbitmq.dlq_purged")
                            .map_err(|e| e.to_string())
                    },
                    Message::WebhookMutated,
                );
            }
            Message::RabbitMqRetryOutbox => {
                self.shell.webhooks.busy = true;
                self.start_live("webhook", "common.retry", "", now);
                let api = self.api.clone();
                return Task::perform(
                    async move {
                        api.retry_failed_outbox()
                            .await
                            .map(|_| "rabbitmq.outbox_retried")
                            .map_err(|e| e.to_string())
                    },
                    Message::WebhookMutated,
                );
            }
            Message::WebhookCopySecret(secret) => {
                self.clipboard_secret_seq = self.clipboard_secret_seq.wrapping_add(1);
                let seq = self.clipboard_secret_seq;
                let copy = iced::clipboard::write(secret);
                let clear_later = Task::perform(
                    async move {
                        corevia_api::sleep_ms(45_000).await;
                        seq
                    },
                    Message::ClearClipboardIfUnchanged,
                );
                let notice = self.show_notice(
                    i18n::t("security.secret_copied_autoclear").to_string(),
                    NoticeKind::Success,
                    Some(Duration::from_secs(4)),
                    now,
                );
                return Task::batch([copy, clear_later, notice]);
            }
            Message::WebhookMutated(res) => {
                self.shell.webhooks.busy = false;
                match res {
                    Ok(key) => {
                        self.finish_live_ok("webhook", i18n::t(key), now);
                        return self.load_webhooks_task();
                    }
                    Err(e) => self.finish_live_err("webhook", e, now),
                }
            }

            // ── CSV / Excel Bulk Import ──
            Message::ImportClientsPick => {
                let api = self.api.clone();
                return Task::perform(
                    async move {
                        let handle = rfd::AsyncFileDialog::new()
                            .add_filter("CSV / Excel", &["csv", "xlsx"])
                            .pick_file()
                            .await;
                        let Some(file) = handle else {
                            return Err(String::new());
                        };
                        let name = file.file_name();
                        let bytes = file.read().await;
                        api.import_clients_file(name, bytes)
                            .await
                            .map_err(|e| e.to_string())
                    },
                    Message::ImportClientsDone,
                );
            }
            Message::ImportClientsDone(res) => match res {
                Ok(report) => {
                    let msg = i18n::tf(
                        "import.clients_done",
                        &[&report.created.to_string(), &report.skipped.to_string()],
                    );
                    let notice = self.show_notice(msg, NoticeKind::Success, Some(Duration::from_secs(6)), now);
                    return Task::batch([notice, self.load_clients_task(now)]);
                }
                Err(e) if !e.is_empty() => {
                    return self.show_notice(e, NoticeKind::Error, Some(Duration::from_secs(6)), now);
                }
                Err(_) => {}
            },
            Message::ImportProductsPick => {
                let api = self.api.clone();
                return Task::perform(
                    async move {
                        let handle = rfd::AsyncFileDialog::new()
                            .add_filter("CSV / Excel", &["csv", "xlsx"])
                            .pick_file()
                            .await;
                        let Some(file) = handle else {
                            return Err(String::new());
                        };
                        let name = file.file_name();
                        let bytes = file.read().await;
                        api.import_products_file(name, bytes)
                            .await
                            .map_err(|e| e.to_string())
                    },
                    Message::ImportProductsDone,
                );
            }
            Message::ImportProductsDone(res) => match res {
                Ok(report) => {
                    let msg = i18n::tf(
                        "import.products_done",
                        &[
                            &report.created.to_string(),
                            &report.updated.to_string(),
                            &report.skipped.to_string(),
                        ],
                    );
                    let notice = self.show_notice(msg, NoticeKind::Success, Some(Duration::from_secs(6)), now);
                    return Task::batch([notice, self.load_products_task(now)]);
                }
                Err(e) if !e.is_empty() => {
                    return self.show_notice(e, NoticeKind::Error, Some(Duration::from_secs(6)), now);
                }
                Err(_) => {}
            },

            // ── Customization & Recycle Bin ──
            Message::CustomRefresh => return self.load_customization_task(),
            Message::CustomLoaded(res) => {
                self.shell.customization.loading = false;
                match res {
                    Ok((tags, defs, trash, modules, roles, perms, templates, auto_rules, oidc, rag)) => {
                        for m in &modules {
                            self.shell
                                .enabled_features
                                .insert(m.module_key.clone(), m.enabled);
                        }
                        self.shell.customization.tags = tags;
                        self.shell.customization.definitions = defs;
                        self.shell.customization.trash = trash;
                        self.shell.customization.modules = modules;
                        self.shell.customization.roles = roles;
                        self.shell.customization.available_permissions = perms;
                        self.shell.customization.templates = templates;
                        self.shell.customization.automation_rules = auto_rules;
                        self.shell.customization.oidc_providers = oidc;
                        self.shell.customization.rag_status = rag;
                    }
                    Err(e) => {
                        return self.show_notice(
                            e,
                            NoticeKind::Error,
                            Some(Duration::from_secs(6)),
                            now,
                        );
                    }
                }
            }
            Message::FeaturesLoaded(res) => {
                if let Ok(map) = res {
                    self.shell.enabled_features = map;
                }
            }
            Message::CustomToggleModule(module_key, enabled) => {
                self.shell.customization.busy = true;
                let api = self.api.clone();
                return Task::perform(
                    async move { api.set_module_flag(&module_key, enabled).await },
                    Message::CustomModuleToggled,
                );
            }
            Message::CustomModuleToggled(res) => {
                self.shell.customization.busy = false;
                match res {
                    Ok(updated) => {
                        self.shell
                            .enabled_features
                            .insert(updated.module_key.clone(), updated.enabled);
                        if let Some(existing) = self
                            .shell
                            .customization
                            .modules
                            .iter_mut()
                            .find(|m| m.module_key == updated.module_key)
                        {
                            *existing = updated;
                        }
                        return self.show_notice(
                            i18n::t("custom.module_updated").to_string(),
                            NoticeKind::Success,
                            Some(Duration::from_secs(3)),
                            now,
                        );
                    }
                    Err(e) => {
                        return self.show_notice(
                            e,
                            NoticeKind::Error,
                            Some(Duration::from_secs(6)),
                            now,
                        );
                    }
                }
            }
            Message::CustomRoleCodeChanged(v) => self.shell.customization.new_role_code = v,
            Message::CustomRoleNameChanged(v) => self.shell.customization.new_role_name = v,
            Message::CustomRoleDescChanged(v) => self.shell.customization.new_role_desc = v,
            Message::CustomRoleTogglePerm(code) => {
                if let Some(pos) = self
                    .shell
                    .customization
                    .new_role_perms
                    .iter()
                    .position(|p| p == &code)
                {
                    self.shell.customization.new_role_perms.remove(pos);
                } else {
                    self.shell.customization.new_role_perms.push(code);
                }
            }
            Message::CustomCreateRole => {
                let code = self.shell.customization.new_role_code.trim().to_string();
                let name = self.shell.customization.new_role_name.trim().to_string();
                let desc = self.shell.customization.new_role_desc.trim().to_string();
                let perms = self.shell.customization.new_role_perms.clone();
                if !code.is_empty() && !name.is_empty() {
                    self.shell.customization.busy = true;
                    let api = self.api.clone();
                    return Task::perform(
                        async move {
                            api.create_rbac_role(&code, &name, &desc, &perms)
                                .await
                                .map(|_| "custom.role_created")
                        },
                        Message::CustomMutated,
                    );
                }
            }
            Message::CustomDeleteRole(id) => {
                self.shell.customization.busy = true;
                let api = self.api.clone();
                return Task::perform(
                    async move {
                        api.delete_rbac_role(id)
                            .await
                            .map(|_| "custom.role_deleted")
                    },
                    Message::CustomMutated,
                );
            }
            Message::CustomResetTemplateBinary(code) => {
                self.shell.customization.busy = true;
                let api = self.api.clone();
                return Task::perform(
                    async move {
                        api.reset_template_binary(&code)
                            .await
                            .map(|_| "custom.tpl_reset_done")
                    },
                    Message::CustomMutated,
                );
            }
            Message::CustomUploadTemplatePick(code) => {
                self.shell.customization.busy = true;
                let api = self.api.clone();
                return Task::perform(
                    async move {
                        let handle = rfd::AsyncFileDialog::new()
                            .add_filter("Templates", &["docx", "xlsx", "html"])
                            .pick_file()
                            .await;
                        let Some(file) = handle else {
                            return Err(String::new());
                        };
                        let name = file.file_name();
                        let bytes = file.read().await;
                        api.upload_template_binary(&code, name, bytes).await
                    },
                    Message::CustomTemplateUploaded,
                );
            }
            Message::CustomTemplateUploaded(res) => {
                self.shell.customization.busy = false;
                match res {
                    Ok(_) => {
                        let notice = self.show_notice(
                            i18n::t("custom.tpl_uploaded").to_string(),
                            NoticeKind::Success,
                            Some(Duration::from_secs(3)),
                            now,
                        );
                        return Task::batch([notice, self.load_customization_task()]);
                    }
                    Err(e) if !e.is_empty() => {
                        return self.show_notice(e, NoticeKind::Error, Some(Duration::from_secs(5)), now);
                    }
                    Err(_) => {}
                }
            }
            Message::CustomDownloadTemplateBinary(code) => {
                self.shell.customization.busy = true;
                let api = self.api.clone();
                let ext = self
                    .shell
                    .customization
                    .templates
                    .iter()
                    .find(|t| t.code == code)
                    .map(|t| if t.kind == "XLSX" { "xlsx" } else { "docx" })
                    .unwrap_or("docx");
                let default_name = format!("{}.{}", code.to_lowercase(), ext);
                return Task::perform(
                    async move {
                        let bytes = api.download_template_binary(&code).await?;
                        let handle = rfd::AsyncFileDialog::new()
                            .set_file_name(&default_name)
                            .add_filter("Template", &[ext])
                            .save_file()
                            .await;
                        let Some(file) = handle else {
                            return Err(String::new());
                        };
                        file.write(&bytes)
                            .await
                            .map_err(|e| format!("Failed to save file: {e}"))?;
                        Ok(default_name)
                    },
                    Message::CustomTemplateDownloaded,
                );
            }
            Message::CustomTemplateDownloaded(res) => {
                self.shell.customization.busy = false;
                match res {
                    Ok(_) => {
                        return self.show_notice(
                            i18n::t("custom.tpl_downloaded").to_string(),
                            NoticeKind::Success,
                            Some(Duration::from_secs(3)),
                            now,
                        );
                    }
                    Err(e) if !e.is_empty() => {
                        return self.show_notice(e, NoticeKind::Error, Some(Duration::from_secs(5)), now);
                    }
                    Err(_) => {}
                }
            }
            Message::CustomEditTemplate(code) => {
                if let Some(tpl) = self
                    .shell
                    .customization
                    .templates
                    .iter()
                    .find(|t| t.code == code)
                    .cloned()
                {
                    let subject = tpl.subject_template.unwrap_or_default();
                    let body = tpl.body_template.unwrap_or_default();
                    self.shell.customization.editing_template_code = Some(code.clone());
                    self.shell.customization.tpl_subject_draft = subject.clone();
                    self.shell.customization.tpl_body_draft =
                        iced::widget::text_editor::Content::with_text(&body);
                    self.shell.customization.busy = true;
                    let api = self.api.clone();
                    return Task::perform(
                        async move {
                            let vars = std::collections::HashMap::new();
                            api.preview_template(&code, Some(&subject), Some(&body), &vars)
                                .await
                        },
                        Message::CustomTemplatePreviewLoaded,
                    );
                }
            }
            Message::CustomCloseTemplateEditor => {
                self.shell.customization.editing_template_code = None;
            }
            Message::CustomTemplateSubjectChanged(v) => {
                self.shell.customization.tpl_subject_draft = v;
                self.shell.customization.tpl_preview_seq =
                    self.shell.customization.tpl_preview_seq.wrapping_add(1);
                let seq = self.shell.customization.tpl_preview_seq;
                return Task::perform(
                    async move {
                        corevia_api::sleep_ms(350).await;
                        seq
                    },
                    Message::CustomTemplatePreviewDebounced,
                );
            }
            Message::CustomTemplateBodyAction(action) => {
                let is_edit = action.is_edit();
                self.shell.customization.tpl_body_draft.perform(action);
                if is_edit {
                    self.shell.customization.tpl_preview_seq =
                        self.shell.customization.tpl_preview_seq.wrapping_add(1);
                    let seq = self.shell.customization.tpl_preview_seq;
                    return Task::perform(
                        async move {
                            corevia_api::sleep_ms(350).await;
                            seq
                        },
                        Message::CustomTemplatePreviewDebounced,
                    );
                }
            }
            Message::CustomTemplateInsertVar(token) => {
                self.shell.customization.tpl_body_draft.perform(
                    iced::widget::text_editor::Action::Edit(
                        iced::widget::text_editor::Edit::Paste(std::sync::Arc::new(token)),
                    ),
                );
                if let Some(code) = self.shell.customization.editing_template_code.clone() {
                    let subject = self.shell.customization.tpl_subject_draft.clone();
                    let body = self.shell.customization.tpl_body_draft.text();
                    let api = self.api.clone();
                    return Task::perform(
                        async move {
                            let vars = std::collections::HashMap::new();
                            api.preview_template(&code, Some(&subject), Some(&body), &vars)
                                .await
                        },
                        Message::CustomTemplatePreviewLoaded,
                    );
                }
            }
            Message::CustomTemplateCopyVar(token) => {
                let msg = i18n::tf("custom.tpl_var_copied", &[&token]);
                let notice = self.show_notice(
                    msg,
                    NoticeKind::Success,
                    Some(Duration::from_secs(2)),
                    now,
                );
                return Task::batch([iced::clipboard::write(token), notice]);
            }
            Message::CustomTemplatePreviewDebounced(seq) => {
                if seq == self.shell.customization.tpl_preview_seq
                    && let Some(code) = self.shell.customization.editing_template_code.clone()
                {
                    let subject = self.shell.customization.tpl_subject_draft.clone();
                    let body = self.shell.customization.tpl_body_draft.text();
                    let api = self.api.clone();
                    return Task::perform(
                        async move {
                            let vars = std::collections::HashMap::new();
                            api.preview_template(&code, Some(&subject), Some(&body), &vars)
                                .await
                        },
                        Message::CustomTemplatePreviewLoaded,
                    );
                }
            }
            Message::CustomSaveTemplate => {
                if let Some(code) = self.shell.customization.editing_template_code.clone()
                    && let Some(tpl) = self
                        .shell
                        .customization
                        .templates
                        .iter()
                        .find(|t| t.code == code)
                        .cloned()
                {
                    let subject = self.shell.customization.tpl_subject_draft.clone();
                    let body = self.shell.customization.tpl_body_draft.text();
                    self.shell.customization.busy = true;
                    let api = self.api.clone();
                    return Task::perform(
                        async move {
                            api.upsert_template(
                                &tpl.code,
                                &tpl.name,
                                &tpl.kind,
                                Some(&subject),
                                Some(&body),
                                &tpl.available_variables,
                            )
                            .await
                            .map(|_| "custom.tpl_saved")
                        },
                        Message::CustomMutated,
                    );
                }
            }
            Message::CustomToggleTemplatePreviewMobile => {
                self.shell.customization.tpl_preview_mobile =
                    !self.shell.customization.tpl_preview_mobile;
            }
            Message::ShortcutsToggle => {
                if self.authenticated && !self.screen_locked {
                    self.settings.close_panel(now);
                    self.shortcuts_open = !self.shortcuts_open;
                }
            }
            Message::ScreenLock => {
                if self.authenticated && !self.screen_locked {
                    self.settings.close_panel(now);
                    self.shortcuts_open = false;
                    self.shell.palette.close_search(now);
                    self.screen_locked = true;
                    self.lock_password.clear();
                    self.lock_error.clear();
                    self.lock_busy = false;
                }
            }
            Message::ScreenLockPasswordChanged(v) => {
                self.lock_password = v;
                self.lock_error.clear();
            }
            Message::ScreenLockSubmit => {
                if !self.screen_locked || self.lock_busy || self.lock_password.is_empty() {
                    return Task::none();
                }
                let username = self.shell.session.username.clone();
                let password = self.lock_password.clone();
                let api = self.api.clone();
                self.lock_busy = true;
                self.lock_error.clear();
                return Task::perform(
                    async move {
                        api.login(&username, &password)
                            .await
                            .map(|_| ())
                            .map_err(|_| i18n::t("lock.wrong_password").to_string())
                    },
                    Message::ScreenLockVerified,
                );
            }
            Message::ScreenLockVerified(res) => {
                self.lock_busy = false;
                match res {
                    Ok(()) => {
                        self.screen_locked = false;
                        self.lock_password.clear();
                        self.lock_error.clear();
                    }
                    Err(e) => {
                        self.lock_error = e;
                    }
                }
            }
            Message::ClearClipboardIfUnchanged(seq) => {
                if seq == self.clipboard_secret_seq {
                    return iced::clipboard::write(String::new());
                }
            }
            Message::CustomOpenTemplateInBrowser => {
                if let Some(prev) = &self.shell.customization.template_preview {
                    let subject = prev.subject.as_deref().unwrap_or(&prev.code);
                    let body = prev.body.as_deref().unwrap_or("");
                    let doc = format!(
                        "<!DOCTYPE html><html><head><meta charset=\"utf-8\"><title>{subject}</title>\
                        <style>body{{font-family:system-ui,-apple-system,sans-serif;max-width:680px;margin:32px auto;padding:24px;background:#f5f6f8;color:#1c1f24;}}\
                        .card{{background:#fff;border:1px solid #d5dae2;border-radius:10px;padding:24px;}}\
                        .subj{{font-size:14px;color:#5b626e;border-bottom:1px solid #e6e9ef;padding-bottom:10px;margin-bottom:16px;}}</style>\
                        </head><body><div class=\"card\"><div class=\"subj\"><b>{subject}</b></div>{body}</div></body></html>"
                    );
                    let path = std::env::temp_dir().join("corevia_template_preview.html");
                    if std::fs::write(&path, doc).is_ok() {
                        #[cfg(windows)]
                        {
                            let _ = std::process::Command::new("cmd")
                                .args(["/C", "start", "", &path.to_string_lossy()])
                                .spawn();
                        }
                        #[cfg(target_os = "macos")]
                        {
                            let _ = std::process::Command::new("open").arg(&path).spawn();
                        }
                        #[cfg(all(unix, not(target_os = "macos")))]
                        {
                            let _ = std::process::Command::new("xdg-open").arg(&path).spawn();
                        }
                    }
                }
            }
            Message::CustomPreviewTemplate(code) => {
                self.shell.customization.busy = true;
                let api = self.api.clone();
                let is_editing_this = self
                    .shell
                    .customization
                    .editing_template_code
                    .as_deref()
                    == Some(code.as_str());
                let subject_draft = is_editing_this
                    .then(|| self.shell.customization.tpl_subject_draft.clone());
                let body_draft = is_editing_this
                    .then(|| self.shell.customization.tpl_body_draft.text());
                return Task::perform(
                    async move {
                        let vars = std::collections::HashMap::new();
                        api.preview_template(
                            &code,
                            subject_draft.as_deref(),
                            body_draft.as_deref(),
                            &vars,
                        )
                        .await
                    },
                    Message::CustomTemplatePreviewLoaded,
                );
            }
            Message::CustomTemplatePreviewLoaded(res) => {
                self.shell.customization.busy = false;
                match res {
                    Ok(prev) => self.shell.customization.template_preview = Some(prev),
                    Err(e) => {
                        return self.show_notice(e, NoticeKind::Error, Some(Duration::from_secs(5)), now);
                    }
                }
            }
            Message::CustomRagQueryChanged(v) => self.shell.customization.rag_query = v,
            Message::CustomRagSearch => {
                let query = self.shell.customization.rag_query.trim().to_string();
                if query.is_empty() {
                    return Task::none();
                }
                self.shell.customization.rag_busy = true;
                let api = self.api.clone();
                return Task::perform(
                    async move { api.rag_search(&query, 5).await },
                    Message::CustomRagSearchLoaded,
                );
            }
            Message::CustomRagSearchLoaded(res) => {
                self.shell.customization.rag_busy = false;
                match res {
                    Ok(hits) => self.shell.customization.rag_hits = hits,
                    Err(e) => {
                        return self.show_notice(e, NoticeKind::Error, Some(Duration::from_secs(5)), now);
                    }
                }
            }
            Message::CustomRagUploadPick => {
                self.shell.customization.rag_busy = true;
                let api = self.api.clone();
                return Task::perform(
                    async move {
                        let handle = rfd::AsyncFileDialog::new()
                            .add_filter(crate::i18n::t("custom.knowledge_base"), &["txt", "md", "csv", "json"])
                            .pick_file()
                            .await;
                        let Some(file) = handle else {
                            return Err(String::new());
                        };
                        let name = file.file_name();
                        let bytes = file.read().await;
                        api.rag_upload_file(name, bytes, None).await
                    },
                    Message::CustomRagUploaded,
                );
            }
            Message::CustomRagUploaded(res) => {
                self.shell.customization.rag_busy = false;
                match res {
                    Ok(name) => {
                        return self.show_notice(
                            format!("{} ({name})", i18n::t("custom.rag_indexed")),
                            NoticeKind::Success,
                            Some(Duration::from_secs(4)),
                            now,
                        );
                    }
                    Err(e) if !e.is_empty() => {
                        return self.show_notice(e, NoticeKind::Error, Some(Duration::from_secs(5)), now);
                    }
                    Err(_) => {}
                }
            }
            Message::AiToggleUseRag => {
                self.shell.ai.use_rag = !self.shell.ai.use_rag;
            }
            Message::LoginOidcProvidersLoaded(providers) => {
                self.login.oidc_providers = providers;
            }
            Message::LoginOidcStart(code) => {
                let url = format!("{}/oauth2/authorization/{code}", self.api.base_url());
                let _ = std::process::Command::new("cmd")
                    .args(["/C", "start", "", &url])
                    .spawn();
            }
            Message::LoginPasskeyStart => {
                if !self.login.passkey_busy && !self.login.busy && !self.authenticated {
                    self.login.passkey_busy = true;
                    self.login.set_error("", now);
                    let api = self.api.clone();
                    let username = self.login.username.trim().to_string();
                    return Task::perform(
                        async move {
                            let opts = api.begin_passkey_login(&username).await?;
                            let origin = api.origin_url().to_string();
                            let (tx, rx) = iced::futures::channel::oneshot::channel();
                            let opts_bg = opts.clone();
                            std::thread::spawn(move || {
                                let res = corevia_core::webauthn::get_assertion(
                                    &opts_bg.rp_id,
                                    &origin,
                                    &opts_bg.challenge,
                                    &opts_bg.allow_credentials,
                                );
                                let _ = tx.send(res);
                            });
                            let assertion = rx
                                .await
                                .map_err(|_| "WebAuthn sign-in aborted".to_string())??;
                            api.finish_passkey_login(&opts.request_id, &assertion).await
                        },
                        Message::LoginPasskeyFinished,
                    );
                }
            }
            Message::LoginPasskeyFinished(res) => {
                self.login.passkey_busy = false;
                match res {
                    Ok(session) => {
                        return self.update(Message::LoggedIn(Ok(session)));
                    }
                    Err(e) => {
                        self.login.set_error(e, now);
                    }
                }
            }
            Message::EntityUploadAttachmentPick(entity_type, entity_id) => {
                if entity_type == "ORDER" {
                    self.shell.orders.attachment_busy = true;
                }
                let api = self.api.clone();
                return Task::perform(
                    async move {
                        let handle = rfd::AsyncFileDialog::new().pick_file().await;
                        let Some(file) = handle else {
                            return (entity_type, entity_id, Err(String::new()));
                        };
                        let name = file.file_name();
                        let bytes = file.read().await;
                        let res = api.upload_attachment(&entity_type, entity_id, name, bytes).await;
                        (entity_type, entity_id, res)
                    },
                    |(et, eid, res)| Message::EntityAttachmentUploaded(et, eid, res),
                );
            }
            Message::EntityAttachmentUploaded(entity_type, entity_id, res) => {
                if entity_type == "ORDER" {
                    self.shell.orders.attachment_busy = false;
                }
                match res {
                    Ok(att) => {
                        if entity_type == "ORDER"
                            && self.shell.orders.selected.as_ref().and_then(|o| o.id.parse::<i64>().ok())
                                == Some(entity_id)
                        {
                            self.shell.orders.attachments.insert(0, att);
                        }
                        return self.show_notice(
                            i18n::t("clients.attachment_uploaded").to_string(),
                            NoticeKind::Success,
                            Some(Duration::from_secs(3)),
                            now,
                        );
                    }
                    Err(e) if !e.is_empty() => {
                        return self.show_notice(e, NoticeKind::Error, Some(Duration::from_secs(5)), now);
                    }
                    Err(_) => {}
                }
            }
            Message::EntityDeleteAttachment(entity_type, entity_id, att_id) => {
                if entity_type == "ORDER" {
                    self.shell.orders.attachment_busy = true;
                }
                let api = self.api.clone();
                return Task::perform(
                    async move {
                        let res = api.delete_attachment(att_id).await;
                        (entity_type, entity_id, res)
                    },
                    |(et, eid, res)| Message::EntityAttachmentDeleted(et, eid, res),
                );
            }
            Message::EntityAttachmentDeleted(entity_type, entity_id, res) => {
                if entity_type == "ORDER" {
                    self.shell.orders.attachment_busy = false;
                }
                match res {
                    Ok(()) => {
                        let api = self.api.clone();
                        let reload = Task::perform(
                            async move {
                                let res = api.list_attachments(&entity_type, entity_id).await;
                                (entity_type, entity_id, res)
                            },
                            |(et, eid, res)| Message::EntityAttachmentsLoaded(et, eid, res),
                        );
                        let notice = self.show_notice(
                            i18n::t("clients.attachment_deleted").to_string(),
                            NoticeKind::Success,
                            Some(Duration::from_secs(3)),
                            now,
                        );
                        return Task::batch([notice, reload]);
                    }
                    Err(e) => {
                        return self.show_notice(e, NoticeKind::Error, Some(Duration::from_secs(5)), now);
                    }
                }
            }
            Message::EntityAttachmentsLoaded(entity_type, entity_id, res) => {
                if let Ok(list) = res
                    && entity_type == "ORDER"
                    && self.shell.orders.selected.as_ref().and_then(|o| o.id.parse::<i64>().ok())
                        == Some(entity_id)
                {
                    self.shell.orders.attachments = list;
                }
            }
            Message::EntityDownloadAttachment(att_id, file_name) => {
                let api = self.api.clone();
                return Task::perform(
                    async move {
                        let bytes = api.download_attachment(att_id).await?;
                        let handle = rfd::AsyncFileDialog::new()
                            .set_file_name(&file_name)
                            .save_file()
                            .await;
                        let Some(path) = handle else {
                            return Err(String::new());
                        };
                        std::fs::write(path.path(), bytes)
                            .map_err(|e| format!("Failed to save file: {e}"))?;
                        Ok(file_name)
                    },
                    Message::EntityAttachmentDownloaded,
                );
            }
            Message::EntityAttachmentDownloaded(res) => match res {
                Ok(name) => {
                    return self.show_notice(
                        format!("{} ({name})", i18n::t("common.download")),
                        NoticeKind::Success,
                        Some(Duration::from_secs(3)),
                        now,
                    );
                }
                Err(e) if !e.is_empty() => {
                    return self.show_notice(e, NoticeKind::Error, Some(Duration::from_secs(5)), now);
                }
                Err(_) => {}
            },
            Message::OrderRevisionsLoaded(order_id, res) => {
                if let Ok(revs) = res
                    && self.shell.orders.selected.as_ref().and_then(|o| o.id.parse::<i64>().ok())
                        == Some(order_id)
                {
                    self.shell.orders.revisions = revs;
                }
            }
            Message::OrderRestoreRevision(order_id, revision) => {
                self.shell.orders.restoring_revision = true;
                self.start_live("revision", "common.restore", "", now);
                let api = self.api.clone();
                return Task::perform(
                    async move {
                        let res = api.restore_order_revision(order_id, revision).await;
                        (order_id, res)
                    },
                    |(oid, res)| Message::OrderRevisionRestored(oid, res),
                );
            }
            Message::OrderRevisionRestored(order_id, res) => {
                self.shell.orders.restoring_revision = false;
                match res {
                    Ok(msg) => {
                        self.finish_live_ok("revision", msg, now);
                        let api = self.api.clone();
                        let reload_revs = Task::perform(
                            async move {
                                let r = api.list_order_revisions(order_id).await;
                                (order_id, r)
                            },
                            |(oid, r)| Message::OrderRevisionsLoaded(oid, r),
                        );
                        return Task::batch([reload_revs, self.load_orders_task()]);
                    }
                    Err(e) => self.finish_live_err("revision", e, now),
                }
            }
            Message::CustomInventoryLoaded(res) => {
                if let Ok(items) = res {
                    self.shell.customization.inventory = items;
                }
            }
            Message::CustomInventoryDeltaChanged(v) => {
                self.shell.customization.inventory_delta = v;
            }
            Message::CustomInventoryReasonChanged(v) => {
                self.shell.customization.inventory_reason = v;
            }
            Message::CustomInventoryAdjust(product_id) => {
                let delta: f64 = match self.shell.customization.inventory_delta.trim().parse() {
                    Ok(v) if v != 0.0 => v,
                    _ => {
                        return self.show_notice(
                            i18n::t("custom.inventory_invalid_delta").to_string(),
                            NoticeKind::Error,
                            Some(Duration::from_secs(4)),
                            now,
                        );
                    }
                };
                let reason = self.shell.customization.inventory_reason.trim().to_string();
                let kind = if delta > 0.0 { "RESTOCK" } else { "ADJUSTMENT" };
                self.shell.customization.busy = true;
                let api = self.api.clone();
                return Task::perform(
                    async move {
                        api.adjust_stock(product_id, delta, kind, &reason)
                            .await
                            .map(|_| "custom.inventory_updated")
                    },
                    Message::CustomMutated,
                );
            }
            Message::CustomInventoryToggleTrack(product_id, track, threshold) => {
                self.shell.customization.busy = true;
                let api = self.api.clone();
                return Task::perform(
                    async move {
                        api.update_inventory_settings(product_id, track, threshold)
                            .await
                            .map(|_| "custom.inventory_updated")
                    },
                    Message::CustomMutated,
                );
            }
            Message::CustomCurrencyLoaded(res) => {
                if let Ok((settings, rates)) = res {
                    let is_manual = settings.rate_source == "MANUAL";
                    self.shell.customization.currency_settings = settings;
                    self.shell.customization.exchange_rates = rates;
                    self.shell
                        .customization
                        .manual_currency_anim
                        .go_mut(is_manual, now);
                }
            }
            Message::CustomCurrencyBaseChanged(code) => {
                self.shell.customization.currency_settings.base_currency = code.clone();
                self.shell.customization.manual_rate_base = code;
            }
            Message::CustomCurrencySourceChanged(src) => {
                let is_manual = src == "MANUAL";
                if is_manual {
                    self.shell.customization.currency_settings.auto_sync_enabled = false;
                }
                self.shell.customization.currency_settings.rate_source = src;
                self.shell
                    .customization
                    .manual_currency_anim
                    .go_mut(is_manual, now);
            }
            Message::CustomCurrencyToggleAutoSync => {
                self.shell.customization.currency_settings.auto_sync_enabled =
                    !self.shell.customization.currency_settings.auto_sync_enabled;
            }
            Message::CustomCurrencySaveSettings => {
                let base = self.shell.customization.currency_settings.base_currency.clone();
                let source = self.shell.customization.currency_settings.rate_source.clone();
                let auto = self.shell.customization.currency_settings.auto_sync_enabled;
                self.shell.customization.busy = true;
                self.start_live("custom", "common.save", source.clone(), now);
                let api = self.api.clone();
                return Task::perform(
                    async move {
                        api.update_currency_settings(&base, &source, auto)
                            .await
                            .map(|_| "custom.currency_saved")
                    },
                    Message::CustomMutated,
                );
            }
            Message::CustomCurrencySyncNow => {
                let base = self.shell.customization.currency_settings.base_currency.clone();
                let source = self.shell.customization.currency_settings.rate_source.clone();
                let auto = self.shell.customization.currency_settings.auto_sync_enabled;
                self.shell.customization.busy = true;
                self.start_live("custom", "custom.currency_sync_now", source.clone(), now);
                let api = self.api.clone();
                return Task::perform(
                    async move {
                        api.update_currency_settings(&base, &source, auto).await?;
                        api.sync_currency_rates()
                            .await
                            .map(|_| "custom.currency_synced")
                    },
                    Message::CustomMutated,
                );
            }
            Message::CustomCurrencyManualBaseChanged(v) => {
                self.shell.customization.manual_rate_base = v
                    .chars()
                    .filter(char::is_ascii_alphabetic)
                    .take(3)
                    .collect::<String>()
                    .to_uppercase();
            }
            Message::CustomCurrencyManualTargetChanged(v) => {
                self.shell.customization.manual_rate_target = v
                    .chars()
                    .filter(char::is_ascii_alphabetic)
                    .take(3)
                    .collect::<String>()
                    .to_uppercase();
            }
            Message::CustomCurrencyManualRateChanged(v) => {
                self.shell.customization.manual_rate_value = v
                    .replace(',', ".")
                    .chars()
                    .filter(|c| c.is_ascii_digit() || *c == '.')
                    .take(16)
                    .collect();
            }
            Message::CustomCurrencyManualPreset(base, target) => {
                self.shell.customization.manual_rate_base = base.to_string();
                self.shell.customization.manual_rate_target = target.to_string();
                if let Some(existing) = self.shell.customization.exchange_rates.iter().find(|r| {
                    r.base_currency.eq_ignore_ascii_case(base)
                        && r.target_currency.eq_ignore_ascii_case(target)
                }) {
                    self.shell.customization.manual_rate_value = format!("{:.4}", existing.rate);
                }
            }
            Message::CustomCurrencySwapManualPair => {
                std::mem::swap(
                    &mut self.shell.customization.manual_rate_base,
                    &mut self.shell.customization.manual_rate_target,
                );
                if let Ok(v) = self
                    .shell
                    .customization
                    .manual_rate_value
                    .trim()
                    .replace(',', ".")
                    .parse::<f64>()
                    && v > 0.0
                {
                    self.shell.customization.manual_rate_value = format!("{:.4}", 1.0 / v);
                }
            }
            Message::CustomCurrencyPickRate(base, target, rate) => {
                self.shell.customization.manual_rate_base = base;
                self.shell.customization.manual_rate_target = target;
                self.shell.customization.manual_rate_value = rate;
                if self.shell.customization.currency_settings.rate_source != "MANUAL" {
                    self.shell.customization.currency_settings.rate_source = "MANUAL".to_string();
                    self.shell.customization.currency_settings.auto_sync_enabled = false;
                    self.shell
                        .customization
                        .manual_currency_anim
                        .go_mut(true, now);
                }
            }
            Message::CustomCurrencySaveManualRate => {
                let base = self.shell.customization.manual_rate_base.trim().to_uppercase();
                let target = self.shell.customization.manual_rate_target.trim().to_uppercase();
                let rate: f64 = match self
                    .shell
                    .customization
                    .manual_rate_value
                    .trim()
                    .replace(',', ".")
                    .parse()
                {
                    Ok(v) if v > 0.0 => v,
                    _ => {
                        return self.show_notice(
                            i18n::t("custom.currency_invalid_rate").to_string(),
                            NoticeKind::Error,
                            Some(Duration::from_secs(4)),
                            now,
                        );
                    }
                };
                if base.len() != 3 || target.len() != 3 || base == target {
                    return self.show_notice(
                        i18n::t("custom.currency_same_pair_err").to_string(),
                        NoticeKind::Error,
                        Some(Duration::from_secs(4)),
                        now,
                    );
                }
                self.shell.customization.busy = true;
                self.start_live(
                    "custom",
                    "custom.currency_save_rate",
                    format!("{base} → {target}"),
                    now,
                );
                let api = self.api.clone();
                return Task::perform(
                    async move {
                        api.upsert_manual_rate(&base, &target, rate)
                            .await
                            .map(|_| "custom.currency_rate_saved")
                    },
                    Message::CustomMutated,
                );
            }
            Message::CustomCurrencyDeleteRate(rate_id) => {
                self.shell.customization.busy = true;
                self.start_live("custom", "common.delete", "", now);
                let api = self.api.clone();
                return Task::perform(
                    async move {
                        api.delete_exchange_rate(rate_id)
                            .await
                            .map(|_| "custom.currency_rate_deleted")
                    },
                    Message::CustomMutated,
                );
            }
            Message::CustomAutoExecutionsLoaded(res) => {
                if let Ok(list) = res {
                    self.shell.customization.automation_executions = list;
                }
            }
            Message::CustomDeadlinesLoaded(res) => {
                if let Ok(list) = res {
                    self.shell.customization.deadlines = list;
                }
            }
            Message::LeadsToggleKanban => {
                self.shell.leads.kanban_view = !self.shell.leads.kanban_view;
                crate::components::animation::trigger_subtab_anim(
                    &mut self.shell.leads.content_anim,
                    now,
                );
            }
            Message::LeadToggleSelect(id) => {
                if !self.shell.leads.selected_ids.remove(&id) {
                    self.shell.leads.selected_ids.insert(id);
                }
            }
            Message::LeadClearSelection => {
                self.shell.leads.selected_ids.clear();
            }
            Message::LeadBulkSetStage(stage) => {
                let ids: Vec<i64> = self.shell.leads.selected_ids.iter().copied().collect();
                if ids.is_empty() {
                    return Task::none();
                }
                self.shell.leads.busy = true;
                self.start_live("lead_bulk", "common.save", format!("({})", ids.len()), now);
                let api = self.api.clone();
                return Task::perform(
                    async move {
                        let mut updated = 0usize;
                        for id in ids {
                            api.update_lead_stage(id, stage)
                                .await
                                .map_err(|e| e.to_string())?;
                            updated += 1;
                        }
                        Ok(updated)
                    },
                    Message::LeadBulkDone,
                );
            }
            Message::LeadBulkDelete => {
                let ids: Vec<i64> = self.shell.leads.selected_ids.iter().copied().collect();
                if ids.is_empty() {
                    return Task::none();
                }
                self.shell.leads.busy = true;
                self.start_live("lead_bulk", "common.delete", format!("({})", ids.len()), now);
                let api = self.api.clone();
                return Task::perform(
                    async move {
                        let mut deleted = 0usize;
                        for id in ids {
                            api.delete_lead(id).await.map_err(|e| e.to_string())?;
                            deleted += 1;
                        }
                        Ok(deleted)
                    },
                    Message::LeadBulkDone,
                );
            }
            Message::LeadBulkDone(res) => {
                self.shell.leads.busy = false;
                self.shell.leads.selected_ids.clear();
                match res {
                    Ok(count) => {
                        self.finish_live_ok(
                            "lead_bulk",
                            format!("{} ({count})", i18n::t("common.bulk_done")),
                            now,
                        );
                        return self.load_leads_task();
                    }
                    Err(e) => self.finish_live_err("lead_bulk", e, now),
                }
            }
            Message::CopyText { value, label } => {
                let notice = self.show_notice(
                    i18n::tf("ui.copied", &[&label]),
                    NoticeKind::Success,
                    Some(Duration::from_secs(2)),
                    now,
                );
                return Task::batch([iced::clipboard::write(value), notice]);
            }
            Message::LeadsApplyPreset { stage, search } => {
                self.shell.leads.stage_filter = stage;
                self.shell.leads.search = search;
                self.shell.leads.page = 0;
                return self.load_leads_task();
            }
            Message::LeadsSavePreset => {
                let stage = self.shell.leads.stage_filter;
                let search = self.shell.leads.search.trim().to_string();
                let label = match (stage, search.is_empty()) {
                    (Some(s), true) => i18n::t(corevia_core::growth::lead_stage_label(s)).to_string(),
                    (Some(s), false) => format!("{}: {}", i18n::t(corevia_core::growth::lead_stage_label(s)), search),
                    (None, false) => search.clone(),
                    (None, true) => return Task::none(),
                };
                if !self.shell.leads.saved_presets.iter().any(|(_, st, q)| *st == stage && q == &search) {
                    self.shell.leads.saved_presets.push((label, stage, search));
                }
            }
            Message::LeadsRemovePreset(idx) => {
                if idx < self.shell.leads.saved_presets.len() {
                    self.shell.leads.saved_presets.remove(idx);
                }
            }
            Message::TasksSavePreset => {
                let query = self.shell.tasks.search_text.trim().to_string();
                if !query.is_empty()
                    && !self.shell.tasks.saved_presets.iter().any(|(_, q)| q.eq_ignore_ascii_case(&query))
                {
                    self.shell.tasks.saved_presets.push((query.clone(), query));
                }
            }
            Message::TasksRemovePreset(idx) => {
                if idx < self.shell.tasks.saved_presets.len() {
                    self.shell.tasks.saved_presets.remove(idx);
                }
            }
            Message::ClientToggleSelect(id) => {
                if !self.shell.clients.selected_ids.remove(&id) {
                    self.shell.clients.selected_ids.insert(id);
                }
            }
            Message::ClientsClearSelection => {
                self.shell.clients.selected_ids.clear();
            }
            Message::ClientsBulkExportCsv => {
                let mut csv = String::from("Name,VAT ID,Country,Email,Phone,Address\n");
                let mut count = 0usize;
                for c in &self.shell.clients.items {
                    if self.shell.clients.selected_ids.contains(&c.id) {
                        count += 1;
                        let esc = |s: &str| format!("\"{}\"", s.replace('"', "\"\""));
                        csv.push_str(&format!(
                            "{},{},{},{},{},{}\n",
                            esc(&c.name),
                            esc(&c.vat_id),
                            esc(&c.country),
                            esc(&c.email),
                            esc(&c.phone),
                            esc(&c.address),
                        ));
                    }
                }
                if count > 0 {
                    let count_str = count.to_string();
                    let notice = self.show_notice(
                        i18n::tf("ui.bulk_exported", &[&count_str]),
                        NoticeKind::Success,
                        Some(Duration::from_secs(3)),
                        now,
                    );
                    return Task::batch([iced::clipboard::write(csv), notice]);
                }
            }
            Message::OrderToggleSelect(id) => {
                if !self.shell.orders.selected_ids.remove(&id) {
                    self.shell.orders.selected_ids.insert(id);
                }
            }
            Message::OrdersClearSelection => {
                self.shell.orders.selected_ids.clear();
            }
            Message::OrdersBulkExportCsv => {
                let mut csv = String::from("Order Number,Client,Company,Status,Total EUR,Created\n");
                let mut count = 0usize;
                for o in &self.shell.orders.items {
                    if self.shell.orders.selected_ids.contains(&o.id) {
                        count += 1;
                        let esc = |s: &str| format!("\"{}\"", s.replace('"', "\"\""));
                        csv.push_str(&format!(
                            "{},{},{},{},{:.2},{}\n",
                            esc(&o.order_number),
                            esc(&o.client_name),
                            esc(&o.company_name),
                            esc(&o.status),
                            o.total_amount,
                            esc(&o.created_display),
                        ));
                    }
                }
                if count > 0 {
                    let count_str = count.to_string();
                    let notice = self.show_notice(
                        i18n::tf("ui.bulk_exported", &[&count_str]),
                        NoticeKind::Success,
                        Some(Duration::from_secs(3)),
                        now,
                    );
                    return Task::batch([iced::clipboard::write(csv), notice]);
                }
            }
            Message::OrdersApplyPreset { status, search } => {
                self.shell.orders.status_filter = status;
                self.shell.orders.search_text = search;
                self.shell.orders.page = 0;
                return self.load_orders_page_task(now);
            }
            Message::OrdersSavePreset => {
                let status = self.shell.orders.status_filter;
                let search = self.shell.orders.search_text.trim().to_string();
                let status_lbl = i18n::t(status.label()).to_string();
                let label = if search.is_empty() {
                    status_lbl
                } else {
                    format!("{status_lbl}: {search}")
                };
                if !self.shell.orders.saved_presets.iter().any(|(_, st, q)| *st == status && q == &search) {
                    self.shell.orders.saved_presets.push((label, status, search));
                }
            }
            Message::OrdersRemovePreset(idx) => {
                if idx < self.shell.orders.saved_presets.len() {
                    self.shell.orders.saved_presets.remove(idx);
                }
            }
            Message::AiDismissConfirm(idx) => {
                self.shell.ai.dismissed_confirms.insert(idx);
            }
            Message::AiInsertMention(mention) => {
                let mut parts: Vec<&str> = self.shell.ai.input.split_whitespace().collect();
                if let Some(last) = parts.last_mut()
                    && (last.starts_with('@') || last.starts_with('#'))
                {
                    *last = mention.as_str();
                    self.shell.ai.input = format!("{} ", parts.join(" "));
                } else {
                    if !self.shell.ai.input.ends_with(' ') && !self.shell.ai.input.is_empty() {
                        self.shell.ai.input.push(' ');
                    }
                    self.shell.ai.input.push_str(&mention);
                    self.shell.ai.input.push(' ');
                }
            }
            Message::AiSavePromptTemplate => {
                let prompt = self.shell.ai.input.trim().to_string();
                if !prompt.is_empty()
                    && !self.shell.ai.saved_prompts.iter().any(|(_, p)| p == &prompt)
                {
                    let label: String = prompt.chars().take(24).collect();
                    let label = if prompt.chars().count() > 24 {
                        format!("{label}…")
                    } else {
                        label
                    };
                    self.shell.ai.saved_prompts.push((label, prompt));
                }
            }
            Message::AiRemovePromptTemplate(idx) => {
                if idx < self.shell.ai.saved_prompts.len() {
                    self.shell.ai.saved_prompts.remove(idx);
                }
            }
            Message::AiSetReasoningEffort(level) => {
                self.shell.ai.reasoning_effort = level;
            }
            Message::DashboardAiBrief => {
                let prompt = i18n::t("ai_chat.brief_prompt").to_string();
                return Task::done(Message::AiDraftFromContext(prompt));
            }
            Message::PaletteQuickAction(action) => {
                self.shell.palette.close_search(now);
                match action {
                    "NEW_ORDER" => {
                        return Task::batch([
                            Task::done(Message::Navigate(Page::Deals)),
                            Task::done(Message::OrdersOpenCreateView),
                        ]);
                    }
                    "NEW_LEAD" => {
                        self.shell.leads.open_create(now);
                        return Task::done(Message::Navigate(Page::Leads));
                    }
                    "NEW_CLIENT" => {
                        return Task::batch([
                            Task::done(Message::Navigate(Page::Clients)),
                            Task::done(Message::ClientOpenCreate),
                        ]);
                    }
                    "NEW_TASK" => {
                        return Task::batch([
                            Task::done(Message::Navigate(Page::Tasks)),
                            Task::done(Message::TasksOpenCreate),
                        ]);
                    }
                    "OPEN_AI" => {
                        return Task::done(Message::Navigate(Page::Assistant));
                    }
                    "OPEN_DEBTORS" => {
                        return Task::done(Message::Navigate(Page::Payments));
                    }
                    "OPEN_DOCUMENTS" => {
                        return Task::done(Message::Navigate(Page::Documents));
                    }
                    "OPEN_REPORTS" => {
                        return Task::done(Message::Navigate(Page::Reports));
                    }
                    "OPEN_PROFILE" => {
                        return Task::done(Message::Navigate(Page::Profile));
                    }
                    "OPEN_SETTINGS" => {
                        return Task::done(Message::SettingsOpenSubview);
                    }
                    "EXPORT_CLIENTS" => {
                        return Task::done(Message::ExportExcel("clients".to_string()));
                    }
                    "OPEN_TEMPLATES" => {
                        self.shell
                            .customization
                            .select_tab(views::customization::CustomizationTab::Templates, now);
                        return Task::done(Message::Navigate(Page::Customization));
                    }
                    "OPEN_INVENTORY" => {
                        self.shell
                            .customization
                            .select_tab(views::customization::CustomizationTab::Inventory, now);
                        return Task::done(Message::Navigate(Page::Customization));
                    }
                    "OPEN_CURRENCY" => {
                        self.shell
                            .customization
                            .select_tab(views::customization::CustomizationTab::Currency, now);
                        return Task::done(Message::Navigate(Page::Customization));
                    }
                    "OPEN_DEADLINES" => {
                        self.shell
                            .customization
                            .select_tab(views::customization::CustomizationTab::Deadlines, now);
                        return Task::done(Message::Navigate(Page::Customization));
                    }
                    "CREATE_BACKUP" => {
                        return Task::batch([
                            Task::done(Message::Navigate(Page::Scheduler)),
                            Task::done(Message::SchedulerBackupCreate),
                        ]);
                    }
                    "SYNC_OFFLINE" => {
                        return Task::done(Message::SyncOfflineQueue);
                    }
                    "SWITCH_LANG" => {
                        let next_lang = match i18n::current() {
                            i18n::Language::En => i18n::Language::Ru,
                            i18n::Language::Ru => i18n::Language::Be,
                            i18n::Language::Be => i18n::Language::En,
                        };
                        return Task::done(Message::SettingsSetLanguage(next_lang));
                    }
                    "SHORTCUTS" => {
                        return Task::done(Message::ShortcutsToggle);
                    }
                    "LOCK_SCREEN" => {
                        return Task::done(Message::ScreenLock);
                    }
                    "FOCUS_MODE" => {
                        return Task::done(Message::SidebarToggleCollapse);
                    }
                    "TOGGLE_THEME" => {
                        let next_mode = if theme::is_light() {
                            ThemeMode::Dark
                        } else {
                            ThemeMode::Light
                        };
                        return Task::done(Message::SettingsSetTheme(next_mode));
                    }
                    _ => {}
                }
            }
            Message::AiDraftFromContext(prompt) => {
                self.shell.orders.handle_escape(now);
                self.shell.leads.handle_escape(now);
                self.shell.ai.input = prompt.clone();
                if self.shell.ai.status.configured && !self.shell.ai.busy {
                    return Task::batch([
                        Task::done(Message::Navigate(Page::Assistant)),
                        Task::done(Message::AiQuickPrompt(prompt)),
                    ]);
                }
                return Task::done(Message::Navigate(Page::Assistant));
            }
            Message::SyncOfflineQueue => {
                if !self.authenticated || self.shell.offline_syncing {
                    return Task::none();
                }
                self.shell.offline_syncing = true;
                let api = self.api.clone();
                return Task::perform(
                    async move {
                        let mut queue = corevia_core::offline_queue::OfflineQueue::load();
                        if queue.pending_count() > 0 {
                            let items = queue.items.clone();
                            for item in items {
                                match api.replay_offline_mutation(&item).await {
                                    Ok(_) => queue.mark_synced(&item.id),
                                    Err(err) => queue.record_failure(&item.id, err.to_string()),
                                }
                            }
                            let _ = queue.save();
                        }
                        queue.pending_count()
                    },
                    Message::OfflineQueueSynced,
                );
            }
            Message::OfflineQueueSynced(remaining) => {
                let prev = self.shell.offline_queue_count;
                self.shell.offline_syncing = false;
                self.shell.offline_queue_count = remaining;
                if prev > 0 && remaining == 0 {
                    return self.show_notice(
                        i18n::t("shell.offline_synced").to_string(),
                        NoticeKind::Success,
                        Some(Duration::from_secs(3)),
                        now,
                    );
                }
            }
            Message::TrayEvent(ev) => match ev {
                native_tray::TrayEvent::ShowWindow => {
                    if let Some(id) = self.main_window {
                        return Task::batch([window::minimize(id, false), window::gain_focus(id)]);
                    }
                }
                native_tray::TrayEvent::NewDeal => {
                    let mut tasks = Vec::new();
                    if let Some(id) = self.main_window {
                        tasks.push(window::minimize(id, false));
                        tasks.push(window::gain_focus(id));
                    }
                    if self.authenticated {
                        tasks.push(self.update(Message::Navigate(Page::Deals)));
                        tasks.push(self.update(Message::OrdersOpenCreateView));
                    }
                    return Task::batch(tasks);
                }
                native_tray::TrayEvent::OpenAi => {
                    let mut tasks = Vec::new();
                    if let Some(id) = self.main_window {
                        tasks.push(window::minimize(id, false));
                        tasks.push(window::gain_focus(id));
                    }
                    if self.authenticated {
                        tasks.push(self.update(Message::Navigate(Page::Assistant)));
                    }
                    return Task::batch(tasks);
                }
                native_tray::TrayEvent::NotificationClicked(target) => {
                    let mut tasks = Vec::new();
                    if let Some(id) = self.main_window {
                        tasks.push(window::minimize(id, false));
                        tasks.push(window::gain_focus(id));
                    }
                    if self.authenticated {
                        let page = match target {
                            native_tray::NotifyTarget::Notifications => Page::Dashboard,
                            native_tray::NotifyTarget::Chats => Page::Chats,
                            native_tray::NotifyTarget::Deals => Page::Deals,
                            native_tray::NotifyTarget::Tasks => Page::Tasks,
                            native_tray::NotifyTarget::AiAssistant => Page::Assistant,
                        };
                        tasks.push(self.update(Message::Navigate(page)));
                    }
                    return Task::batch(tasks);
                }
                native_tray::TrayEvent::Quit => {
                    native_tray::cleanup();
                    desktop_notify::cleanup_desktop_notification(self.main_hwnd);
                    logging::flush();
                    return iced::exit();
                }
            }
            Message::UsersCustomRolesLoaded(res) => {
                if let Ok(roles) = res {
                    self.shell.users.custom_roles = roles;
                }
            }
            Message::UsersCustomRoleSelected(role_id) => {
                self.shell.users.role_input = "USER".to_string();
                self.shell.users.selected_custom_role_id = Some(role_id);
                self.shell.users.role_expanded = false;
            }
            Message::CustomAutoNameChanged(v) => self.shell.customization.new_auto_name = v,
            Message::CustomAutoTriggerChanged(v) => self.shell.customization.new_auto_trigger = v,
            Message::CustomAutoConditionChanged(v) => {
                self.shell.customization.new_auto_condition = v
            }
            Message::CustomAutoActionChanged(v) => self.shell.customization.new_auto_action = v,
            Message::CustomCreateAutoRule => {
                let name = self.shell.customization.new_auto_name.trim().to_string();
                let trigger = self.shell.customization.new_auto_trigger.trim().to_string();
                let cond = self.shell.customization.new_auto_condition.trim().to_string();
                let action = self.shell.customization.new_auto_action.clone();
                if !name.is_empty() && !trigger.is_empty() {
                    self.shell.customization.busy = true;
                    let api = self.api.clone();
                    return Task::perform(
                        async move {
                            let cond_opt = if cond.is_empty() {
                                None
                            } else {
                                Some(cond.as_str())
                            };
                            api.create_automation_rule(&name, &trigger, cond_opt, &action)
                                .await
                                .map(|_| "custom.auto_created")
                        },
                        Message::CustomMutated,
                    );
                }
            }
            Message::CustomToggleAutoRule(id, enabled) => {
                self.shell.customization.busy = true;
                let api = self.api.clone();
                return Task::perform(
                    async move {
                        api.toggle_automation_rule(id, enabled)
                            .await
                            .map(|_| "custom.auto_toggled")
                    },
                    Message::CustomMutated,
                );
            }
            Message::CustomTestAutoRule(id) => {
                self.shell.customization.busy = true;
                let api = self.api.clone();
                return Task::perform(
                    async move {
                        api.test_automation_rule(id)
                            .await
                            .map(|_| "custom.auto_tested")
                    },
                    Message::CustomMutated,
                );
            }
            Message::CustomDeleteAutoRule(id) => {
                self.shell.customization.busy = true;
                let api = self.api.clone();
                return Task::perform(
                    async move {
                        api.delete_automation_rule(id)
                            .await
                            .map(|_| "custom.auto_deleted")
                    },
                    Message::CustomMutated,
                );
            }
            Message::CustomOidcCodeChanged(v) => self.shell.customization.new_oidc_code = v,
            Message::CustomOidcNameChanged(v) => self.shell.customization.new_oidc_name = v,
            Message::CustomOidcIssuerChanged(v) => self.shell.customization.new_oidc_issuer = v,
            Message::CustomOidcClientIdChanged(v) => self.shell.customization.new_oidc_client_id = v,
            Message::CustomSaveOidcProvider => {
                let code = self.shell.customization.new_oidc_code.trim().to_string();
                let name = self.shell.customization.new_oidc_name.trim().to_string();
                let issuer = self.shell.customization.new_oidc_issuer.trim().to_string();
                let cid = self.shell.customization.new_oidc_client_id.trim().to_string();
                if !code.is_empty() && !name.is_empty() && !issuer.is_empty() && !cid.is_empty() {
                    self.shell.customization.busy = true;
                    let api = self.api.clone();
                    return Task::perform(
                        async move {
                            api.upsert_oidc_provider(&code, &name, &issuer, &cid, true)
                                .await
                                .map(|_| "custom.oidc_saved")
                        },
                        Message::CustomMutated,
                    );
                }
            }
            Message::CustomDeleteOidcProvider(id) => {
                self.shell.customization.busy = true;
                let api = self.api.clone();
                return Task::perform(
                    async move {
                        api.delete_oidc_provider(id)
                            .await
                            .map(|_| "custom.oidc_deleted")
                    },
                    Message::CustomMutated,
                );
            }
            Message::CustomSelectTab(tab) => {
                self.shell.customization.select_tab(tab, now);
                if tab == views::customization::CustomizationTab::Security
                    && self.shell.customization.diagnostics.is_none()
                {
                    return self.update(Message::CustomRefreshDiagnostics);
                }
            }
            Message::CustomTagNameChanged(v) => self.shell.customization.new_tag_name = v,
            Message::CustomTagColorChanged(v) => self.shell.customization.new_tag_color = v,
            Message::CustomCreateTag => {
                let name = self.shell.customization.new_tag_name.trim().to_string();
                let color = self.shell.customization.new_tag_color.clone();
                if !name.is_empty() {
                    self.shell.customization.busy = true;
                    self.start_live("custom", "common.create", name.clone(), now);
                    let api = self.api.clone();
                    return Task::perform(
                        async move {
                            api.create_tag(&name, &color)
                                .await
                                .map(|_| "custom.tag_created")
                        },
                        Message::CustomMutated,
                    );
                }
            }
            Message::CustomDeleteTag(id) => {
                self.shell.customization.busy = true;
                self.start_live("custom", "common.delete", "", now);
                let api = self.api.clone();
                return Task::perform(
                    async move { api.delete_tag(id).await.map(|_| "custom.tag_deleted") },
                    Message::CustomMutated,
                );
            }
            Message::CustomFieldEntityChanged(v) => self.shell.customization.new_field_entity = v,
            Message::CustomFieldKeyChanged(v) => self.shell.customization.new_field_key = v,
            Message::CustomFieldLabelChanged(v) => self.shell.customization.new_field_label = v,
            Message::CustomFieldTypeChanged(v) => self.shell.customization.new_field_type = v,
            Message::CustomFieldOptionsChanged(v) => self.shell.customization.new_field_options = v,
            Message::CustomCreateField => {
                let entity = self.shell.customization.new_field_entity.clone();
                let key = self.shell.customization.new_field_key.trim().to_string();
                let label = self.shell.customization.new_field_label.trim().to_string();
                let field_type = self.shell.customization.new_field_type.clone();
                let options = self.shell.customization.new_field_options.trim().to_string();
                if !key.is_empty() && !label.is_empty() {
                    self.shell.customization.busy = true;
                    self.start_live("custom", "common.create", label.clone(), now);
                    let api = self.api.clone();
                    return Task::perform(
                        async move {
                            let opt = if options.is_empty() {
                                None
                            } else {
                                Some(options.as_str())
                            };
                            api.create_custom_field_definition(
                                &entity,
                                &key,
                                &label,
                                &field_type,
                                opt,
                                false,
                            )
                            .await
                            .map(|_| "custom.field_created")
                        },
                        Message::CustomMutated,
                    );
                }
            }
            Message::CustomDeleteField(id) => {
                self.shell.customization.busy = true;
                self.start_live("custom", "common.delete", "", now);
                let api = self.api.clone();
                return Task::perform(
                    async move {
                        api.delete_custom_field_definition(id)
                            .await
                            .map(|_| "custom.field_deleted")
                    },
                    Message::CustomMutated,
                );
            }
            Message::CustomRestoreTrash(id) => {
                self.shell.customization.busy = true;
                self.start_live("custom", "common.restore", "", now);
                let api = self.api.clone();
                return Task::perform(
                    async move { api.restore_trash_item(id).await },
                    Message::CustomTrashRestored,
                );
            }
            Message::CustomTrashRestored(res) => {
                self.shell.customization.busy = false;
                match res {
                    Ok(name) => {
                        let msg = i18n::tf("custom.trash_restored", &[&name]);
                        self.finish_live_ok("custom", msg, now);
                        return self.load_customization_task();
                    }
                    Err(e) => self.finish_live_err("custom", e, now),
                }
            }
            Message::CustomDeleteTrash(id) => {
                self.shell.customization.busy = true;
                self.start_live("custom", "common.delete", "", now);
                let api = self.api.clone();
                return Task::perform(
                    async move {
                        api.delete_trash_item(id)
                            .await
                            .map(|_| "custom.trash_deleted")
                    },
                    Message::CustomMutated,
                );
            }
            Message::CustomPurgeTrash => {
                self.shell.customization.busy = true;
                self.start_live("custom", "common.delete", "", now);
                let api = self.api.clone();
                return Task::perform(
                    async move { api.purge_trash().await.map(|_| "custom.trash_purged") },
                    Message::CustomMutated,
                );
            }
            Message::CustomMutated(res) => {
                self.shell.customization.busy = false;
                match res {
                    Ok(key) => {
                        if key == "custom.tag_created" {
                            self.shell.customization.new_tag_name.clear();
                        } else if key == "custom.field_created" {
                            self.shell.customization.new_field_key.clear();
                            self.shell.customization.new_field_label.clear();
                            self.shell.customization.new_field_options.clear();
                        } else if key == "custom.role_created" {
                            self.shell.customization.new_role_code.clear();
                            self.shell.customization.new_role_name.clear();
                            self.shell.customization.new_role_desc.clear();
                            self.shell.customization.new_role_perms.clear();
                        } else if key == "custom.auto_created" {
                            self.shell.customization.new_auto_name.clear();
                            self.shell.customization.new_auto_condition.clear();
                        } else if key == "custom.oidc_saved" {
                            self.shell.customization.new_oidc_code.clear();
                            self.shell.customization.new_oidc_name.clear();
                            self.shell.customization.new_oidc_issuer.clear();
                            self.shell.customization.new_oidc_client_id.clear();
                        }
                        self.finish_live_ok("custom", i18n::t(key), now);
                        return self.load_customization_task();
                    }
                    Err(e) => self.finish_live_err("custom", e, now),
                }
            }

            // ── Client Tags, Custom Fields & AI 360° Brief ──
            Message::ClientFlexibilityLoaded(client_id, res) => {
                if self.authenticated
                    && self.shell.clients.selected.as_ref().map(|c| c.id.as_str())
                        == Some(client_id.as_str())
                    && let Ok((all_tags, assigned, values, revisions, attachments)) = res
                {
                    self.shell.clients.all_tags = all_tags;
                    self.shell.clients.assigned_tags = assigned;
                    self.shell.clients.custom_fields = values;
                    self.shell.clients.revisions = revisions;
                    self.shell.clients.attachments = attachments;
                }
            }
            Message::ClientUploadAttachmentPick(client_id) => {
                self.shell.clients.attachment_busy = true;
                let api = self.api.clone();
                return Task::perform(
                    async move {
                        let handle = rfd::AsyncFileDialog::new().pick_file().await;
                        let Some(file) = handle else {
                            return (client_id, Err(String::new()));
                        };
                        let name = file.file_name();
                        let bytes = file.read().await;
                        let res = api.upload_attachment("CLIENT", client_id, name, bytes).await;
                        (client_id, res)
                    },
                    |(cid, res)| Message::ClientAttachmentUploaded(cid, res),
                );
            }
            Message::ClientAttachmentUploaded(client_id, res) => {
                self.shell.clients.attachment_busy = false;
                match res {
                    Ok(att) => {
                        if self.shell.clients.selected.as_ref().and_then(|c| c.id.parse::<i64>().ok())
                            == Some(client_id)
                        {
                            self.shell.clients.attachments.insert(0, att);
                        }
                        return self.show_notice(
                            i18n::t("clients.attachment_uploaded").to_string(),
                            NoticeKind::Success,
                            Some(Duration::from_secs(3)),
                            now,
                        );
                    }
                    Err(e) if !e.is_empty() => {
                        return self.show_notice(e, NoticeKind::Error, Some(Duration::from_secs(5)), now);
                    }
                    Err(_) => {}
                }
            }
            Message::ClientDeleteAttachment(client_id, att_id) => {
                self.shell.clients.attachment_busy = true;
                self.start_live("attachment", "common.delete", "", now);
                let api = self.api.clone();
                return Task::perform(
                    async move {
                        let res = api.delete_attachment(att_id).await;
                        (client_id, res)
                    },
                    |(cid, res)| Message::ClientAttachmentDeleted(cid, res),
                );
            }
            Message::ClientAttachmentDeleted(client_id, res) => {
                self.shell.clients.attachment_busy = false;
                match res {
                    Ok(()) => {
                        self.finish_live_ok(
                            "attachment",
                            i18n::t("clients.attachment_deleted"),
                            now,
                        );
                        return self.load_client_details_tasks(client_id.to_string());
                    }
                    Err(e) => self.finish_live_err("attachment", e, now),
                }
            }
            Message::ClientRestoreRevision(client_id, revision) => {
                self.shell.clients.restoring_revision = true;
                self.start_live("revision", "common.restore", "", now);
                let api = self.api.clone();
                return Task::perform(
                    async move {
                        let res = api.restore_client_revision(client_id, revision).await;
                        (client_id, res)
                    },
                    |(cid, res)| Message::ClientRevisionRestored(cid, res),
                );
            }
            Message::ClientRevisionRestored(client_id, res) => {
                self.shell.clients.restoring_revision = false;
                match res {
                    Ok(()) => {
                        self.finish_live_ok(
                            "revision",
                            i18n::t("clients.revision_restored"),
                            now,
                        );
                        let reload_page = self.load_clients_task(now);
                        let reload_detail = self.load_client_details_tasks(client_id.to_string());
                        return Task::batch([reload_page, reload_detail]);
                    }
                    Err(e) => self.finish_live_err("revision", e, now),
                }
            }
            Message::ClientAssignTag(client_id, tag_id) => {
                let api = self.api.clone();
                return Task::perform(
                    async move {
                        let res = api.assign_tag(tag_id, "CLIENT", client_id).await;
                        (client_id, res)
                    },
                    |(cid, res)| Message::ClientTagsUpdated(cid, res),
                );
            }
            Message::ClientUnassignTag(client_id, tag_id) => {
                let api = self.api.clone();
                return Task::perform(
                    async move {
                        let res = api.unassign_tag(tag_id, "CLIENT", client_id).await;
                        (client_id, res)
                    },
                    |(cid, res)| Message::ClientTagsUpdated(cid, res),
                );
            }
            Message::ClientTagsUpdated(client_id, res) => {
                if self.shell.clients.selected.as_ref().and_then(|c| c.id.parse::<i64>().ok())
                    == Some(client_id)
                {
                    match res {
                        Ok(tags) => self.shell.clients.assigned_tags = tags,
                        Err(e) => {
                            return self.show_notice(
                                e,
                                NoticeKind::Error,
                                Some(Duration::from_secs(4)),
                                now,
                            );
                        }
                    }
                }
            }
            Message::ClientCustomFieldChanged(def_id, value) => {
                if let Some(f) = self
                    .shell
                    .clients
                    .custom_fields
                    .iter_mut()
                    .find(|f| f.definition_id == def_id)
                {
                    f.value = value;
                }
            }
            Message::ClientSaveCustomFields(client_id) => {
                self.shell.clients.custom_fields_busy = true;
                self.start_live("client_meta", "common.save", "", now);
                let map: std::collections::HashMap<i64, String> = self
                    .shell
                    .clients
                    .custom_fields
                    .iter()
                    .map(|f| (f.definition_id, f.value.clone()))
                    .collect();
                let api = self.api.clone();
                return Task::perform(
                    async move {
                        let res = api.save_custom_field_values("CLIENT", client_id, &map).await;
                        (client_id, res)
                    },
                    |(cid, res)| Message::ClientCustomFieldsSaved(cid, res),
                );
            }
            Message::ClientCustomFieldsSaved(client_id, res) => {
                self.shell.clients.custom_fields_busy = false;
                match res {
                    Ok(vals) => {
                        if self
                            .shell
                            .clients
                            .selected
                            .as_ref()
                            .and_then(|c| c.id.parse::<i64>().ok())
                            == Some(client_id)
                        {
                            self.shell.clients.custom_fields = vals;
                        }
                        self.finish_live_ok(
                            "client_meta",
                            i18n::t("clients.custom_fields_saved"),
                            now,
                        );
                    }
                    Err(e) => self.finish_live_err("client_meta", e, now),
                }
            }
            Message::ClientRequestAiSummary(client_id) => {
                self.shell.clients.ai_summary_loading = true;
                self.shell.clients.ai_summary_error.clear();
                let lang = i18n::current().as_str().to_string();
                let api = self.api.clone();
                return Task::perform(
                    async move {
                        let res = api.summarize_client(client_id, &lang).await;
                        (client_id, res)
                    },
                    |(cid, res)| Message::ClientAiSummaryLoaded(cid, res),
                );
            }
            Message::ClientAiSummaryLoaded(client_id, res) => {
                self.shell.clients.ai_summary_loading = false;
                if self.shell.clients.selected.as_ref().and_then(|c| c.id.parse::<i64>().ok())
                    == Some(client_id)
                {
                    match res {
                        Ok(summary) => {
                            self.shell.clients.ai_summary = Some(summary);
                            self.shell.clients.ai_summary_error.clear();
                        }
                        Err(e) => self.shell.clients.ai_summary_error = e,
                    }
                }
            }

            // ── Native Window Drag & Drop ──
            Message::WindowFileHovered => {
                if self.authenticated {
                    self.shell.drop_hovered = true;
                }
            }
            Message::WindowFilesHoveredLeft => {
                self.shell.drop_hovered = false;
            }
            Message::WindowFileDropped(path) => {
                self.shell.drop_hovered = false;
                if !self.authenticated {
                    return Task::none();
                }
                let file_name = path
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| "file".to_string());
                let ext = path
                    .extension()
                    .map(|e| e.to_string_lossy().to_ascii_lowercase())
                    .unwrap_or_default();
                let Ok(bytes) = std::fs::read(&path) else {
                    return self.show_notice(
                        "drop.read_failed",
                        NoticeKind::Error,
                        Some(Duration::from_secs(4)),
                        now,
                    );
                };

                match self.shell.current_page {
                    Page::Clients if ext == "csv" || ext == "xlsx" => {
                        let api = self.api.clone();
                        return Task::perform(
                            async move {
                                api.import_clients_file(file_name, bytes)
                                    .await
                                    .map_err(|e| e.to_string())
                            },
                            Message::ImportClientsDone,
                        );
                    }
                    Page::Products if ext == "csv" || ext == "xlsx" => {
                        let api = self.api.clone();
                        return Task::perform(
                            async move {
                                api.import_products_file(file_name, bytes)
                                    .await
                                    .map_err(|e| e.to_string())
                            },
                            Message::ImportProductsDone,
                        );
                    }
                    Page::Customization if ext == "docx" || ext == "xlsx" => {
                        let code = if ext == "docx" {
                            "CLIENT_CONTRACT"
                        } else {
                            "PROFORMA_INVOICE"
                        };
                        self.shell.customization.busy = true;
                        let api = self.api.clone();
                        return Task::perform(
                            async move { api.upload_template_binary(code, file_name, bytes).await },
                            Message::CustomTemplateUploaded,
                        );
                    }
                    Page::Customization if ext == "txt" || ext == "md" => {
                        self.shell.customization.rag_busy = true;
                        let api = self.api.clone();
                        return Task::perform(
                            async move { api.rag_upload_file(file_name, bytes, None).await },
                            Message::CustomRagUploaded,
                        );
                    }
                    Page::Scheduler if ext == "dump" => {
                        self.shell.scheduler.pending_restore =
                            Some(views::scheduler::PendingBackupRestore::Uploaded {
                                file_name,
                                bytes,
                            });
                        return Task::none();
                    }
                    Page::Chats => {
                        if let Some(cid) = self.shell.chats.active_chat_id.clone() {
                            let api = self.api.clone();
                            self.shell.chats.sending = true;
                            return Task::perform(
                                async move {
                                    api.chat_upload_attachment(&cid, file_name, bytes, "")
                                        .await
                                        .map_err(|e| e.to_string())
                                },
                                Message::ChatSent,
                            );
                        }
                    }
                    Page::Profile if matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "webp") => {
                        if let Ok(prepared) = corevia_core::avatar::prepare_picked_avatar(bytes) {
                            self.shell.profile.avatar_busy = true;
                            let api = self.api.clone();
                            return Task::perform(
                                async move {
                                    api.upload_avatar(prepared.pending)
                                        .await
                                        .map_err(|e| e.to_string())
                                },
                                Message::ProfileAvatarUploaded,
                            );
                        }
                    }
                    _ => {
                        return self.show_notice(
                            "drop.unsupported_hint",
                            NoticeKind::Warning,
                            Some(Duration::from_secs(4)),
                            now,
                        );
                    }
                }
            }

            Message::Noop => {}
        }

        Task::none()
    }

    /// Composes the widget tree for either the splash window or the layered main window
    /// (backdrop, login/shell cross-fade, active modals, setup wizard, popovers, title bar, and notices).
    fn view(&self, id: window::Id) -> Element<'_, Message> {
        let now = self.now;
        theme::set_blend(self.theme_anim.interpolate(0.0, 1.0, now));
        let active_season_now = corevia_core::season::active_season();
        let season_blend = self.season_anim.interpolate(0.0, 1.0, now);
        theme::set_season_transition(self.season_prev, active_season_now, season_blend);
        theme::set_frame_time_s(now.saturating_duration_since(self.started_at).as_secs_f32());

        if self.splash_window == Some(id) {
            return splash::view(&self.splash, now);
        }

        let auth = self.auth_progress.interpolate(0.0, 1.0, now);
        let setup_active = !self.authenticated && self.setup.active(now);
        let prelogin_settings_p = if !self.authenticated && !setup_active {
            self.settings.panel_progress(now)
        } else {
            0.0
        };

        let content: Element<'_, Message> = responsive(move |size: Size| {
            let mut layers: Vec<Element<'_, Message>> = Vec::new();

            if auth < 0.999 && !self.setup.wizard_visible(now) {
                let login_alpha =
                    (1.0 - auth * 1.8).clamp(0.0, 1.0) * (1.0 - prelogin_settings_p);

                if login_alpha > 0.001 {
                    layers.push(
                        container(login::view(
                            &self.login,
                            Size::new(size.width, (size.height - title_bar::HEIGHT).max(0.0)),
                            now,
                            -auth * 40.0,
                            login_alpha,
                        ))
                        .width(Length::Fill)
                        .height(Length::Fill)
                        .padding(Padding {
                            top: title_bar::HEIGHT,
                            ..Padding::ZERO
                        })
                        .into(),
                    );
                }
            }

            if auth > 0.001 {
                let shell_alpha = ((auth - 0.3) / 0.7).clamp(0.0, 1.0);

                if shell_alpha > 0.001 {
                    layers.push(shell::view(
                        &self.shell,
                        &self.settings,
                        self.api.base_url(),
                        size,
                        now,
                        auth,
                        shell_alpha,
                    ));
                }
            }

            stack(layers).width(Length::Fill).height(Length::Fill).into()
        })
        .into();

        let shell_alpha = ((auth - 0.3) / 0.7).clamp(0.0, 1.0);

        let time_s = now.saturating_duration_since(self.started_at).as_secs_f32();
        let mut root_layers: Vec<Element<'_, Message>> = vec![
            backdrop::view(),
        ];

        // Render ambient seasonal particles behind all UI cards and dialogs.
        if !self.settings.reduced_motion
            && self.season_prev != active_season_now
            && self.season_prev != corevia_core::season::Season::None
            && season_blend < 0.995
        {
            root_layers.push(
                container(crate::components::season_overlay::view(
                    self.season_prev,
                    time_s,
                    1.0 - season_blend,
                ))
                .width(Length::Fill)
                .height(Length::Fill)
                .padding(Padding {
                    top: title_bar::HEIGHT,
                    ..Padding::ZERO
                })
                .into(),
            );
        }
        if !self.settings.reduced_motion
            && active_season_now != corevia_core::season::Season::None
            && season_blend > 0.005
        {
            root_layers.push(
                container(crate::components::season_overlay::view(
                    active_season_now,
                    time_s,
                    season_blend,
                ))
                .width(Length::Fill)
                .height(Length::Fill)
                .padding(Padding {
                    top: title_bar::HEIGHT,
                    ..Padding::ZERO
                })
                .into(),
            );
        }

        let vignette_t = if self.authenticated && !self.settings.reduced_motion {
            let raw = self.shell.sidebar_collapse_anim.interpolate(0.0, 1.0, now);
            let smooth = raw * raw * (3.0 - 2.0 * raw);
            let max_strength = if theme::is_light() { 0.08 } else { 0.24 };
            max_strength * smooth
        } else {
            0.0
        };
        // Keep the vignette layer permanently mounted behind UI content so toggling
        // the sidebar never shifts stack indices or darkens cards/navigation.
        root_layers.push(
            container(corevia_ui::shaders::focus_vignette(vignette_t))
                .width(Length::Fill)
                .height(Length::Fill)
                .into(),
        );

        root_layers.push(content);

        if !self.settings.reduced_motion
            && let Some(since) = self.celebrate_since
        {
            let p = now.saturating_duration_since(since).as_secs_f32() / 1.3;
            if p < 1.0 {
                root_layers.push(
                    container(corevia_ui::shaders::shockwave_overlay(
                        p,
                        theme::seasonal_accent_color(),
                        1.0,
                    ))
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .into(),
                );
                root_layers.push(
                    container(crate::components::season_overlay::celebration_view(p))
                        .width(Length::Fill)
                        .height(Length::Fill)
                        .into(),
                );
            }
        }

        if auth > 0.001 && shell_alpha > 0.001 && self.shell.has_modal(now) {
            root_layers.push(
                responsive(move |size: Size| {
                    shell::modals_view(&self.shell, size, now, shell_alpha)
                })
                .into(),
            );
        }

        if !self.authenticated && self.setup.active(now) {
            let current_theme = self.settings.theme_mode;
            let current_lang = i18n::current();
            let current_season_mode = self.settings.season_mode;
            root_layers.push(
                responsive(move |size: Size| {
                    setup::overlay_view(
                        &self.setup,
                        size,
                        now,
                        current_theme,
                        current_lang,
                        current_season_mode,
                    )
                })
                .into(),
            );
        }

        if auth > 0.001
            && shell_alpha > 0.001
            && self.shell.notifications.panel_visible(now)
        {
            root_layers.push(
                responsive(move |size: Size| {
                    shell::notifications_panel_view(&self.shell, size, now, shell_alpha)
                })
                .into(),
            );
        }

        if self.settings.panel_visible(now) {
            if self.authenticated {
                root_layers.push(
                    responsive(move |size: Size| {
                        settings::account_panel_view(
                            &self.settings,
                            &self.shell.session,
                            self.shell.profile.avatar.as_ref(),
                            self.shell.logout_busy,
                            size,
                            now,
                            shell_alpha.max(0.01),
                        )
                    })
                    .into(),
                );
            } else if !setup_active {
                let base_url = self.api.base_url();
                root_layers.push(
                    responsive(move |size: Size| {
                        settings::panel_view(&self.settings, base_url, size, now)
                    })
                    .into(),
                );
            }
        }

        if self.authenticated && self.shortcuts_open && !self.screen_locked {
            let shortcut_rows = iced::widget::column![
                iced::widget::row![
                    container(theme::seasonal_gradient_text(
                        i18n::t("shortcuts.title"),
                        theme::FONT_BOLD,
                        16.0,
                        1.0,
                    ))
                    .width(Length::Fill),
                    iced::widget::container(components::controls::action_button(
                        "custom.tpl_close_editor",
                        components::controls::ButtonKind::Default,
                        28.0,
                        false,
                        Message::ShortcutsToggle,
                        1.0,
                    ))
                    .width(96.0),
                ]
                .align_y(iced::alignment::Vertical::Center),
                components::controls::divider(theme::rgba(0xffffff16), 1.0),
                shortcut_item("Ctrl + K", "shortcuts.search"),
                shortcut_item("F1 / Ctrl + /", "shortcuts.help"),
                shortcut_item("Ctrl + L", "shortcuts.lock"),
                shortcut_item("Alt + 1..6", "shortcuts.nav_pages"),
                shortcut_item("Esc", "shortcuts.escape"),
            ]
            .spacing(10.0)
            .width(Length::Fill);

            let card = iced::widget::opaque(
                iced::widget::mouse_area(
                    container(shortcut_rows)
                        .padding([18, 22])
                        .width(500.0)
                        .style(components::styles::bordered_surface_style(
                            rgb(0x1b1e22),
                            theme::rgba(0xffffff24),
                            14.0,
                            1.0,
                        )),
                )
                .on_press(Message::Noop),
            );

            let scrim = iced::widget::mouse_area(components::kawase_blur::view(1.0))
                .on_press(Message::ShortcutsToggle);

            root_layers.push(iced::widget::opaque(
                stack![
                    scrim,
                    container(card)
                        .width(Length::Fill)
                        .height(Length::Fill)
                        .center_x(Length::Fill)
                        .center_y(Length::Fill),
                ]
                .width(Length::Fill)
                .height(Length::Fill),
            ));
        }

        if self.authenticated && self.screen_locked {
            let mut lock_col = iced::widget::column![
                theme::seasonal_gradient_text(
                    i18n::t("lock.title"),
                    theme::FONT_BOLD,
                    20.0,
                    1.0,
                ),
                i18n::text("lock.subtitle")
                    .size(11.5)
                    .font(theme::FONT_LIGHT)
                    .color(rgb(0xa8a39e)),
                iced::widget::text_input(
                    i18n::t("lock.password_placeholder"),
                    &self.lock_password,
                )
                .secure(true)
                .font(theme::FONT)
                .size(13.0)
                .padding([10, 14])
                .on_input(Message::ScreenLockPasswordChanged)
                .on_submit(Message::ScreenLockSubmit)
                .width(Length::Fill)
                .style(components::styles::form_input_style(1.0)),
            ]
            .spacing(10.0)
            .width(Length::Fill);

            if !self.lock_error.is_empty() {
                lock_col = lock_col.push(
                    iced::widget::text(&self.lock_error)
                        .size(11.0)
                        .font(theme::FONT_MEDIUM)
                        .color(rgb(0xe18b79)),
                );
            }

            lock_col = lock_col.push(
                container(components::controls::action_button(
                    "lock.unlock",
                    components::controls::ButtonKind::Primary,
                    38.0,
                    self.lock_busy || self.lock_password.is_empty(),
                    Message::ScreenLockSubmit,
                    1.0,
                ))
                .width(Length::Fill),
            );

            if self.login.biometric_available {
                lock_col = lock_col.push(
                    container(components::controls::action_button(
                        "lock.unlock_biometric",
                        components::controls::ButtonKind::Default,
                        36.0,
                        self.lock_busy,
                        Message::ScreenLockBiometric,
                        1.0,
                    ))
                    .width(Length::Fill),
                );
            }

            let lock_card = iced::widget::opaque(
                container(lock_col)
                    .padding([24, 28])
                    .width(380.0)
                    .style(components::styles::bordered_surface_style(
                        rgb(0x1b1e22),
                        theme::rgba(0xd9775755),
                        14.0,
                        1.0,
                    )),
            );

            root_layers.push(iced::widget::opaque(
                stack![
                    components::kawase_blur::view(1.0),
                    container(lock_card)
                        .width(Length::Fill)
                        .height(Length::Fill)
                        .center_x(Length::Fill)
                        .center_y(Length::Fill),
                ]
                .width(Length::Fill)
                .height(Length::Fill),
            ));
        }

        let user_initials = settings::user_initials(
            &self.shell.session.display_name,
            &self.shell.session.username,
        );
        root_layers.push(
            container(title_bar::view(
                self.maximized,
                self.authenticated,
                !setup_active && !self.settings.panel_open,
                self.shell.sidebar_collapsed,
                self.shell.notifications.unread_count,
                self.shell.notifications.panel_open,
                self.settings.panel_open,
                self.shell.profile.avatar.as_ref(),
                &user_initials,
            ))
            .width(Length::Fill)
            .height(title_bar::HEIGHT)
            .into(),
        );

        if self.shell.notice_visible() {
            root_layers.push(
                responsive(move |size: Size| shell::notice_view(&self.shell, size, now)).into(),
            );
        }

        stack(root_layers)
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }

    /// Registers active event listeners, session/WebSocket streams, OS theme watcher,
    /// lockout/splash timers, and on-demand frame ticks when animations are running.
    fn subscription(&self) -> Subscription<Message> {
        let mut subscriptions = vec![
            event::listen_with(on_event),
            window::resize_events().map(|(id, size)| Message::Resized(id, size)),
            window::close_requests().map(Message::CloseRequested),
            window::close_events().map(Message::WindowClosed),
            native_tray::subscription().map(Message::TrayEvent),
            Subscription::run_with(
                SessionWatcher {
                    api: self.api.clone(),
                },
                watch_session,
            ),
        ];

        if self.authenticated {
            subscriptions.push(Subscription::run_with(
                RealtimeWatcher {
                    api: self.api.clone(),
                    epoch: self.ws_session_epoch,
                    subscribe_security: self.shell.session.can_manage_ai(),
                    page_tx_slot: self.ws_page_tx.clone(),
                },
                watch_realtime,
            ));
            if self.settings.idle_lock_minutes > 0 && !self.screen_locked {
                subscriptions.push(
                    iced::time::every(Duration::from_secs(30)).map(|_| Message::IdleLockTick),
                );
            }
        }

        let now = Instant::now();
        let splash_active = self.splash_window.is_some();
        let waiting_main = self.main_window.is_some() && !self.main_revealed;
        let login_mascot_live =
            !self.authenticated && self.main_revealed && self.main_focused && !self.setup.active(now);
        let ai_orb_live = self.authenticated
            && self.shell.current_page == Page::Assistant
            && self.shell.ai.busy
            && !self.settings.reduced_motion;
        let seasonal_live = self.main_revealed
            && self.main_focused
            && (ai_orb_live
                || corevia_core::season::active_season() != corevia_core::season::Season::None);

        if !self.main_minimized
            && (splash_active
                || waiting_main
                || (self.main_focused
                    && (login_mascot_live
                        || seasonal_live
                        || theme::is_ripple_active()
                        || self.login.animating(now)
                        || self.setup.animating(now)
                        || self.settings.animating(now)
                        || self.auth_progress.is_animating(now)
                        || self.theme_anim.is_animating(now)
                        || self.season_anim.is_animating(now)
                        || self
                            .celebrate_since
                            .is_some_and(|s| now.saturating_duration_since(s).as_secs_f32() < 1.35)
                        || self.shell.animating(now))))
        {
            subscriptions.push(window::frames().map(Message::Tick));
        }

        if self.settings.theme_mode == ThemeMode::System {
            subscriptions.push(Subscription::run(watch_system_theme));
        }

        if self.authenticated {
            subscriptions.push(Subscription::run(watch_network_connectivity));
        }

        if self.login.locked_until.is_some() {
            subscriptions
                .push(iced::time::every(Duration::from_secs(1)).map(|_| Message::LoginLockTick));
        }

        if self.splash_window.is_some() && !self.splash_revealed {
            subscriptions.push(
                iced::time::every(Duration::from_millis(450)).map(|_| Message::RevealSplash),
            );
        }

        if waiting_main {
            subscriptions
                .push(iced::time::every(Duration::from_millis(600)).map(|_| Message::RevealMain));
        }

        Subscription::batch(subscriptions)
    }
}

/// Spawns a background OS thread watching system light/dark changes and forwarding updates.
fn watch_system_theme() -> impl Stream<Item = Message> {
    stream::channel(8, |mut output: mpsc::Sender<Message>| async move {
        let (tx, mut rx) = mpsc::channel::<bool>(8);
        std::thread::spawn(move || {
            native_window::watch_system_theme_blocking(move |light| {
                let mut tx_clone = tx.clone();
                let _ = tx_clone.try_send(light);
            });
        });

        while let Some(light) = iced::futures::StreamExt::next(&mut rx).await {
            let _ = output.send(Message::SystemThemeChanged(light)).await;
        }
    })
}

/// Spawns a background OS thread watching network online/offline transitions (`NotifyAddrChange`
/// on Windows, `/sys/class/net` on Linux).
fn watch_network_connectivity() -> impl Stream<Item = Message> {
    stream::channel(8, |mut output: mpsc::Sender<Message>| async move {
        let (tx, mut rx) = mpsc::channel::<bool>(8);
        std::thread::spawn(move || {
            native_platform::watch_network_blocking(move |online| {
                let mut tx_clone = tx.clone();
                let _ = tx_clone.try_send(online);
            });
        });

        while let Some(online) = iced::futures::StreamExt::next(&mut rx).await {
            let _ = output.send(Message::NetworkConnectivityChanged(online)).await;
        }
    })
}

/// Global Iced event filter translating window focus changes, mouse clicks (chat context menu),
/// `Tab` / `Shift+Tab` focus traversal, `Ctrl+K` global search, and `Escape` into `Message`.
fn shortcut_item<'a>(keys: &'static str, label_key: &'static str) -> Element<'a, Message> {
    iced::widget::row![
        i18n::text(label_key)
            .size(11.5)
            .font(theme::FONT)
            .color(rgb(0xe8e4df))
            .width(Length::Fill),
        container(
            iced::widget::text(keys)
                .size(10.0)
                .font(theme::FONT_SEMIBOLD)
                .color(rgb(0xf2dcd3)),
        )
        .padding([3, 8])
        .style(components::styles::bordered_surface_style(
            rgb(0x30231f),
            theme::rgba(0xd9775755),
            6.0,
            1.0,
        )),
    ]
    .spacing(12.0)
    .align_y(iced::alignment::Vertical::Center)
    .width(Length::Fill)
    .into()
}

fn on_event(event: iced::Event, status: event::Status, _window: window::Id) -> Option<Message> {
    match event {
        iced::Event::Window(window::Event::Focused) => Some(Message::MainFocused(true)),
        iced::Event::Window(window::Event::Unfocused) => Some(Message::MainFocused(false)),
        iced::Event::Window(window::Event::FileHovered(_)) => Some(Message::WindowFileHovered),
        iced::Event::Window(window::Event::FilesHoveredLeft) => {
            Some(Message::WindowFilesHoveredLeft)
        }
        iced::Event::Window(window::Event::FileDropped(path)) => {
            Some(Message::WindowFileDropped(path))
        }
        iced::Event::Mouse(iced::mouse::Event::CursorMoved { position }) => {
            theme::set_cursor_pos(position.x, position.y);
            None
        }
        iced::Event::Mouse(iced::mouse::Event::ButtonPressed(iced::mouse::Button::Left)) => {
            theme::trigger_ripple();
            None
        }
        iced::Event::Mouse(iced::mouse::Event::ButtonReleased(iced::mouse::Button::Left)) => {
            Some(Message::ChatDismissContextMenu)
        }
        iced::Event::Mouse(iced::mouse::Event::ButtonPressed(iced::mouse::Button::Right))
            if status == event::Status::Ignored =>
        {
            Some(Message::ChatDismissContextMenu)
        }
        iced::Event::Keyboard(keyboard::Event::KeyPressed {
            key: keyboard::Key::Named(keyboard::key::Named::Tab),
            modifiers,
            ..
        }) => Some(Message::Tab(modifiers.shift())),
        iced::Event::Keyboard(keyboard::Event::KeyPressed {
            key: keyboard::Key::Character(ref ch),
            modifiers,
            ..
        }) if modifiers.command()
            && matches!(ch.as_str(), "k" | "K" | "л" | "Л") =>
        {
            Some(Message::GlobalSearchOpen)
        }
        iced::Event::Keyboard(keyboard::Event::KeyPressed {
            key: keyboard::Key::Named(keyboard::key::Named::F1),
            ..
        }) => Some(Message::ShortcutsToggle),
        iced::Event::Keyboard(keyboard::Event::KeyPressed {
            key: keyboard::Key::Character(ref ch),
            modifiers,
            ..
        }) if modifiers.command() && matches!(ch.as_str(), "/" | "?" | ".") => {
            Some(Message::ShortcutsToggle)
        }
        iced::Event::Keyboard(keyboard::Event::KeyPressed {
            key: keyboard::Key::Named(keyboard::key::Named::F11),
            ..
        }) => Some(Message::SidebarToggleCollapse),
        iced::Event::Keyboard(keyboard::Event::KeyPressed {
            key: keyboard::Key::Character(ref ch),
            modifiers,
            ..
        }) if modifiers.command() && modifiers.shift() && matches!(ch.as_str(), "f" | "F") => {
            Some(Message::SidebarToggleCollapse)
        }
        iced::Event::Keyboard(keyboard::Event::KeyPressed {
            key: keyboard::Key::Character(ref ch),
            modifiers,
            ..
        }) if modifiers.command() && matches!(ch.as_str(), "l" | "L") => {
            Some(Message::ScreenLock)
        }
        iced::Event::Keyboard(keyboard::Event::KeyPressed {
            key: keyboard::Key::Character(ref ch),
            modifiers,
            ..
        }) if modifiers.command() && matches!(ch.as_str(), "+" | "=") => {
            Some(Message::UiScaleDelta(0.05))
        }
        iced::Event::Keyboard(keyboard::Event::KeyPressed {
            key: keyboard::Key::Character(ref ch),
            modifiers,
            ..
        }) if modifiers.command() && matches!(ch.as_str(), "-" | "_") => {
            Some(Message::UiScaleDelta(-0.05))
        }
        iced::Event::Keyboard(keyboard::Event::KeyPressed {
            key: keyboard::Key::Character(ref ch),
            modifiers,
            ..
        }) if modifiers.command() && ch.as_str() == "0" => Some(Message::UiScaleReset),
        iced::Event::Keyboard(keyboard::Event::KeyPressed {
            key: keyboard::Key::Character(ref ch),
            modifiers,
            ..
        }) if modifiers.alt() && !modifiers.command() => match ch.as_str() {
            "1" => Some(Message::Navigate(Page::Dashboard)),
            "2" => Some(Message::Navigate(Page::Tasks)),
            "3" => Some(Message::Navigate(Page::Leads)),
            "4" => Some(Message::Navigate(Page::Clients)),
            "5" => Some(Message::Navigate(Page::Deals)),
            "6" => Some(Message::Navigate(Page::Payments)),
            _ => None,
        },
        iced::Event::Keyboard(keyboard::Event::KeyPressed {
            key: keyboard::Key::Named(keyboard::key::Named::ArrowLeft),
            modifiers,
            ..
        }) if modifiers.alt() && !modifiers.command() => Some(Message::NavigateBack),
        iced::Event::Keyboard(keyboard::Event::KeyPressed {
            key: keyboard::Key::Named(keyboard::key::Named::ArrowRight),
            modifiers,
            ..
        }) if modifiers.alt() && !modifiers.command() => Some(Message::NavigateForward),
        iced::Event::Mouse(iced::mouse::Event::ButtonPressed(iced::mouse::Button::Back)) => {
            Some(Message::NavigateBack)
        }
        iced::Event::Mouse(iced::mouse::Event::ButtonPressed(iced::mouse::Button::Forward)) => {
            Some(Message::NavigateForward)
        }
        iced::Event::Keyboard(keyboard::Event::KeyPressed {
            key: keyboard::Key::Named(keyboard::key::Named::ArrowDown),
            ..
        }) => Some(Message::GlobalSearchMove(1)),
        iced::Event::Keyboard(keyboard::Event::KeyPressed {
            key: keyboard::Key::Named(keyboard::key::Named::ArrowUp),
            ..
        }) => Some(Message::GlobalSearchMove(-1)),
        iced::Event::Keyboard(keyboard::Event::KeyPressed {
            key: keyboard::Key::Named(keyboard::key::Named::Escape),
            ..
        }) => Some(Message::Escape),
        _ => None,
    }
}

const SPLASH_FONT_KEYS: [&str; 10] = [
    "font_light_ttf",
    "font_light_italic_ttf",
    "font_regular_ttf",
    "font_italic_ttf",
    "font_medium_ttf",
    "font_medium_italic_ttf",
    "font_semibold_ttf",
    "font_semibold_italic_ttf",
    "font_bold_ttf",
    "font_bold_italic_ttf",
];

/// Binary entry point: enforces single-instance lock, initializes logging and SHA-256 package
/// digests, preloads only fonts from `assets.cdf` in parallel, and launches the Iced daemon.
fn main() -> iced::Result {
    native_platform::harden_process_security();
    if !single_instance::acquire_global() {
        return Ok(());
    }
    logging::init(env!("CARGO_PKG_VERSION"));
    corevia_core::log_info!(
        "security",
        "build={} provenance={}",
        env!("COREVIA_BUILD_FINGERPRINT"),
        &env!("COREVIA_PROVENANCE_SHA256")[..16]
    );
    native_platform::init_os_shell();
    i18n::set_expected_sha256(option_env!("COREVIA_I18N_SHA256"));
    corevia_core::assets::set_expected_sha256(option_env!("COREVIA_ASSETS_SHA256"));
    corevia_core::theme_palette::set_expected_sha256(option_env!("COREVIA_THEME_SHA256"));

    if std::env::var_os("WGPU_BACKEND").is_none() {
        unsafe { std::env::set_var("WGPU_BACKEND", "vulkan,dx12") };
    }

    corevia_core::assets::preload_keys(&SPLASH_FONT_KEYS);

    iced::daemon(App::new, App::update, App::view)
        .title(App::title)
        .scale_factor(App::scale_factor)
        .subscription(App::subscription)
        .style(|_app, _| iced::theme::Style {
            background_color: rgb(0x111315),
            text_color: rgb(0xf0ece8),
        })
        .font(corevia_core::assets::get("font_light_ttf"))
        .font(corevia_core::assets::get("font_light_italic_ttf"))
        .font(corevia_core::assets::get("font_regular_ttf"))
        .font(corevia_core::assets::get("font_italic_ttf"))
        .font(corevia_core::assets::get("font_medium_ttf"))
        .font(corevia_core::assets::get("font_medium_italic_ttf"))
        .font(corevia_core::assets::get("font_semibold_ttf"))
        .font(corevia_core::assets::get("font_semibold_italic_ttf"))
        .font(corevia_core::assets::get("font_bold_ttf"))
        .font(corevia_core::assets::get("font_bold_italic_ttf"))
        .default_font(FONT)
        .run()?;

    single_instance::release_global();
    logging::flush();
    Ok(())
}

#[cfg(test)]
mod ui_stress_tests;
