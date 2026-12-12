using System;
using System.Collections.Generic;
using System.IO;
using System.Runtime.InteropServices;
using System.Text.Json;
using Microsoft.UI.Windowing;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Media.Animation;
using Windows.Graphics;
using Windows.System;
using Windows.UI.ViewManagement;

namespace MindTray.Desktop;

public sealed partial class MainWindow
{
    private QuickCaptureWindow? quickCapture;

    private static readonly string CaptureDirectory = Path.Combine(
        Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),
        "MindTray",
        "QuickIdeas");

    private void OpenQuickCapture()
    {
        quickCapture ??= new QuickCaptureWindow(SaveQuickIdea);

        quickCapture.ShowNearTray(
            WinRT.Interop.WindowNative.GetWindowHandle(this),
            Root.RequestedTheme);
    }

    private void SaveQuickIdea(string text)
    {
        var idea = new QuickIdea(text, DateTimeOffset.UtcNow);

        Directory.CreateDirectory(CaptureDirectory);
        var path = Path.Combine(CaptureDirectory, $"{Guid.NewGuid():N}.json");
        var pending = path + ".pending";

        File.WriteAllText(pending, JsonSerializer.Serialize(idea));
        File.Move(pending, path);

        thoughts.Insert(0, new ThoughtThread(idea.Text, idea.CreatedAt));
        EmptyThoughts.Visibility = Visibility.Collapsed;
    }

    private void LoadQuickIdeas()
    {
        if (!Directory.Exists(CaptureDirectory))
            return;

        var ideas = new List<QuickIdea>();

        foreach (var path in Directory.EnumerateFiles(CaptureDirectory, "*.json"))
        {
            try
            {
                var idea = JsonSerializer.Deserialize<QuickIdea>(File.ReadAllText(path));

                if (idea is not null && !string.IsNullOrWhiteSpace(idea.Text))
                    ideas.Add(idea);
            }
            catch (Exception ex) when (ex is IOException
                                       or UnauthorizedAccessException
                                       or JsonException)
            {
                // Keep unreadable records on disk and load the remaining ideas.
            }
        }

        ideas.Sort((first, second) => second.CreatedAt.CompareTo(first.CreatedAt));

        foreach (var idea in ideas)
            thoughts.Add(new ThoughtThread(idea.Text, idea.CreatedAt));

        if (thoughts.Count > 0)
            EmptyThoughts.Visibility = Visibility.Collapsed;
    }

    public sealed record QuickIdea(string Text, DateTimeOffset CreatedAt);
}

internal sealed class QuickCaptureWindow : Window
{
    private readonly Action<string> save;
    private readonly Grid root;
    private readonly Grid composer;
    private readonly FrameworkElement confirmation;
    private readonly TextBlock savedLabel;
    private readonly TextBox input;
    private readonly TextBlock status;
    private readonly Button saveButton;
    private readonly DispatcherTimer confirmationTimer;
    private readonly UISettings uiSettings = new();

    private bool opened;
    private bool showingConfirmation;
    private Storyboard? motion;

    internal QuickCaptureWindow(Action<string> save)
    {
        this.save = save;
        Title = "Add an idea";
        AppWindow.IsShownInSwitchers = false;

        if (AppWindow.Presenter is OverlappedPresenter presenter)
        {
            presenter.SetBorderAndTitleBar(false, false);
            presenter.IsResizable = false;
        }

        var hwnd = WinRT.Interop.WindowNative.GetWindowHandle(this);
        var smallCorners = 3;
        var noBorderColor = 0xFFFFFFFEu;

        DwmSetWindowAttribute(hwnd, 33, ref smallCorners, sizeof(int));
        DwmSetWindowAttribute(hwnd, 34, ref noBorderColor, sizeof(uint));

        root = (Grid)Microsoft.UI.Xaml.Markup.XamlReader.Load(Layout);
        composer = (Grid)root.FindName("Composer");
        confirmation = (FrameworkElement)root.FindName("Confirmation");
        savedLabel = (TextBlock)root.FindName("SavedLabel");
        input = (TextBox)root.FindName("IdeaInput");
        status = (TextBlock)root.FindName("Status");
        saveButton = (Button)root.FindName("SaveButton");
        var closeButton = (Button)root.FindName("CloseButton");

        confirmationTimer = new DispatcherTimer
        {
            Interval = TimeSpan.FromMilliseconds(1400)
        };
        confirmationTimer.Tick += (_, _) => Hide();

        root.PreviewKeyDown += OnKeyDown;
        closeButton.Click += (_, _) => Hide();
        saveButton.Click += (_, _) => Save();

        input.TextChanged += (_, _) =>
        {
            saveButton.IsEnabled = !string.IsNullOrWhiteSpace(input.Text);
            status.Text = string.Empty;
        };

        Activated += (_, args) =>
        {
            if (opened && args.WindowActivationState == WindowActivationState.Deactivated)
                Hide();
        };

        Content = root;
    }

