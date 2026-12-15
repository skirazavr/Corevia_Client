using Avalonia.Controls;
using Corevia.Avalonia.Animations;

namespace Corevia.Avalonia.Views;

public partial class SplashWindow : Window
{
    public SplashWindow()
    {
        InitializeComponent();
        LogoImage.Source = App.LoadAppLogo(App.Theme.IsLight);
        SubtitleText.Text = TOr("splash.clients_deals_finance_team", "Clients · Deals · Finance · Team");
        StageText.Text = TOr("splash.checking_libraries", "Checking libraries...");

        Opened += (_, _) => MacOsMotion.AnimatePageEnter(this);
    }

    private static string TOr(string key, string fallback)
    {
        var v = App.I18n.T(key);
        return v == key ? fallback : v;
    }

    public async Task RunLoadingSequenceAsync()
    {
        ProgressFill.Width = 140;
        await Task.Delay(220);

        StageText.Text = TOr("splash.initializing_modules", "Initializing modules...");
        ProgressFill.Width = 340;
        await Task.Delay(260);

        StageText.Text = TOr("common.ready", "Ready");
        ProgressFill.Width = 502;
        await Task.Delay(220);
    }
}
