using Avalonia.Controls;
using Corevia.Avalonia.Animations;

namespace Corevia.Avalonia.Views;

public partial class SplashWindow : Window
{
    private const double TrackWidth = 320.0;

    public SplashWindow()
    {
        InitializeComponent();
        LogoImage.Source = App.LoadAppLogo(App.Theme.IsLight);
        SplashMascot.IsLightTheme = App.Theme.IsLight;
        UnifiedText.Text = TOr("splash.unified_crm_workspace", "Unified CRM Workspace");
        SubtitleText.Text = TOr("splash.clients_deals_finance_team", "Clients · Deals · Finance · Team");
        StageText.Text = TOr("splash.checking_libraries", "Checking libraries...");
        PercentText.Text = "8%";

        Opened += (_, _) => MacOsMotion.AnimatePageEnter(this);
    }

    private static string TOr(string key, string fallback)
    {
        var v = App.I18n.T(key);
        return v == key ? fallback : v;
    }

    public async Task RunLoadingSequenceAsync()
    {
        SetStage(0.28, TOr("splash.checking_libraries", "Checking libraries..."));
        await Task.Delay(220);

        SetStage(0.84, TOr("splash.preparing_interface", "Preparing interface..."));
        await Task.Delay(260);

        SetStage(1.0, TOr("common.ready", "Ready"));
        await Task.Delay(220);
    }

    private void SetStage(double progress, string label)
    {
        SplashMascot.UserProgress = progress;
        ProgressFill.Width = TrackWidth * progress;
        StageText.Text = label;
        PercentText.Text = $"{Math.Round(progress * 100)}%";
    }
}
