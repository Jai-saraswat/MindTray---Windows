using System;
using System.Collections.ObjectModel;
using Microsoft.UI.Input;
using Microsoft.UI.Windowing;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;
using Windows.Graphics;
using Windows.System;
using Windows.UI.Core;

namespace MindTray.Desktop;

public sealed partial class MainWindow : Window
{
    private readonly ObservableCollection<ThoughtThread> thoughts = new();

    private ThoughtThread? activeThread;
    private TrayIcon? tray;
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
        if (trayReady)
            return;

        CaptureStatus.Text = "Tray unavailable. MindTray is open in window mode.";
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

        SelectedThoughtText.Text = activeThread.Text;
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
        if (activeThread is null)
            return;

        activeThread.StartReflection();
        RefreshThread();
        ReplyBox.Focus(FocusState.Programmatic);
    }

    private void SendReply_Click(object sender, RoutedEventArgs args) => SendReply();

    private void SendReply()
    {
        if (activeThread is null)
            return;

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
            tray?.Dispose();
        }
    }

    private void Quit()
    {
        quitting = true;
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

    private int replyCount;

    public ThoughtThread(string text, DateTimeOffset createdAt)
    {
        Text = text;
        TimeLabel = createdAt.ToLocalTime().ToString("d MMM · h:mm tt");
    }

    public string Text { get; }
    public string TimeLabel { get; }
    public string ReplyDraft { get; set; } = string.Empty;
    public ObservableCollection<ThoughtMessage> Messages { get; } = new();

    public void StartReflection()
    {
        if (Messages.Count == 0)
            Messages.Add(new ThoughtMessage(
                SampleAuthor, "What made this thought worth saving?"));
    }

    public void AddReply(string text)
    {
        Messages.Add(new ThoughtMessage("You", text));
        Messages.Add(new ThoughtMessage(
            SampleAuthor, FollowUps[replyCount % FollowUps.Length]));
        replyCount++;
    }
}

public sealed record ThoughtMessage(string Author, string Text);
