using System;
using System.Collections.ObjectModel;
using System.IO;
using System.Threading.Tasks;
using Microsoft.UI.Input;
using Microsoft.UI.Windowing;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Media.Imaging;
using Windows.Graphics;
using Windows.System;
using Windows.UI.Core;

namespace MindTray.Desktop;

public sealed partial class MainWindow : Window
{
    private readonly ObservableCollection<ThoughtThread> thoughts = new();

    private ThoughtThread? activeThread;
    private TrayIcon? tray;
    private ScreenSnip? screenSnip;
    private bool trayReady;
    private bool quitting;

    public MainWindow()
    {
        InitializeComponent();

        SystemBackdrop = new MicaBackdrop();
        ThoughtList.ItemsSource = thoughts;
        LoadQuickIdeas();

        var area = DisplayArea.Primary.WorkArea;
        AppWindow.Resize(new SizeInt32(
            Math.Min(940, area.Width),
            Math.Min(700, area.Height)));

        AppWindow.Closing += OnClosing;
    }

    internal void StartInTray()
    {
        var hwnd = WinRT.Interop.WindowNative.GetWindowHandle(this);
        tray = new TrayIcon(
            hwnd, OpenFromTray, Quit, OpenQuickCapture,
            () => ThemePicker.SelectedIndex,
            index => ThemePicker.SelectedIndex = index);

        trayReady = tray.Register();
        TrayStatus.Text = trayReady
            ? "Tray ready · click the icon for quick capture"
            : "Tray unavailable · MindTray will stay open";

        screenSnip = new ScreenSnip(
            this,
            message => CaptureStatus.Text = message,
            AddSnipThoughtAsync);
        if (screenSnip.Register())
            CaptureStatus.Text = "Screen capture ready · Ctrl+Alt+Shift+S";

        if (!trayReady)
            OpenFromTray();
    }

    internal void OpenFromTray()
    {
        AppWindow.Show();
        Activate();
        DispatcherQueue.TryEnqueue(() =>
        {
            var composer = activeThread is null ? ThoughtBox : ReplyBox;
            composer.Focus(FocusState.Programmatic);
        });
    }

    private void ThemePicker_SelectionChanged(
        object sender, SelectionChangedEventArgs args)
    {
        if (Root is null || sender is not ComboBox picker)
            return;

        Root.RequestedTheme = picker.SelectedIndex switch
        {
            1 => ElementTheme.Light,
            2 => ElementTheme.Dark,
            _ => ElementTheme.Default
        };
    }

    private void NewThought_Click(object sender, RoutedEventArgs args)
    {
        ThoughtList.SelectedItem = null;
        ThoughtBox.Focus(FocusState.Programmatic);
    }

    private async void ScreenSnip_Click(object sender, RoutedEventArgs args)
    {
        if (screenSnip is null)
        {
            CaptureStatus.Text = "Screen capture is not available.";
            return;
        }

        await screenSnip.CaptureAsync();
    }

    private Task AddSnipThoughtAsync(string imagePath)
    {
        quickCapture ??= new QuickCaptureWindow(SaveQuickIdea, SaveSnipThought);
        return quickCapture.ShowSnipNearTray(
            WinRT.Interop.WindowNative.GetWindowHandle(this),
            Root.RequestedTheme,
            imagePath);
    }

    private void SaveSnipThought(string imagePath, string note)
    {
        string? clearError = null;
        try
        {
            ClearExistingIdeas();
        }
        catch (Exception error) when (
            error is IOException or UnauthorizedAccessException)
        {
            clearError = error.Message;
        }

        var thought = new ThoughtThread(
            string.IsNullOrWhiteSpace(note) ? "Screen capture" : note,
            DateTimeOffset.Now,
            imagePath);
        thoughts.Insert(0, thought);
        EmptyThoughts.Visibility = Visibility.Collapsed;
        ThoughtList.SelectedItem = thought;
        ThoughtList.ScrollIntoView(thought);

        CaptureStatus.Text = clearError is null
            ? $"Screen thought added for this session · image saved to {imagePath}"
            : $"Screen thought added, but some existing ideas couldn’t be cleared: {clearError}";
    }

