using Avalonia.Controls;
using Avalonia.Input;
using Avalonia.Interactivity;
using Corevia.Avalonia.Animations;
using Corevia.Avalonia.ViewModels;

namespace Corevia.Avalonia.Views;

public partial class MainWindow : Window
{
    private readonly MainViewModel _vm;

    public MainWindow()
    {
        InitializeComponent();
        _vm = new MainViewModel();
        DataContext = _vm;

        UpdateThemeLogos(App.Theme.IsLight);
        App.Theme.ThemeChanged += UpdateThemeLogos;
        _vm.PageChanged += () => MacOsMotion.AnimatePageEnter(WorkspaceHost);

        KeyDown += OnWindowKeyDown;
    }

    private void UpdateThemeLogos(bool isLight)
    {
        _vm.IsLightTheme = isLight;
        var bmp = App.LoadAppLogo(isLight);
        TitleLogoImage.Source = bmp;
        TitleLogoImageAnon.Source = bmp;
        AboutLogoImage.Source = bmp;
    }

    private void OnPasswordGotFocus(object? sender, FocusChangedEventArgs e)
        => _vm.PasswordFocused = true;

    private void OnPasswordLostFocus(object? sender, RoutedEventArgs e)
        => _vm.PasswordFocused = false;

    private void OnLoginFieldKeyDown(object? sender, KeyEventArgs e)
    {
        if (e.Key == Key.Enter && !_vm.LoginBusy)
        {
            _vm.LoginCommand.Execute(null);
            e.Handled = true;
        }
    }

    private void OnWindowKeyDown(object? sender, KeyEventArgs e)
    {
        if (_vm.IsAuthenticated && e.Key == Key.K && e.KeyModifiers.HasFlag(KeyModifiers.Control))
        {
            ToggleCommandPalette();
            e.Handled = true;
            return;
        }

        if (e.Key == Key.Escape)
        {
            if (_vm.IsCommandPaletteOpen)
            {
                OnClosePalette(sender, null!);
                e.Handled = true;
            }
            else if (_vm.IsAboutModalOpen)
            {
                OnCloseAboutModal(sender, null!);
                e.Handled = true;
            }
            else if (_vm.IsServerModalOpen)
            {
                OnCloseServerModal(sender, null!);
                e.Handled = true;
            }
            else if (_vm.IsSettingsPopoverOpen || _vm.IsNotificationsPopoverOpen)
            {
                _vm.IsSettingsPopoverOpen = false;
                _vm.IsNotificationsPopoverOpen = false;
                e.Handled = true;
            }
        }
    }

    private void OnTitleBarPointerPressed(object? sender, PointerPressedEventArgs e)
    {
        if (e.ClickCount == 2)
        {
            WindowState = WindowState == WindowState.Maximized ? WindowState.Normal : WindowState.Maximized;
            return;
        }
        if (e.GetCurrentPoint(this).Properties.IsLeftButtonPressed)
            BeginMoveDrag(e);
    }

    private void OnMinimizeClick(object? sender, RoutedEventArgs e)
        => WindowState = WindowState.Minimized;

    private void OnMaximizeClick(object? sender, RoutedEventArgs e)
        => WindowState = WindowState == WindowState.Maximized ? WindowState.Normal : WindowState.Maximized;

    private void OnCloseClick(object? sender, RoutedEventArgs e)
        => Close();

    private void OnToggleNotifications(object? sender, RoutedEventArgs e)
    {
        _vm.IsSettingsPopoverOpen = false;
        _vm.IsNotificationsPopoverOpen = !_vm.IsNotificationsPopoverOpen;
        if (_vm.IsNotificationsPopoverOpen)
            MacOsMotion.AnimatePopoverOpen(NotificationsPopoverCard);
    }

    private void OnToggleSettings(object? sender, RoutedEventArgs e)
    {
        _vm.IsNotificationsPopoverOpen = false;
        _vm.IsSettingsPopoverOpen = !_vm.IsSettingsPopoverOpen;
        if (_vm.IsSettingsPopoverOpen)
            MacOsMotion.AnimatePopoverOpen(SettingsPopoverCard);
    }

    private void OnClosePopovers(object? sender, PointerPressedEventArgs e)
    {
        _vm.IsNotificationsPopoverOpen = false;
        _vm.IsSettingsPopoverOpen = false;
    }

    private void OnOpenServerModal(object? sender, RoutedEventArgs e)
    {
        _vm.IsSettingsPopoverOpen = false;
        _vm.IsServerModalOpen = true;
        MacOsMotion.AnimateModalSheetOpen(ServerModalCard, ServerModalScrim);
    }

    private void OnCloseServerModal(object? sender, RoutedEventArgs? e)
    {
        if (!_vm.IsServerModalOpen) return;
        MacOsMotion.AnimateModalSheetClose(ServerModalCard, ServerModalScrim, () => _vm.IsServerModalOpen = false);
    }

    private void OnCloseServerModal(object? sender, PointerPressedEventArgs e)
        => OnCloseServerModal(sender, (RoutedEventArgs?)null);

    private void OnOpenAboutModal(object? sender, RoutedEventArgs e)
    {
        _vm.IsSettingsPopoverOpen = false;
        _vm.IsAboutModalOpen = true;
        MacOsMotion.AnimateModalSheetOpen(AboutModalCard, AboutModalScrim);
        _ = _vm.CheckServerVersionAsync();
    }

    private void OnCloseAboutModal(object? sender, RoutedEventArgs? e)
    {
        if (!_vm.IsAboutModalOpen) return;
        MacOsMotion.AnimateModalSheetClose(AboutModalCard, AboutModalScrim, () => _vm.IsAboutModalOpen = false);
    }

    private void OnCloseAboutModal(object? sender, PointerPressedEventArgs e)
        => OnCloseAboutModal(sender, (RoutedEventArgs?)null);

    private void OnOpenCommandPalette(object? sender, RoutedEventArgs e)
        => ToggleCommandPalette();

    private void ToggleCommandPalette()
    {
        if (_vm.IsCommandPaletteOpen)
        {
            OnClosePalette(this, null);
        }
        else
        {
            _vm.SearchQuery = string.Empty;
            _vm.IsCommandPaletteOpen = true;
            MacOsMotion.AnimateModalSheetOpen(PaletteCard, PaletteScrim);
            PaletteSearchBox.Focus();
        }
    }

    private void OnClosePalette(object? sender, PointerPressedEventArgs? e)
    {
        if (!_vm.IsCommandPaletteOpen) return;
        MacOsMotion.AnimateModalSheetClose(PaletteCard, PaletteScrim, () => _vm.IsCommandPaletteOpen = false);
    }
}
