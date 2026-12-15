using System.Collections.ObjectModel;
using CommunityToolkit.Mvvm.ComponentModel;
using CommunityToolkit.Mvvm.Input;
using Corevia.Avalonia.Controls;
using Corevia.Avalonia.Core;

namespace Corevia.Avalonia.ViewModels;

public enum AppPage
{
    Dashboard,
    Assistant,
    Chats,
    Tasks,
    Leads,
    Quotes,
    Clients,
    Companies,
    Products,
    Deals,
    Payments,
    Documents,
    Reports,
    Users,
    Scheduler,
    Audit,
    Webhooks,
    Customization
}

public sealed partial class NavItemVm : ObservableObject
{
    public AppPage Page { get; }
    public string TitleKey { get; }
    public string IconData { get; }

    [ObservableProperty] private string _title = string.Empty;
    [ObservableProperty] private bool _isActive;
    [ObservableProperty] private string? _badgeText;
    [ObservableProperty] private bool _isUnreadBadge;

    public NavItemVm(AppPage page, string titleKey, string iconData)
    {
        Page = page;
        TitleKey = titleKey;
        IconData = iconData;
        RefreshTitle();
    }

    public void RefreshTitle()
    {
        var t = App.I18n.T(TitleKey);
        Title = t == TitleKey ? Page.ToString() : t;
    }
}

public sealed partial class NavGroupVm : ObservableObject
{
    public int Index { get; }
    public string TitleKey { get; }

    [ObservableProperty] private string _title = string.Empty;
    [ObservableProperty] private bool _isExpanded;
    [ObservableProperty] private bool _isVisible = true;

    public ObservableCollection<NavItemVm> Items { get; } = [];

    public NavGroupVm(int index, string titleKey, bool expanded)
    {
        Index = index;
        TitleKey = titleKey;
        _isExpanded = expanded;
        RefreshTitle();
    }

    public void RefreshTitle()
    {
        var t = App.I18n.T(TitleKey);
        Title = t == TitleKey ? TitleKey : t;
        foreach (var item in Items)
            item.RefreshTitle();
    }
}