    private void ClearExistingIdeas()
    {
        if (Directory.Exists(CaptureDirectory))
        {
            foreach (var path in Directory.EnumerateFiles(CaptureDirectory, "*.json"))
                File.Delete(path);
        }

        ThoughtList.SelectedItem = null;
        thoughts.Clear();
        activeThread = null;
        MessageList.ItemsSource = null;
        ReplyBox.Text = string.Empty;
        ThreadView.Visibility = Visibility.Collapsed;
        NewThoughtView.Visibility = Visibility.Visible;
        EmptyThoughts.Visibility = Visibility.Visible;
    }

    private void ThoughtList_SelectionChanged(
        object sender, SelectionChangedEventArgs args)
    {
        if (activeThread is not null)
            activeThread.ReplyDraft = ReplyBox.Text;

        activeThread = ThoughtList.SelectedItem as ThoughtThread;

        if (activeThread is null)
        {
            NewThoughtView.Visibility = Visibility.Visible;
            ThreadView.Visibility = Visibility.Collapsed;
            MessageList.ItemsSource = null;
            ReplyBox.Text = string.Empty;
            return;
        }

        EmptyThreadPrompt.Text = activeThread.IsImageThought
            ? "Ready to reflect on this image?"
            : "Ready to think this through?";
        StartReflectionButton.Content = activeThread.IsImageThought
            ? "Reflect on image"
            : "Start reflection";
        ReplyBox.PlaceholderText = activeThread.IsImageThought
            ? "Write a reply about this image…"
            : "Write a reply…";
        MessageList.ItemsSource = activeThread.Messages;
        ReplyBox.Text = activeThread.ReplyDraft;
        NewThoughtView.Visibility = Visibility.Collapsed;
        ThreadView.Visibility = Visibility.Visible;
        RefreshThread();
    }

    private void ThoughtBox_TextChanged(object sender, TextChangedEventArgs args)
    {
        if (SaveButton is not null && sender is TextBox input)
            SaveButton.IsEnabled = !string.IsNullOrWhiteSpace(input.Text);
    }

    private void ReplyBox_TextChanged(object sender, TextChangedEventArgs args)
    {
        if (SendButton is not null && sender is TextBox input)
            SendButton.IsEnabled = !string.IsNullOrWhiteSpace(input.Text);
    }

    private void Composer_PreviewKeyDown(object sender, KeyRoutedEventArgs args)
    {
        if (args.Key != VirtualKey.Enter)
            return;

        var state = InputKeyboardSource.GetKeyStateForCurrentThread(VirtualKey.Control);
        if ((state & CoreVirtualKeyStates.Down) == 0)
            return;

        args.Handled = true;

        if (ReferenceEquals(sender, ThoughtBox))
            SaveThought();
        else if (ReferenceEquals(sender, ReplyBox))
            SendReply();
    }

    private void SaveThought_Click(object sender, RoutedEventArgs args) => SaveThought();

    private void SaveThought()
    {
        var text = ThoughtBox.Text.Trim();
        if (text.Length == 0)
            return;

        var thread = new ThoughtThread(text, DateTimeOffset.Now);
        thoughts.Insert(0, thread);

        EmptyThoughts.Visibility = Visibility.Collapsed;
        ThoughtBox.Text = string.Empty;
        ThoughtList.SelectedItem = thread;
        ThoughtList.ScrollIntoView(thread);

        // The first reply remains optional after saving.
        ReplyBox.Focus(FocusState.Programmatic);
    }

    private void StartReflection_Click(object sender, RoutedEventArgs args)
    {
        activeThread = ThoughtList.SelectedItem as ThoughtThread;
        if (activeThread is null)
        {
            CaptureStatus.Text = "Select a thought before starting a reflection.";
            return;
        }

        activeThread.StartReflection();
        RefreshThread();
        ReplyBox.Focus(FocusState.Programmatic);
    }

    private void SendReply_Click(object sender, RoutedEventArgs args) => SendReply();