    internal void ShowNearTray(nint owner, ElementTheme theme)
    {
        confirmationTimer.Stop();
        showingConfirmation = false;

        root.RequestedTheme = theme;
        composer.Visibility = Visibility.Visible;
        confirmation.Visibility = Visibility.Collapsed;
        savedLabel.Text = string.Empty;
        status.Text = string.Empty;

        PositionNearTray(owner);

        AppWindow.Show();
        Activate();
        opened = true;

        AnimateIn(composer);

        DispatcherQueue.TryEnqueue(() =>
        {
            if (opened && !showingConfirmation)
                input.Focus(FocusState.Programmatic);
        });
    }

    private void OnKeyDown(object sender, KeyRoutedEventArgs args)
    {
        if (args.Key == VirtualKey.Escape)
        {
            args.Handled = true;
            Hide();
            return;
        }

        if (args.Key == VirtualKey.Enter &&
            ReferenceEquals(FocusManager.GetFocusedElement(root.XamlRoot), input))
        {
            args.Handled = true;
            Save();
        }
    }

    private void Save()
    {
        if (showingConfirmation)
            return;

        var text = input.Text.Trim();
        if (text.Length == 0)
            return;

        try
        {
            save(text);
        }
        catch (Exception ex) when (ex is IOException or UnauthorizedAccessException)
        {
            status.Text = "Couldn’t save. Try again.";
            return;
        }

        showingConfirmation = true;
        input.Text = string.Empty;

        confirmation.Visibility = Visibility.Visible;
        savedLabel.Text = "Idea saved";
        composer.Visibility = Visibility.Collapsed;

        AnimateIn(confirmation);
        confirmationTimer.Start();
    }

    private void Hide()
    {
        if (!opened)
            return;

        opened = false;
        confirmationTimer.Stop();
        motion?.Stop();
        AppWindow.Hide();
    }

    private void AnimateIn(UIElement element)
    {
        motion?.Stop();

        if (!uiSettings.AnimationsEnabled)
            return;

        var transform = new TranslateTransform();
        element.RenderTransform = transform;

        var duration = new Duration(TimeSpan.FromMilliseconds(150));

        var fade = new DoubleAnimation
        {
            From = 0.55,
            To = 1,
            Duration = duration
        };

        var slide = new DoubleAnimation
        {
            From = 5,
            To = 0,
            Duration = duration,
            EnableDependentAnimation = true,
            EasingFunction = new CubicEase { EasingMode = EasingMode.EaseOut }
        };

        Storyboard.SetTarget(fade, element);
        Storyboard.SetTargetProperty(fade, "Opacity");
        Storyboard.SetTarget(slide, transform);
        Storyboard.SetTargetProperty(slide, "Y");

        motion = new Storyboard();
        motion.Children.Add(fade);
        motion.Children.Add(slide);
        motion.Begin();
    }

    private void PositionNearTray(nint owner)
    {
        var identifier = new IconIdentifier
        {
            Size = (uint)Marshal.SizeOf<IconIdentifier>(),
            Window = owner,
            Id = 1
        };

        var hasAnchor = Shell_NotifyIconGetRect(ref identifier, out var icon) == 0;
        var point = new PointInt32(
            icon.Left + (icon.Right - icon.Left) / 2, icon.Top);

        var display = hasAnchor
            ? DisplayArea.GetFromPoint(point, DisplayAreaFallback.Nearest)
            : DisplayArea.Primary;

        var work = display.WorkArea;
        if (!hasAnchor)
            point = new PointInt32(work.X + work.Width, work.Y + work.Height);

        var monitor = MonitorFromPoint(point, 2);
        var scale = monitor != 0 &&
                    GetDpiForMonitor(monitor, 0, out var dpi, out _) == 0
            ? dpi / 96.0
            : 1.0;

        var width = Math.Min((int)Math.Round(400 * scale), work.Width);
        var height = Math.Min((int)Math.Round(136 * scale), work.Height);
        var gap = (int)Math.Round(16 * scale);

        var x = Math.Clamp(
            point.X - width / 2, work.X, work.X + work.Width - width);
        var y = Math.Clamp(
            point.Y - height - gap, work.Y, work.Y + work.Height - height);

        AppWindow.MoveAndResize(new RectInt32(x, y, width, height));
    }

