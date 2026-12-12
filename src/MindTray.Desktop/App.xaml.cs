using Microsoft.UI.Xaml;

namespace MindTray.Desktop;

public partial class App : Application
{
    private MainWindow? window;

    public App()
    {
        InitializeComponent();
    }

    protected override void OnLaunched(LaunchActivatedEventArgs args)
    {
        if (window is not null)
        {
            window.OpenFromTray();
            return;
        }

        window = new MainWindow();
        window.StartInTray();
    }
}