    private void SendReply()
    {
        activeThread = ThoughtList.SelectedItem as ThoughtThread;
        if (activeThread is null)
        {
            CaptureStatus.Text = "Select a thought before sending a reply.";
            return;
        }

        var text = ReplyBox.Text.Trim();
        if (text.Length == 0)
            return;

        activeThread.AddReply(text);
        ReplyBox.Text = string.Empty;
        activeThread.ReplyDraft = string.Empty;
        RefreshThread();
        ReplyBox.Focus(FocusState.Programmatic);
    }

    private void RefreshThread()
    {
        if (activeThread is null)
            return;

        var messages = activeThread.Messages;
        EmptyThread.Visibility = messages.Count == 0
            ? Visibility.Visible
            : Visibility.Collapsed;

        if (messages.Count > 0)
            MessageList.ScrollIntoView(messages[^1]);
    }

    private void OnClosing(AppWindow sender, AppWindowClosingEventArgs args)
    {
        if (quitting)
            return;

        if (trayReady)
        {
            args.Cancel = true;
            AppWindow.Hide();
        }
        else
        {
            screenSnip?.Dispose();
            tray?.Dispose();
        }
    }

    private void Quit()
    {
        quitting = true;
        screenSnip?.Dispose();
        tray?.Dispose();
        Close();
        Application.Current.Exit();
    }
}

public sealed class ThoughtThread
{
    private const string SampleAuthor = "MindTray · sample reply";

    private static readonly string[] FollowUps =
    {
        "What part of this feels most important to you?",
        "Would you like to understand it better, or try a small next step?",
        "If you gave this ten minutes, how would you want to spend them?",
        "What would make you decide to come back to this later?"
    };

    private static readonly string[] ImageFollowUps =
    {
        "What about that detail feels important to you?",
        "How does this image connect to the note you added?",
        "What would you like to explore or do next?",
        "Would it help to add another detail while it’s fresh?"
    };

    private int replyCount;

    public ThoughtThread(
        string text, DateTimeOffset createdAt, string? imagePath = null)
    {
        Text = text;
        TimeLabel = createdAt.ToLocalTime().ToString("d MMM · h:mm tt");
        ImagePath = imagePath;

        if (imagePath is not null)
        {
            var preview = new BitmapImage { DecodePixelWidth = 640 };
            preview.UriSource = new Uri(imagePath, UriKind.Absolute);
            ImagePreview = preview;
        }
    }

    public string Text { get; }
    public string TimeLabel { get; }
    public string? ImagePath { get; }
    public bool IsImageThought => ImagePath is not null;
    public BitmapImage? ImagePreview { get; }
    public Visibility ImageVisibility =>
        ImagePreview is null ? Visibility.Collapsed : Visibility.Visible;
    public string ReplyDraft { get; set; } = string.Empty;
    public ObservableCollection<ThoughtMessage> Messages { get; } = new();

    public void StartReflection()
    {
        AddThoughtToConversation();
        if (Messages.Count == 1)
        {
            Messages.Add(new ThoughtMessage(
                SampleAuthor,
                IsImageThought
                    ? "What detail in this image made it worth saving?"
                    : "What made this thought worth saving?"));
        }
    }

    public void AddReply(string text)
    {
        StartReflection();
        Messages.Add(new ThoughtMessage("You", text));
        var followUps = IsImageThought ? ImageFollowUps : FollowUps;
        Messages.Add(new ThoughtMessage(
            SampleAuthor, followUps[replyCount % followUps.Length]));
        replyCount++;
    }

    private void AddThoughtToConversation()
    {
        if (Messages.Count > 0 && Messages[0].IsOriginalThought)
            return;

        Messages.Insert(0, new ThoughtMessage(
            "You", Text, ImagePreview, IsOriginalThought: true));
    }
}

public sealed record ThoughtMessage(
    string Author,
    string Text,
    BitmapImage? Image = null,
    bool IsOriginalThought = false)
{
    public HorizontalAlignment MessageAlignment =>
        Author == "You" ? HorizontalAlignment.Right : HorizontalAlignment.Left;
    public Visibility ImageVisibility =>
        Image is null ? Visibility.Collapsed : Visibility.Visible;
}
