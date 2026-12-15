using System;
using System.ComponentModel;
using System.Diagnostics;
using System.Globalization;
using System.IO;
using System.Runtime.InteropServices;
using System.Threading.Tasks;
using Microsoft.UI.Xaml;
using Windows.Storage.AccessCache;
using Windows.ApplicationModel.DataTransfer;
using Windows.Storage;
using Windows.Storage.Pickers;
using Windows.System;

namespace MindTray.Desktop;

internal sealed class ScreenSnip : IDisposable
{
    private const uint WmHotkey = 0x0312;
    private const int HotkeyId = 0x4D54;
    private const uint Modifiers = 0x0001 | 0x0002 | 0x0004 | 0x4000;
    private const uint KeyS = 0x53;
    private const uint Cancelled = 499;
    private const string CaptureFolderToken = "MindTray.ScreenSnipFolder";
    private const int SwRestore = 9;
    private const int SwMinimize = 6;
    private const int SwHide = 0;
    private static readonly nuint SubclassId = 0x4D54;

    private readonly nint hwnd;
    private readonly Microsoft.UI.Dispatching.DispatcherQueue dispatcher;
    private readonly Action<string> reportStatus;
    private readonly Func<string, Task> onImageSaved;
    private readonly SubclassProc subclass;
    private bool registered;
    private bool attached;
    private bool capturing;
    private bool disposed;

    internal ScreenSnip(
        Window owner,
        Action<string> reportStatus,
        Func<string, Task> onImageSaved)
    {
        hwnd = WinRT.Interop.WindowNative.GetWindowHandle(owner);
        dispatcher = owner.DispatcherQueue;
        this.reportStatus = reportStatus;
        this.onImageSaved = onImageSaved;
        subclass = HandleMessage;
    }

    internal bool Register()
    {
        if (disposed)
            throw new ObjectDisposedException(nameof(ScreenSnip));

        if (registered)
            return true;

        if (!SetWindowSubclass(hwnd, subclass, SubclassId, 0))
        {
            reportStatus("MindTray couldn’t attach the screen-capture shortcut.");
            return false;
        }

        attached = true;

        if (RegisterHotKey(hwnd, HotkeyId, Modifiers, KeyS))
        {
            registered = true;
            return true;
        }

        var error = Marshal.GetLastWin32Error();
        RemoveWindowSubclass(hwnd, subclass, SubclassId);
        attached = false;

        reportStatus(error == 1409
            ? "Ctrl+Alt+Shift+S is already registered by another app."
            : $"Couldn’t register the capture shortcut: {new Win32Exception(error).Message}");
        return false;
    }

    internal async Task CaptureAsync()
    {
        if (disposed || capturing)
            return;

        capturing = true;

        try
        {
            var correlationId = Guid.NewGuid().ToString("D");
            var uri = new Uri(
                "ms-screenclip://capture/image?rectangle" +
                "&api-version=1.2&enabledModes=RectangleSnip" +
                "&user-agent=MindTray" +
                $"&x-request-correlation-id={correlationId}");

            var options = new LauncherOptions
            {
                TargetApplicationPackageFamilyName =
                    "Microsoft.ScreenSketch_8wekyb3d8bbwe"
            };

            WinRT.Interop.InitializeWithWindow.Initialize(options, hwnd);

            var result = await Launcher.LaunchUriForResultsAsync(uri, options);
            if (disposed)
                return;

            if (result.Status != LaunchUriStatus.Success || result.Result is null)
            {
                reportStatus($"Couldn’t open Snipping Tool: {result.Status}.");
                return;
            }

            var values = result.Result;

            if (!values.TryGetValue("code", out var codeValue))
            {
                var responseKeys = string.Join(", ", values.Keys);
                Debug.WriteLine($"Snipping Tool response omitted 'code'. Keys: {responseKeys}");
                reportStatus(
                    $"Snipping Tool response omitted its status code. Fields: {responseKeys}");
                return;
            }

            if (!TryReadStatusCode(codeValue, out var code))
            {
                var valueType = codeValue?.GetType().FullName ?? "null";
                Debug.WriteLine(
                    $"Snipping Tool returned an unsupported status-code type: {valueType}");
                reportStatus($"Snipping Tool returned an unreadable status code ({valueType}).");
                return;
            }

            if (code == Cancelled)
                return;

            if (code != 200)
            {
                reportStatus($"Snipping Tool couldn’t complete the capture ({code}).");
                return;
            }

            if (!values.TryGetValue("x-request-correlation-id", out var correlationValue) ||
                !string.Equals(
                    correlationValue as string, correlationId, StringComparison.OrdinalIgnoreCase) ||
                !values.TryGetValue("file-access-token", out var tokenValue) ||
                tokenValue is not string token ||
                string.IsNullOrWhiteSpace(token))
            {
                reportStatus("Snipping Tool returned an unmatched capture.");
                return;
            }

            var image = await SharedStorageAccessManager.RedeemTokenForFileAsync(token);
            if (disposed)
                return;

            var folder = await GetSavedCaptureFolderAsync();
            if (folder is null)
            {
                folder = await PickCaptureFolderAsync();
                if (folder is null)
                    return;

                StorageApplicationPermissions.FutureAccessList.AddOrReplace(
                    CaptureFolderToken, folder);
            }

            if (disposed || folder is null)
                return;

            var fileName = $"MindTray-{DateTime.Now:yyyyMMdd-HHmmss}{image.FileType}";
            var saved = await image.CopyAsync(
                folder, fileName, NameCollisionOption.GenerateUniqueName);

            if (!disposed)
                await onImageSaved(saved.Path);
        }
        catch (Exception error)
        {
            Debug.WriteLine(error);

            if (!disposed)
                reportStatus($"Couldn’t capture or save the snip: {error.Message}");
        }
        finally
        {
            capturing = false;
        }
    }

