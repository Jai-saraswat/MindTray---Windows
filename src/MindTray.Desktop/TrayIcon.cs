using System;
using System.Runtime.InteropServices;

namespace MindTray.Desktop;

internal sealed class TrayIcon : IDisposable
{
    private const uint IconId = 1;
    private const uint TrayMessage = 0x8001;
    private const uint OpenCommand = 1;
    private const uint QuitCommand = 2;
    private const uint SystemThemeCommand = 10;

    private readonly nint window;
    private readonly Action open;
    private readonly Action quit;
    private readonly Action quickCapture;
    private readonly Func<int> getTheme;
    private readonly Action<int> setTheme;
    private readonly Native.SubclassProc handler;
    private readonly uint taskbarCreated;
    private bool attached;

    internal TrayIcon(nint window, Action open, Action quit, Action quickCapture,
        Func<int> getTheme, Action<int> setTheme)
    {
        this.window = window;
        this.open = open;
        this.quit = quit;
        this.quickCapture = quickCapture;
        this.getTheme = getTheme;
        this.setTheme = setTheme;
        handler = HandleMessage;
        taskbarCreated = Native.RegisterWindowMessage("TaskbarCreated");
    }

    internal bool Register()
    {
        attached = Native.SetWindowSubclass(window, handler, 1, 0);
        if (attached && AddIcon())
            return true;

        Dispose();
        return false;
    }

    private bool AddIcon()
    {
        var data = CreateData();
        data.Flags = 1 | 2 | 4;
        data.CallbackMessage = TrayMessage;
        data.Icon = Native.LoadIcon(0, (nint)32512);
        data.Tooltip = "MindTray";
        return Native.ShellNotifyIcon(0, ref data);
    }

    private Native.IconData CreateData() => new()
    {
        Size = (uint)Marshal.SizeOf<Native.IconData>(),
        Window = window,
        Id = IconId,
        Tooltip = string.Empty,
        Info = string.Empty,
        InfoTitle = string.Empty
    };

    private nint HandleMessage(nint hwnd, uint message, nuint wParam,
        nint lParam, nuint id, nuint data)
    {
        if (taskbarCreated != 0 && message == taskbarCreated)
            AddIcon();

        if (message == TrayMessage && wParam == IconId)
        {
            if (lParam == (nint)0x0202)
                quickCapture();
            else if (lParam == (nint)0x0205)
                ShowMenu();

            return 0;
        }

        return Native.DefSubclassProc(hwnd, message, wParam, lParam);
    }

    private void ShowMenu()
    {
        if (!Native.GetCursorPos(out var position))
            return;

        var menu = Native.CreatePopupMenu();
        if (menu == 0)
            return;

        uint choice;
        try
        {
            Native.AppendMenu(menu, 0, OpenCommand, "Open MindTray");
            Native.SetMenuDefaultItem(menu, OpenCommand, 0);

            var appearance = Native.CreatePopupMenu();
            if (appearance != 0)
            {
                var selected = getTheme();

                Native.AppendMenu(appearance, selected == 0 ? 8u : 0u,
                    SystemThemeCommand, "System");
                Native.AppendMenu(appearance, selected == 1 ? 8u : 0u,
                    SystemThemeCommand + 1, "Light");
                Native.AppendMenu(appearance, selected == 2 ? 8u : 0u,
                    SystemThemeCommand + 2, "Dark");

                if (!Native.AppendMenu(menu, 0x0010, (nuint)appearance, "Appearance"))
                    Native.DestroyMenu(appearance);
            }

            Native.AppendMenu(menu, 0x0800, 0, null);
            Native.AppendMenu(menu, 0, QuitCommand, "Quit MindTray");

            Native.SetForegroundWindow(window);
            choice = Native.TrackPopupMenu(
                menu, 0x0102, position.X, position.Y, 0, window, 0);
            Native.PostMessage(window, 0, 0, 0);
        }
        finally
        {
            Native.DestroyMenu(menu);
        }

        if (choice == OpenCommand)
            open();
        else if (choice == QuitCommand)
            quit();
        else if (choice >= SystemThemeCommand && choice <= SystemThemeCommand + 2)
            setTheme((int)(choice - SystemThemeCommand));
    }

    public void Dispose()
    {
        if (!attached)
            return;

        var data = CreateData();
        Native.ShellNotifyIcon(2, ref data);
        Native.RemoveWindowSubclass(window, handler, 1);
        attached = false;
    }

    private static class Native
    {
        [UnmanagedFunctionPointer(CallingConvention.Winapi)]
        internal delegate nint SubclassProc(
            nint hwnd, uint message, nuint wParam, nint lParam, nuint id, nuint data);

        [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
        internal struct IconData
        {
            internal uint Size;
            internal nint Window;
            internal uint Id, Flags, CallbackMessage;
            internal nint Icon;

            [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 128)]
            internal string Tooltip;

            internal uint State, StateMask;

            [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 256)]
            internal string Info;

            internal uint TimeoutOrVersion;

            [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 64)]
            internal string InfoTitle;

            internal uint InfoFlags;
            internal Guid Guid;
            internal nint BalloonIcon;
        }

        [StructLayout(LayoutKind.Sequential)]
        internal struct Point { internal int X, Y; }

        [DllImport("shell32.dll", EntryPoint = "Shell_NotifyIconW", ExactSpelling = true)]
        internal static extern bool ShellNotifyIcon(uint message, ref IconData data);

        [DllImport("comctl32.dll")]
        internal static extern bool SetWindowSubclass(nint hwnd, SubclassProc proc, nuint id, nuint data);

        [DllImport("comctl32.dll")]
        internal static extern bool RemoveWindowSubclass(nint hwnd, SubclassProc proc, nuint id);

        [DllImport("comctl32.dll")]
        internal static extern nint DefSubclassProc(nint hwnd, uint message, nuint wParam, nint lParam);

        [DllImport("user32.dll", CharSet = CharSet.Unicode)]
        internal static extern uint RegisterWindowMessage(string message);

        [DllImport("user32.dll", EntryPoint = "LoadIconW", ExactSpelling = true)]
        internal static extern nint LoadIcon(nint instance, nint resource);

        [DllImport("user32.dll")]
        internal static extern nint CreatePopupMenu();

        [DllImport("user32.dll", CharSet = CharSet.Unicode)]
        internal static extern bool AppendMenu(nint menu, uint flags, nuint id, string? text);

        [DllImport("user32.dll")]
        internal static extern bool SetMenuDefaultItem(nint menu, uint item, uint byPosition);

        [DllImport("user32.dll")]
        internal static extern bool GetCursorPos(out Point point);

        [DllImport("user32.dll")]
        internal static extern bool SetForegroundWindow(nint hwnd);

        [DllImport("user32.dll")]
        internal static extern uint TrackPopupMenu(
            nint menu, uint flags, int x, int y, int reserved, nint hwnd, nint rect);

        [DllImport("user32.dll", EntryPoint = "PostMessageW", ExactSpelling = true)]
        internal static extern bool PostMessage(nint hwnd, uint message, nuint wParam, nint lParam);

        [DllImport("user32.dll")]
        internal static extern bool DestroyMenu(nint menu);
    }
}