    private const string Layout = """
        <Grid xmlns="http://schemas.microsoft.com/winfx/2006/xaml/presentation"
              xmlns:x="http://schemas.microsoft.com/winfx/2006/xaml"
              Padding="16,10,14,12"
              RowSpacing="8"
              Background="{ThemeResource ApplicationPageBackgroundThemeBrush}">
            <Grid.RowDefinitions>
                <RowDefinition Height="Auto"/>
                <RowDefinition Height="*"/>
            </Grid.RowDefinitions>

            <Grid>
                <TextBlock Text="New idea"
                           FontSize="16"
                           FontWeight="SemiBold"
                           VerticalAlignment="Center"/>

                <Button x:Name="CloseButton"
                        Content="×"
                        AutomationProperties.Name="Close quick capture"
                        Style="{StaticResource SubtleButtonStyle}"
                        HorizontalAlignment="Right"
                        MinWidth="32"
                        MinHeight="28"
                        Padding="6,0"
                        FontSize="18"/>
            </Grid>

            <Grid x:Name="Composer" Grid.Row="1" RowSpacing="4" ColumnSpacing="8">
                <Grid.RowDefinitions>
                    <RowDefinition Height="Auto"/>
                    <RowDefinition Height="Auto"/>
                </Grid.RowDefinitions>
                <Grid.ColumnDefinitions>
                    <ColumnDefinition Width="*"/>
                    <ColumnDefinition Width="Auto"/>
                </Grid.ColumnDefinitions>

                <TextBox x:Name="IdeaInput"
                         AutomationProperties.Name="New idea"
                         PlaceholderText="Write it down…"
                         MaxLength="4000"
                         MinHeight="36"
                         CornerRadius="8"/>

                <Button x:Name="SaveButton"
                            Grid.Column="1"
                            Content="Save"
                            IsEnabled="False"
                            VerticalAlignment="Stretch"
                            CornerRadius="8"
                            Style="{StaticResource AccentButtonStyle}"/>

                <TextBlock x:Name="Status"
                           Grid.Row="1"
                           Grid.ColumnSpan="2"
                           AutomationProperties.LiveSetting="Polite"
                           FontSize="12"
                           Foreground="{ThemeResource TextFillColorSecondaryBrush}"/>
            </Grid>

            <StackPanel x:Name="Confirmation"
                        Grid.Row="1"
                        Orientation="Horizontal"
                        Spacing="12"
                        VerticalAlignment="Center"
                        Visibility="Collapsed">
                <Border Width="32"
                        Height="32"
                        CornerRadius="16"
                        Background="{ThemeResource AccentFillColorDefaultBrush}">
                    <SymbolIcon Symbol="Accept"
                                HorizontalAlignment="Center"
                                VerticalAlignment="Center"
                                Foreground="{ThemeResource TextOnAccentFillColorPrimaryBrush}"/>
                </Border>

                <StackPanel Spacing="2" VerticalAlignment="Center">
                    <TextBlock x:Name="SavedLabel"
                               FontWeight="SemiBold"
                               AutomationProperties.LiveSetting="Polite"/>
                    <TextBlock Text="You can find it in Your thoughts."
                               FontSize="12"
                               Foreground="{ThemeResource TextFillColorSecondaryBrush}"/>
                </StackPanel>
            </StackPanel>
        </Grid>
        """;

    [StructLayout(LayoutKind.Sequential)]
    private struct IconIdentifier
    {
        internal uint Size;
        internal nint Window;
        internal uint Id;
        internal Guid Guid;
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct NativeRect
    {
        internal int Left, Top, Right, Bottom;
    }

    [DllImport("shell32.dll", ExactSpelling = true)]
    private static extern int Shell_NotifyIconGetRect(
        ref IconIdentifier identifier, out NativeRect rect);

    [DllImport("user32.dll")]
    private static extern nint MonitorFromPoint(PointInt32 point, uint flags);

    [DllImport("shcore.dll")]
    private static extern int GetDpiForMonitor(
        nint monitor, int type, out uint dpiX, out uint dpiY);

    [DllImport("dwmapi.dll")]
    private static extern int DwmSetWindowAttribute(
        nint hwnd, uint attribute, ref int value, uint size);

    [DllImport("dwmapi.dll")]
    private static extern int DwmSetWindowAttribute(
        nint hwnd, uint attribute, ref uint value, uint size);
}