public sealed partial class MainViewModel : ObservableObject
{
    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(IsAnonymous))]
    private bool _isAuthenticated;

    public bool IsAnonymous => !IsAuthenticated;

    [ObservableProperty] private AppPage _currentPage = AppPage.Dashboard;
    [ObservableProperty] private string _currentPageTitle = "Рабочий стол";

    // Login state
    [ObservableProperty] private string _username = string.Empty;
    [ObservableProperty] private string _password = string.Empty;
    [ObservableProperty] private string _totpCode = string.Empty;
    [ObservableProperty] private bool _mfaRequired;
    [ObservableProperty] private bool _rememberMe = true;
    [ObservableProperty] private bool _showPassword;
    [ObservableProperty] private bool _passwordFocused;
    [ObservableProperty] private char _passwordCharDisplay = '•';
    [ObservableProperty] private FoxMood _mascotMood = FoxMood.Idle;
    [ObservableProperty] private double _usernameProgress;
    [ObservableProperty] private string _mascotHintText = string.Empty;
    [ObservableProperty] private bool _isLightTheme = App.Theme.IsLight;
    [ObservableProperty] private bool _loginBusy;
    [ObservableProperty] private string _loginError = string.Empty;
    [ObservableProperty] private string _serverUrlInput = App.Settings.ResolvedServerUrl();

    // Session & Dashboard state
    [ObservableProperty] private string _displayName = string.Empty;
    [ObservableProperty] private string _userInitials = "C";
    [ObservableProperty] private string _roleCaption = string.Empty;
    [ObservableProperty] private bool _canViewFinance;
    [ObservableProperty] private bool _canAdminister;
    [ObservableProperty] private bool _dashboardLoading;
    [ObservableProperty] private string _refreshButtonText = "Обновить";

    [ObservableProperty] private int _activeTasksCount;
    [ObservableProperty] private int _overdueTasksCount;
    [ObservableProperty] private int _openDealsCount;
    [ObservableProperty] private string _openDealsSumText = "0 ₽";
    [ObservableProperty] private string _totalDebtText = "0 ₽";
    [ObservableProperty] private int _unreadNotificationsCount;

    [ObservableProperty] private string _serverVersionText = "—";
    [ObservableProperty] private bool _serverVersionLoading;
    [ObservableProperty] private string _searchQuery = string.Empty;

    // Popover & Modal visibility
    [ObservableProperty] private bool _isServerModalOpen;
    [ObservableProperty] private bool _isSettingsPopoverOpen;
    [ObservableProperty] private bool _isNotificationsPopoverOpen;
    [ObservableProperty] private bool _isAboutModalOpen;
    [ObservableProperty] private bool _isCommandPaletteOpen;

    // Localized labels
    [ObservableProperty] private string _welcomeText = "Welcome";
    [ObservableProperty] private string _welcomeLine = "Welcome";
    [ObservableProperty] private string _searchCrmLabel = "Search CRM";
    [ObservableProperty] private string _signInLabel = "Sign In";
    [ObservableProperty] private string _signInSubtitle = "Enter your account credentials";
    [ObservableProperty] private string _usernameLabel = "Username";
    [ObservableProperty] private string _usernamePlaceholder = "Enter your username";
    [ObservableProperty] private string _passwordLabel = "Password";
    [ObservableProperty] private string _passwordPlaceholder = "Enter your password";
    [ObservableProperty] private string _mfaCodeLabel = "2FA / Recovery Code";
    [ObservableProperty] private string _mfaPlaceholder = "6-digit code";
    [ObservableProperty] private string _rememberMeLabel = "Remember me";
    [ObservableProperty] private string _serverButtonLabel = "Server...";
    [ObservableProperty] private string _onlineLabel = "Online: 1";
    [ObservableProperty] private string _kpiActiveTasksLabel = "Active tasks";
    [ObservableProperty] private string _kpiActiveTasksSub = "Currently Active";
    [ObservableProperty] private string _kpiOverdueLabel = "Overdue";
    [ObservableProperty] private string _kpiOverdueSub = "All tasks on track";
    [ObservableProperty] private string _kpiOpenDealsLabel = "Open deals";
    [ObservableProperty] private string _kpiOpenDealsSub = "No open deals";
    [ObservableProperty] private string _kpiFourthLabel = "DUE";
    [ObservableProperty] private string _kpiFourthValue = "0";
    [ObservableProperty] private string _kpiFourthSub = "No overdue balances";
    [ObservableProperty] private string _urgentTasksTitle = "Needs Attention";
    [ObservableProperty] private string _urgentTasksSub = "Overdue and high-priority active tasks";
    [ObservableProperty] private string _urgentTasksEmptyText = "No urgent tasks — everything is under control";
    [ObservableProperty] private string _openDealsTitle = "Active Deals";
    [ObservableProperty] private string _openDealsSub = "Latest open deals in progress";
    [ObservableProperty] private string _openDealsEmptyText = "No active deals yet";
    [ObservableProperty] private string _notificationsTitle = "Notifications";
    [ObservableProperty] private string _themeSectionLabel = "Theme";
    [ObservableProperty] private string _languageSectionLabel = "Language";
    [ObservableProperty] private string _aboutButtonLabel = "About";
    [ObservableProperty] private string _signOutButtonLabel = "Sign out";
    [ObservableProperty] private string _stagePlaceholderNote = "This section will be migrated in Avalonia Stage 2–5.";

    public ObservableCollection<NavGroupVm> NavGroups { get; } = [];
    public ObservableCollection<TaskItem> UrgentTasks { get; } = [];
    public ObservableCollection<OrderSummary> OpenDeals { get; } = [];
    public ObservableCollection<DebtorSummary> UnpaidDebtors { get; } = [];
    public ObservableCollection<NotificationEntry> Notifications { get; } = [];
    public ObservableCollection<NavItemVm> PaletteResults { get; } = [];

    public event Action? PageChanged;

    public MainViewModel()
    {
        BuildNavGroups();
        if (CredentialStore.Load() is { } saved)
        {
            Username = saved.Username;
            Password = saved.Password;
            RememberMe = true;
        }
        RefreshLocalizedStrings();
    }

    private void BuildNavGroups()
    {
        var main = new NavGroupVm(0, "shell.group_main", true);
        main.Items.Add(new NavItemVm(AppPage.Dashboard, "shell.dashboard", "M3,3 H10 V10 H3 Z M14,3 H21 V10 H14 Z M3,14 H10 V21 H3 Z M14,14 H21 V21 H14 Z"));
        main.Items.Add(new NavItemVm(AppPage.Assistant, "common.ai_assistant", "M12,2 L14.8,9.2 L22,12 L14.8,14.8 L12,22 L9.2,14.8 L2,12 L9.2,9.2 Z"));
        main.Items.Add(new NavItemVm(AppPage.Chats, "common.chats", "M4,4 H20 V16 H10 L5,20 V16 H4 Z"));
        main.Items.Add(new NavItemVm(AppPage.Tasks, "common.tasks", "M12,3 A9,9 0 1 1 11.99,3 Z M8.5,12.2 L11,14.7 L16,9.5"));

        var crm = new NavGroupVm(1, "shell.group_crm", true);
        crm.Items.Add(new NavItemVm(AppPage.Leads, "shell.leads", "M3,4 H21 L14,12.5 V20 L10,18 V12.5 Z"));
        crm.Items.Add(new NavItemVm(AppPage.Quotes, "shell.quotes", "M5,3 H15 L19,7 V21 H5 Z M8,11 H16 M8,15 H14"));
        crm.Items.Add(new NavItemVm(AppPage.Clients, "common.clients", "M12,11 A4,4 0 1 1 11.99,11 Z M4,21 C4.5,16 8,14.5 12,14.5 C16,14.5 19.5,16 20,21"));
        crm.Items.Add(new NavItemVm(AppPage.Companies, "common.companies", "M4,3 H20 V21 H4 Z M8,7 H10 M14,7 H16 M8,12 H10 M14,12 H16 M10,16 H14 V21 H10 Z"));
        crm.Items.Add(new NavItemVm(AppPage.Products, "common.products", "M12,3 L20,7.5 V16.5 L12,21 L4,16.5 V7.5 Z M4,7.5 L12,12 L20,7.5 M12,12 V21"));
        crm.Items.Add(new NavItemVm(AppPage.Deals, "common.deals", "M4,8 H20 V20 H4 Z M9,8 V5 H15 V8"));

        var fin = new NavGroupVm(2, "shell.group_finance", true);
        fin.Items.Add(new NavItemVm(AppPage.Payments, "common.payments", "M3,6 H21 V18 H3 Z M3,10 H21 M6,14 H11"));
        fin.Items.Add(new NavItemVm(AppPage.Documents, "common.documents", "M6,3 H15 L19,7 V21 H6 Z M9,11 H16 M9,15 H14"));
        fin.Items.Add(new NavItemVm(AppPage.Reports, "common.reports", "M4,20 H20 M7,20 V13 M12,20 V7 M17,20 V10"));

        var admin = new NavGroupVm(3, "shell.administration", false);
        admin.Items.Add(new NavItemVm(AppPage.Users, "common.users", "M12,11 A4,4 0 1 1 11.99,11 Z M4,21 C4.5,16 8,14.5 12,14.5 C16,14.5 19.5,16 20,21"));
        admin.Items.Add(new NavItemVm(AppPage.Scheduler, "shell.scheduler", "M12,3 A9,9 0 1 1 11.99,3 Z M12,7 V12 L16,14"));
        admin.Items.Add(new NavItemVm(AppPage.Audit, "shell.audit", "M5,3 H19 V21 H5 Z M8,8 H16 M8,12 H16 M8,16 H13"));
        admin.Items.Add(new NavItemVm(AppPage.Webhooks, "shell.webhooks", "M7,7 A2.5,2.5 0 1 1 6.99,7 Z M17,7 A2.5,2.5 0 1 1 16.99,7 Z M12,17 A2.5,2.5 0 1 1 11.99,17 Z M8.5,9 L11,15 M15.5,9 L13,15"));
        admin.Items.Add(new NavItemVm(AppPage.Customization, "shell.customization", "M4,8 H20 M4,16 H20 M9,8 A2,2 0 1 1 8.99,8 Z M15,16 A2,2 0 1 1 14.99,16 Z"));

        NavGroups.Add(main);
        NavGroups.Add(crm);
        NavGroups.Add(fin);
        NavGroups.Add(admin);

        Navigate(AppPage.Dashboard);
    }

    public void RefreshLocalizedStrings()
    {
        foreach (var g in NavGroups)
            g.RefreshTitle();

        WelcomeText = TOr("common.welcome", "Welcome");
        WelcomeLine = string.IsNullOrWhiteSpace(DisplayName) ? WelcomeText : $"{WelcomeText}, {DisplayName}";
        SearchCrmLabel = TOr("shell.search_crm", "Search CRM");
        SignInLabel = LoginBusy
            ? TOr("login.signing_in", "Signing in...")
            : TOr("login.sign_in", "Sign In");
        SignInSubtitle = TOr("login.enter_your_account_credentials", "Enter your account credentials");
        UsernameLabel = TOr("login.username", "Username");
        UsernamePlaceholder = TOr("login.enter_your_username", "Enter your username");
        PasswordLabel = TOr("login.password", "Password");
        PasswordPlaceholder = TOr("common.enter_your_password", "Enter your password");
        MfaCodeLabel = TOr("login.mfa_code", "2FA / Recovery Code");
        MfaPlaceholder = TOr("login.mfa_placeholder", "6-digit code");
        RememberMeLabel = TOr("login.remember_me", "Remember me");
        ServerButtonLabel = TOr("settings.server", "Server...");
        RefreshButtonText = DashboardLoading
            ? TOr("common.refreshing", "Refreshing...")
            : TOr("common.refresh", "Refresh");
        OnlineLabel = $"{TOr("shell.online", "Online")}: 1";
        KpiActiveTasksLabel = TOr("shell.active_tasks", "Active tasks");
        KpiOverdueLabel = TOr("common.overdue", "Overdue");
        KpiOpenDealsLabel = TOr("shell.open_deals", "Open deals");
        UrgentTasksTitle = TOr("shell.needs_attention", "Needs Attention");
        UrgentTasksSub = TOr("shell.overdue_and_high_priority_active_tasks", "Overdue and high-priority active tasks");
        UrgentTasksEmptyText = TOr("shell.no_urgent_tasks_everything_is_under_control", "No urgent tasks — everything is under control");
        OpenDealsTitle = TOr("shell.active_deals", "Active Deals");
        OpenDealsSub = TOr("shell.latest_open_deals_in_progress", "Latest open deals in progress");
        OpenDealsEmptyText = TOr("shell.no_active_deals_yet", "No active deals yet");
        NotificationsTitle = TOr("shell.notifications", "Notifications");
        ThemeSectionLabel = TOr("settings.theme", "Theme");
        LanguageSectionLabel = TOr("settings.language", "Language");
        AboutButtonLabel = TOr("settings.about", "About");
        SignOutButtonLabel = TOr("settings.sign_out", "Sign out");

        UpdateDashboardCaptions(0);
        UpdateMascotState();
        UpdateCurrentPageTitle();
        UpdatePaletteResults();
    }

    partial void OnUsernameChanged(string value)
    {
        UsernameProgress = Math.Min(value.Length, 20) / 20.0;
        UpdateMascotState();
    }

    partial void OnPasswordFocusedChanged(bool value) => UpdateMascotState();

    partial void OnShowPasswordChanged(bool value)
    {
        PasswordCharDisplay = value ? '\0' : '•';
        UpdateMascotState();
    }

    partial void OnLoginErrorChanged(string value) => UpdateMascotState();

    partial void OnLoginBusyChanged(bool value)
    {
        SignInLabel = value
            ? TOr("login.signing_in", "Signing in...")
            : TOr("login.sign_in", "Sign In");
    }

    private void UpdateMascotState()
    {
        FoxMood mood;
        if (!string.IsNullOrEmpty(LoginError))
            mood = FoxMood.Alert;
        else if (PasswordFocused)
            mood = ShowPassword ? FoxMood.Peeking : FoxMood.CoveringEyes;
        else if (!string.IsNullOrEmpty(Username))
            mood = FoxMood.LookingAtUser;
        else
            mood = FoxMood.Idle;

        MascotMood = mood;
        MascotHintText = mood switch
        {
            FoxMood.CoveringEyes => TOr("login.not_peeking_your_password_is_safe", "Not peeking — your password is safe"),
            FoxMood.Peeking => TOr("login.checking_password_before_signing_in", "Checking password before signing in"),
            FoxMood.Alert => TOr("login.check_your_username_or_password_and_try_again", "Check your username or password and try again"),
            FoxMood.LookingAtUser => TOr("login.great_now_enter_your_password", "Great, now enter your password"),
            _ => TOr("login.one_workspace_for_clients_deals_and_tasks", "One workspace for clients, deals and tasks")
        };
    }

    [RelayCommand]
    public void ToggleShowPassword() => ShowPassword = !ShowPassword;

    [RelayCommand]
    public void ToggleRememberMe() => RememberMe = !RememberMe;

    private static string TOr(string key, string fallback)
    {
        var v = App.I18n.T(key);
        return v == key ? fallback : v;
    }

    private void UpdateCurrentPageTitle()
    {
        foreach (var g in NavGroups)
        {
            foreach (var item in g.Items)
            {
                if (item.Page == CurrentPage)
                {
                    CurrentPageTitle = item.Title;
                    return;
                }
            }
        }
    }

    partial void OnSearchQueryChanged(string value) => UpdatePaletteResults();

    private void UpdatePaletteResults()
    {
        PaletteResults.Clear();
        var q = SearchQuery.Trim();
        foreach (var g in NavGroups)
        {
            if (!g.IsVisible) continue;
            foreach (var item in g.Items)
            {
                if (string.IsNullOrEmpty(q) || item.Title.Contains(q, StringComparison.OrdinalIgnoreCase))
                    PaletteResults.Add(item);
            }
        }
    }

    [RelayCommand]
    public void Navigate(AppPage page)
    {
        CurrentPage = page;
        foreach (var g in NavGroups)
        {
            var contains = false;
            foreach (var item in g.Items)
            {
                item.IsActive = item.Page == page;
                if (item.IsActive) contains = true;
            }
            if (contains && !g.IsExpanded)
                g.IsExpanded = true;
        }
        UpdateCurrentPageTitle();
        IsCommandPaletteOpen = false;
        PageChanged?.Invoke();
    }

    [RelayCommand]
    public void ToggleGroup(NavGroupVm group)
    {
        group.IsExpanded = !group.IsExpanded;
    }

    [RelayCommand]
    public async Task LoginAsync()
    {
        if (LoginBusy) return;
        LoginError = string.Empty;
        if (string.IsNullOrWhiteSpace(Username) || string.IsNullOrEmpty(Password))
        {
            LoginError = TOr("app.enter_username_and_password", "Enter username and password");
            return;
        }

        LoginBusy = true;
        try
        {
            var session = await App.Api.LoginAsync(Username, Password, MfaRequired ? TotpCode : null);
            if (RememberMe)
                CredentialStore.Save(Username.Trim(), Password);
            else
                CredentialStore.Clear();

            ApplySession(session);
            await RefreshDashboardAsync();
        }
        catch (MfaRequiredException)
        {
            MfaRequired = true;
            LoginError = TOr("auth.mfa_required", "Enter your 2FA code");
        }
        catch (LoginLockedException ex)
        {
            LoginError = ex.RetryAfterSecs is > 0
                ? $"Too many attempts. Wait {ex.RetryAfterSecs}s."
                : TOr("auth.too_many_failed_login_attempts_please_wait_and_t", "Too many failed attempts");
        }
        catch (Exception ex)
        {
            LoginError = ex.Message == "INVALID_CREDENTIALS"
                ? TOr("auth.invalid_username_or_password", "Invalid username or password")
                : ex.Message;
        }
        finally
        {
            LoginBusy = false;
        }
    }

    private void ApplySession(SessionInfo session)
    {
        DisplayName = session.ResolvedDisplayName;
        var parts = DisplayName.Split(' ', StringSplitOptions.RemoveEmptyEntries);
        UserInitials = parts.Length >= 2
            ? $"{char.ToUpperInvariant(parts[0][0])}{char.ToUpperInvariant(parts[1][0])}"
            : DisplayName.Length > 0
                ? char.ToUpperInvariant(DisplayName[0]).ToString()
                : "C";

        CanViewFinance = session.ResolvedCanViewFinance;
        CanAdminister = session.ResolvedCanAdminister;
        WelcomeLine = string.IsNullOrWhiteSpace(DisplayName) ? WelcomeText : $"{WelcomeText}, {DisplayName}";
        RoleCaption = CanAdminister
            ? TOr("common.administrator", "Administrator")
            : CanViewFinance
                ? TOr("common.manager_2", "Manager")
                : TOr("shell.employee", "Employee");

        NavGroups[2].IsVisible = CanViewFinance;
        NavGroups[3].IsVisible = CanAdminister;

        IsAuthenticated = true;
        MfaRequired = false;
        TotpCode = string.Empty;
        Navigate(AppPage.Dashboard);
        UpdatePaletteResults();
    }

    [RelayCommand]
    public async Task RefreshDashboardAsync()
    {
        if (!IsAuthenticated || DashboardLoading) return;
        DashboardLoading = true;
        RefreshButtonText = TOr("common.refreshing", "Refreshing...");
        try
        {
            var tasksTask = SafeAsync(() => App.Api.GetTaskBoardAsync(), new TaskBoardDto());
            var ordersTask = SafeAsync(() => App.Api.GetOrdersAsync(), new List<OrderSummary>());
            var debtorsTask = CanViewFinance
                ? SafeAsync(() => App.Api.GetDebtorsPageAsync(1, 20), new PageResult<DebtorSummary>())
                : Task.FromResult(new PageResult<DebtorSummary>());
            var notifTask = SafeAsync(() => App.Api.GetNotificationsAsync(), new List<NotificationEntry>());

            await Task.WhenAll(tasksTask, ordersTask, debtorsTask, notifTask);

            var board = await tasksTask;
            ActiveTasksCount = board.Active.Count;
            OverdueTasksCount = board.Overdue.Count;
            UrgentTasks.Clear();
            foreach (var t in board.Overdue.Concat(board.Active).Take(6))
                UrgentTasks.Add(t);

            var orders = await ordersTask;
            var open = orders.Where(o => !o.Closed && !string.Equals(o.Status, "CANCELLED", StringComparison.OrdinalIgnoreCase)).ToList();
            OpenDealsCount = open.Count;
            OpenDealsSumText = $"{open.Sum(o => o.TotalAmount):N2} €";
            OpenDeals.Clear();
            foreach (var o in open.Take(6))
                OpenDeals.Add(o);

            var debtors = await debtorsTask;
            var unpaid = debtors.Content.Where(d => d.OutstandingAmount > 0.01).ToList();
            var totalDebt = unpaid.Sum(d => d.OutstandingAmount);
            TotalDebtText = $"{totalDebt:N2} €";
            UnpaidDebtors.Clear();
            foreach (var d in unpaid.Take(6))
                UnpaidDebtors.Add(d);

            var notifs = await notifTask;
            Notifications.Clear();
            foreach (var n in notifs)
                Notifications.Add(n);
            UnreadNotificationsCount = notifs.Count(n => !n.Read);

            UpdateDashboardCaptions(board.Upcoming.Count, totalDebt);

            // Update sidebar count badges
            var tasksNav = NavGroups[0].Items.FirstOrDefault(i => i.Page == AppPage.Tasks);
            if (tasksNav is not null)
            {
                var total = ActiveTasksCount + OverdueTasksCount;
                tasksNav.BadgeText = total > 0 ? total.ToString() : null;
            }
            var dealsNav = NavGroups[1].Items.FirstOrDefault(i => i.Page == AppPage.Deals);
            if (dealsNav is not null)
                dealsNav.BadgeText = OpenDealsCount > 0 ? OpenDealsCount.ToString() : null;
        }
        finally
        {
            DashboardLoading = false;
            RefreshButtonText = TOr("common.refresh", "Refresh");
        }
    }

    private void UpdateDashboardCaptions(int upcomingTasks, double totalDebt = 0)
    {
        KpiActiveTasksSub = upcomingTasks > 0
            ? $"{TOr("shell.upcoming", "Upcoming")}: {upcomingTasks}"
            : TOr("shell.currently_active", "Currently Active");

        KpiOverdueSub = OverdueTasksCount > 0
            ? TOr("shell.urgent_attention", "Urgent Attention")
            : TOr("shell.all_tasks_on_track", "All tasks on track");

        KpiOpenDealsSub = OpenDealsCount == 0
            ? TOr("shell.no_open_deals", "No open deals")
            : $"{TOr("common.amount", "Amount")}: {OpenDealsSumText}";

        if (CanViewFinance)
        {
            KpiFourthLabel = TOr("shell.due", "DUE");
            KpiFourthValue = UnpaidDebtors.Count.ToString();
            KpiFourthSub = UnpaidDebtors.Count == 0
                ? TOr("shell.no_overdue_balances", "No overdue balances")
                : $"{TOr("common.remaining", "Remaining")}: {totalDebt:N2} €";
        }
        else
        {
            KpiFourthLabel = TOr("shell.notifications", "Notifications");
            KpiFourthValue = UnreadNotificationsCount.ToString();
            KpiFourthSub = UnreadNotificationsCount > 0
                ? TOr("shell.unread_events", "Unread Events")
                : TOr("shell.all_caught_up", "All caught up");
        }
    }

    private static async Task<T> SafeAsync<T>(Func<Task<T>> call, T fallback)
    {
        try { return await call(); }
        catch { return fallback; }
    }

    [RelayCommand]
    public async Task LogoutAsync()
    {
        IsSettingsPopoverOpen = false;
        IsNotificationsPopoverOpen = false;
        await App.Api.LogoutAsync();
        IsAuthenticated = false;
        UrgentTasks.Clear();
        OpenDeals.Clear();
        UnpaidDebtors.Clear();
        Notifications.Clear();
    }

    [RelayCommand]
    public void SaveServerUrl()
    {
        var trimmed = ServerUrlInput.Trim().TrimEnd('/');
        if (!string.IsNullOrEmpty(trimmed))
        {
            App.Settings.ServerUrl = trimmed;
            App.Settings.Save();
            App.Api.SetBaseUrl(trimmed);
        }
        IsServerModalOpen = false;
    }

    [RelayCommand]
    public void SetTheme(string mode)
    {
        var parsed = mode switch
        {
            "light" => AppThemeMode.Light,
            "system" => AppThemeMode.System,
            _ => AppThemeMode.Dark
        };
        App.Theme.SetMode(parsed);
        App.Settings.ThemeMode = mode;
        App.Settings.Save();
    }

    [RelayCommand]
    public void SetLanguage(string code)
    {
        var lang = I18nService.ParseLanguage(code);
        App.I18n.SetLanguage(lang);
        App.Settings.Language = I18nService.ToCode(lang);
        App.Settings.Save();
        RefreshLocalizedStrings();
    }

    [RelayCommand]
    public async Task CheckServerVersionAsync()
    {
        if (ServerVersionLoading) return;
        ServerVersionLoading = true;
        ServerVersionText = TOr("common.loading", "Loading...");
        try
        {
            var v = await App.Api.GetServerVersionAsync();
            ServerVersionText = v.StartsWith('v') || v.StartsWith('V') ? v : $"v{v}";
        }
        catch
        {
            ServerVersionText = TOr("settings.unavailable", "Unavailable");
        }
        finally
        {
            ServerVersionLoading = false;
        }
    }
}
