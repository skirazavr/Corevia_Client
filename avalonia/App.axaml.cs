using Avalonia;
using Avalonia.Controls;
using Avalonia.Controls.ApplicationLifetimes;
using Avalonia.Markup.Xaml;
using Avalonia.Media.Imaging;
using Avalonia.Platform;
using Corevia.Avalonia.Core;
using Corevia.Avalonia.Views;

namespace Corevia.Avalonia;

public sealed class App : Application
{
    public static AppSettings Settings { get; private set; } = new();
    public static I18nService I18n { get; } = new();
    public static ThemeService Theme { get; } = new();
    public static CoreviaApiClient Api { get; private set; } = new("http://localhost:8080");

    private TrayIcon? _trayIcon;
    private MainWindow? _mainWindow;

    public override void Initialize()
    {
        AvaloniaXamlLoader.Load(this);
    }

    public static Bitmap LoadAppLogo(bool light)
    {
        var uri = new Uri(light
            ? "avares://Corevia/Assets/Icons/app_light.png"
            : "avares://Corevia/Assets/Icons/app_dark.png");
        using var stream = AssetLoader.Open(uri);
        return new Bitmap(stream);
    }

    public override void OnFrameworkInitializationCompleted()
    {
        Settings = AppSettings.LoadOrCreate();
        Api = new CoreviaApiClient(Settings.ResolvedServerUrl());
        I18n.Initialize(I18nService.ParseLanguage(Settings.Language));
        Theme.Initialize(Settings.ThemeMode);

        if (ApplicationLifetime is IClassicDesktopStyleApplicationLifetime desktop)
        {
            desktop.ShutdownMode = ShutdownMode.OnMainWindowClose;
            SetupTrayIcon(desktop);

            var splash = new SplashWindow();
            desktop.MainWindow = splash;
            splash.Show();

            _ = RunStartupSequenceAsync(desktop, splash);
        }

        base.OnFrameworkInitializationCompleted();
    }

    private void SetupTrayIcon(IClassicDesktopStyleApplicationLifetime desktop)
    {
        try
        {
            using var iconStream = AssetLoader.Open(new Uri("avares://Corevia/Assets/Icons/app_dark.png"));
            var menu = new NativeMenu();
            var openItem = new NativeMenuItem("Corevia CRM");
            openItem.Click += (_, _) => ShowMainWindow();
            var exitItem = new NativeMenuItem(I18n.T("common.exit") is { Length: > 0 } s && s != "common.exit" ? s : "Exit");
            exitItem.Click += (_, _) => desktop.Shutdown();
            menu.Add(openItem);
            menu.Add(new NativeMenuItemSeparator());
            menu.Add(exitItem);

            _trayIcon = new TrayIcon
            {
                Icon = new WindowIcon(iconStream),
                ToolTipText = "Corevia CRM",
                Menu = menu,
                IsVisible = true
            };
            _trayIcon.Clicked += (_, _) => ShowMainWindow();
        }
        catch
        {
            // Non-fatal if tray icon registration fails.
        }
    }

    private void ShowMainWindow()
    {
        if (_mainWindow is null) return;
        _mainWindow.Show();
        _mainWindow.WindowState = WindowState.Normal;
        _mainWindow.Activate();
    }

    private async Task RunStartupSequenceAsync(IClassicDesktopStyleApplicationLifetime desktop, SplashWindow splash)
    {
        await splash.RunLoadingSequenceAsync();

        _mainWindow = new MainWindow();
        desktop.MainWindow = _mainWindow;
        _mainWindow.Show();
        splash.Close();
    }
}