    private nint HandleMessage(
        nint window, uint message, nuint wParam, nint lParam,
        nuint id, nuint data)
    {
        if (message == WmHotkey && wParam == (nuint)HotkeyId)
        {
            dispatcher.TryEnqueue(() => { _ = CaptureAsync(); });
            return 0;
        }

        return DefSubclassProc(window, message, wParam, lParam);
    }

    private static async Task<StorageFolder?> GetSavedCaptureFolderAsync()
    {
        var accessList = StorageApplicationPermissions.FutureAccessList;
        if (!accessList.ContainsItem(CaptureFolderToken))
            return null;

        try
        {
            return await accessList.GetFolderAsync(CaptureFolderToken);
        }
        catch (Exception error) when (
            error is FileNotFoundException
                or UnauthorizedAccessException
                or COMException)
        {
            Debug.WriteLine($"Saved snip folder is unavailable: {error}");
            accessList.Remove(CaptureFolderToken);
            return null;
        }
    }

    private async Task<StorageFolder?> PickCaptureFolderAsync()
    {
        var picker = new FolderPicker
        {
            SuggestedStartLocation = PickerLocationId.PicturesLibrary,
            SettingsIdentifier = CaptureFolderToken
        };
        picker.FileTypeFilter.Add("*");
        WinRT.Interop.InitializeWithWindow.Initialize(picker, hwnd);

        var wasVisible = IsWindowVisible(hwnd);
        var wasMinimized = IsIconic(hwnd);
        try
        {
            if (!wasVisible || wasMinimized)
                ShowWindow(hwnd, SwRestore);

            SetForegroundWindow(hwnd);
            return await picker.PickSingleFolderAsync();
        }
        finally
        {
            if (!wasVisible)
                ShowWindow(hwnd, SwHide);
            else if (wasMinimized)
                ShowWindow(hwnd, SwMinimize);
        }
    }

    private static bool TryReadStatusCode(object? value, out int code)
    {
        switch (value)
        {
            case int integer:
                code = integer;
                return true;
            case uint unsignedInteger when unsignedInteger <= int.MaxValue:
                code = (int)unsignedInteger;
                return true;
            case long longInteger when longInteger is >= int.MinValue and <= int.MaxValue:
                code = (int)longInteger;
                return true;
            case ulong unsignedLong when unsignedLong <= int.MaxValue:
                code = (int)unsignedLong;
                return true;
            case short shortInteger:
                code = shortInteger;
                return true;
            case ushort unsignedShort:
                code = unsignedShort;
                return true;
            case byte byteInteger:
                code = byteInteger;
                return true;
            case sbyte signedByte:
                code = signedByte;
                return true;
            case string text when int.TryParse(
                text, NumberStyles.Integer, CultureInfo.InvariantCulture, out var parsed):
                code = parsed;
                return true;
            default:
                code = default;
                return false;
        }
    }

    public void Dispose()
    {
        if (disposed)
            return;

        disposed = true;

        if (registered)
            UnregisterHotKey(hwnd, HotkeyId);

        if (attached)
            RemoveWindowSubclass(hwnd, subclass, SubclassId);

        registered = false;
        attached = false;
    }

    [UnmanagedFunctionPointer(CallingConvention.Winapi)]
    private delegate nint SubclassProc(
        nint window, uint message, nuint wParam, nint lParam, nuint id, nuint data);

    [DllImport("user32.dll", SetLastError = true)]
    private static extern bool RegisterHotKey(nint window, int id, uint modifiers, uint key);

    [DllImport("user32.dll")]
    private static extern bool UnregisterHotKey(nint window, int id);

    [DllImport("comctl32.dll")]
    private static extern bool SetWindowSubclass(
        nint window, SubclassProc callback, nuint id, nuint data);

    [DllImport("comctl32.dll")]
    private static extern bool RemoveWindowSubclass(
        nint window, SubclassProc callback, nuint id);

    [DllImport("comctl32.dll")]
    private static extern nint DefSubclassProc(
        nint window, uint message, nuint wParam, nint lParam);

    [DllImport("user32.dll")]
    private static extern bool IsWindowVisible(nint window);

    [DllImport("user32.dll")]
    private static extern bool IsIconic(nint window);

    [DllImport("user32.dll")]
    private static extern bool ShowWindow(nint window, int command);

    [DllImport("user32.dll")]
    private static extern bool SetForegroundWindow(nint window);
}