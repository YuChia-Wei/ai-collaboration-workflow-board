# PowerShell 7, Windows x64. Drive only processes started by this test.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Package,
    [Parameter(Mandatory)][string]$Scratch
)
$ErrorActionPreference = 'Stop'
if (!$IsWindows) { throw 'Windows required' }
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class BoardWindowProbe {
    // Queue these together. The system pointer is intentionally outside the
    // synthetic window, so Windows can also enqueue WM_MOUSELEAVE at any time.
    public static bool MouseBack(IntPtr window) {
        var point = new IntPtr(0x0170018C);
        return PostMessageW(window, 0x0200, IntPtr.Zero, point) &&
               PostMessageW(window, 0x020B, new IntPtr(0x10020), point) &&
               PostMessageW(window, 0x020C, new IntPtr(0x10000), point);
    }
    [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr window);
    [DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr window, uint message, IntPtr wParam, IntPtr lParam);
}
'@
$desktop = (Resolve-Path -LiteralPath (Join-Path $Package 'board-desktop.exe')).Path
$cli = (Resolve-Path -LiteralPath (Join-Path $Package 'wb-sprint.exe')).Path
$directory = Join-Path (Resolve-Path -LiteralPath $Scratch).Path ('native-' + [guid]::NewGuid().ToString('N'))
$null = New-Item -ItemType Directory -Path $directory
$profileFolder = Join-Path $directory '離線 Sprint'
$work = Join-Path $directory '測試 Workspace'
$element = [Windows.Automation.AutomationElement]
$scope = [Windows.Automation.TreeScope]
$all = [Windows.Automation.Condition]::TrueCondition
$metrics = [ordered]@{}

function Start-BoardWindow([string]$Arguments) {
    $process = Start-Process -FilePath $desktop -WorkingDirectory $directory -ArgumentList $Arguments -WindowStyle Hidden -PassThru
    $null = $process.WaitForInputIdle(10000)
    return $process
}

function Get-BoardWindows([Diagnostics.Process]$Process) {
    $match = [Windows.Automation.PropertyCondition]::new($element::ProcessIdProperty, [int]$Process.Id)
    $element::RootElement.FindAll($scope::Children, $match) | Where-Object {
        $_.Current.ControlType -eq [Windows.Automation.ControlType]::Window -and $_.Current.Name.Length -gt 0
    }
}

function Wait-BoardWindow([Diagnostics.Process]$Process, [int]$Skip = 0) {
    $timer = [Diagnostics.Stopwatch]::StartNew()
    do {
        if ($Process.HasExited) { throw "Desktop exited $($Process.ExitCode)" }
        $app = Get-BoardWindows $Process | Where-Object { $_.Current.NativeWindowHandle -ne $Skip } | Select-Object -First 1
        if ($app) { return $app }
        Start-Sleep -Milliseconds 80
    } while ($timer.Elapsed.TotalSeconds -lt 15)
    throw "No test window for process $($Process.Id)"
}

function Find-BoardControl($Window, [string]$Name, [switch]$Invokable) {
    $timer = [Diagnostics.Stopwatch]::StartNew()
    $test = [Windows.Automation.PropertyCondition]::new($element::NameProperty, $Name)
    if ($Invokable) {
        # A Sprint name can also appear as plain text on a card behind a popup.
        $canInvoke = [Windows.Automation.PropertyCondition]::new($element::IsInvokePatternAvailableProperty, $true)
        $test = [Windows.Automation.AndCondition]::new($test, $canInvoke)
    }
    do {
        $control = $Window.FindFirst($scope::Descendants, $test)
        if ($control -and $control.Current.IsEnabled) { return $control }
        Start-Sleep -Milliseconds 75
    } while ($timer.Elapsed.TotalSeconds -lt 10)
    $names = $Window.FindAll($scope::Descendants,$all) | ForEach-Object { $_.Current.Name } | Where-Object { $_ } | Select-Object -First 28
    throw "Missing enabled control '$Name'. Synthetic window contains $($names -join ' | ')"
}

function Invoke-BoardControl($Window, [string]$Name) {
    $target = Find-BoardControl $Window $Name -Invokable
    $target.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
}

function Close-BoardWindow($Window) {
    if (![BoardWindowProbe]::PostMessageW([IntPtr]$Window.Current.NativeWindowHandle,0x0010,0,0)) { throw 'WM_CLOSE failed' }
}

function Stop-BoardTestProcess([Diagnostics.Process]$Process) {
    if ($Process -and !$Process.HasExited) {
        $null = $Process.CloseMainWindow()
        if (!$Process.WaitForExit(2500)) { $Process.Kill(); $Process.WaitForExit() }
    }
}

function Assert-BoardStandalone([Diagnostics.Process]$Process) {
    if (@($Process.Modules.ModuleName | Where-Object { $_ -in 'coreclr.dll', 'clr.dll', 'hostfxr.dll' }).Count) {
        throw 'Desktop process loaded a .NET runtime'
    }
    # Query only our test process. A provider failure is not a successful check.
    $tcp = Get-CimInstance -Namespace root/StandardCimv2 -ClassName MSFT_NetTCPConnection -Filter "OwningProcess = $($Process.Id)"
    if ($tcp) { throw 'Offline window unexpectedly owns a TCP endpoint' }
}

try {
    $timer = [Diagnostics.Stopwatch]::StartNew()
    $sprint = Start-BoardWindow ('--sprints --profile "' + $profileFolder + '"')
    $window = Wait-BoardWindow $sprint
    $null = Find-BoardControl $window '快速開 Task  #102'
    $metrics.firstControlMs = $timer.ElapsedMilliseconds
    $metrics.dpi = [BoardWindowProbe]::GetDpiForWindow([IntPtr]$window.Current.NativeWindowHandle)
    $sprint.Refresh()
    $metrics.sprintWorkingSetMiB = [math]::Round($sprint.WorkingSet64 / 1MB,1)
    $metrics.sprintPrivateMiB = [math]::Round($sprint.PrivateMemorySize64 / 1MB,1)
    $startCpu = $sprint.TotalProcessorTime
    Start-Sleep -Milliseconds 2000
    $sprint.Refresh()
    $metrics.idleCpuMsOver2s = ($sprint.TotalProcessorTime - $startCpu).TotalMilliseconds
    $metrics.steadyWorkingSetMiB = [math]::Round($sprint.WorkingSet64 / 1MB,1)
    Assert-BoardStandalone $sprint
    $null = Find-BoardControl $window '選擇Area'
    $null = Find-BoardControl $window '選擇指派人'
    $combos = [Windows.Automation.PropertyCondition]::new($element::ControlTypeProperty,[Windows.Automation.ControlType]::ComboBox)
    $typePicker = $window.FindAll($scope::Descendants,$combos) | Where-Object { $_.Current.Name -eq '類型' } | Select-Object -First 1
    $typePicker.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
    Invoke-BoardControl $window 'Feature'
    $null = Find-BoardControl $window '1 / 5 組'
    Invoke-BoardControl $window '查看 #91'
    $null = Find-BoardControl $window '直接子項  ·  1'
    Invoke-BoardControl $window '回到看板'
    Invoke-BoardControl $window '清除篩選'
    Invoke-BoardControl $window '狀態看板'
    $null = Find-BoardControl $window '本期無 Task'
    Invoke-BoardControl $window '快速開 Task  #102'
    Invoke-BoardControl $window '預覽 Task'
    $null = Find-BoardControl $window '確認建立 2 筆 Task'
    $before = & $cli show 102 --profile $profileFolder | ConvertFrom-Json
    if ($LASTEXITCODE -or $before.parent.children.Count -ne 0) { throw 'Preview modified the mock' }
    Invoke-BoardControl $window '確認建立 2 筆 Task'
    $null = Find-BoardControl $window '重新核對父項'
    $after = & $cli show 102 --profile $profileFolder | ConvertFrom-Json
    if ($LASTEXITCODE -or ($after.parent.children.title -join '|') -ne '[BE] 開發|[BE] 測試') { throw 'CLI readback differed' }
    foreach ($task in $after.parent.children) {
        if ($task.parent -ne 102 -or $task.tags -ne 'BE' -or $task.iteration -ne '澄河\Sprint 24' -or
            $task.area -ne $after.parent.item.area -or $task.assignedTo -ne $after.parent.item.assignedTo) {
            throw 'Wrong parent, tag, iteration, area or assignee'
        }
    }
    Invoke-BoardControl $window '回到看板'
    Invoke-BoardControl $window '依父項'
    # Both views have a Task button with the same name. Wait for the hierarchy itself.
    $null = Find-BoardControl $window 'Epic #90  線上預約體驗  /  Feature #91  時段管理'
    Invoke-BoardControl $window '快速開 Task  #102'
    Invoke-BoardControl $window '預覽 Task'
    $null = Find-BoardControl $window '全部已有同名 Task，無需建立。'
    Invoke-BoardControl $window '回到看板'
    Invoke-BoardControl $window '連線設定'
    $readonly = Find-BoardControl $window '實際連線 · 唯讀'
    $readonly.GetCurrentPattern([Windows.Automation.SelectionItemPattern]::Pattern).Select()
    $null = Find-BoardControl $window 'API 版本'
    $null = Find-BoardControl $window '測試連線'
    $null = Find-BoardControl $window '重新讀取專案'
    $null = Find-BoardControl $window '手動輸入'
    $null = Find-BoardControl $window 'Collection'
    $team = [Windows.Automation.PropertyCondition]::new($element::NameProperty, '團隊')
    if ($window.FindFirst($scope::Descendants,$team)) { throw 'Unexpected team field in connection settings' }
    $masked = [Windows.Automation.PropertyCondition]::new($element::IsPasswordProperty, $true)
    if (!$window.FindFirst($scope::Descendants, $masked)) { throw 'Expected a password field' }
    Invoke-BoardControl $window '取消'
    $null = Find-BoardControl $window '快速開 Task  #102'
    if (Test-Path -LiteralPath (Join-Path $profileFolder 'azure.json')) { throw 'Cancelled connection was persisted' }
    $sprint.Refresh()
    $metrics.afterTasksMiB = [math]::Round($sprint.WorkingSet64 / 1MB,1)
    $metrics.peakWorkingSetMiB = [math]::Round($sprint.PeakWorkingSet64 / 1MB,1)
    Close-BoardWindow $window
    if (!$sprint.WaitForExit(5000) -or $sprint.ExitCode) { throw 'Sprint shutdown' }
    if (Get-ChildItem -LiteralPath $directory -Recurse -File -Filter '*.sqlite*') { throw 'Unexpected SQLite data' }
    'PASS Windows UI Automation, offline preview, Task creation, CLI readback, duplicate detection and shutdown'
} finally {
    Stop-BoardTestProcess $sprint
}
$workspaceArguments = '--data-dir "' + $work + '"'
try {
    $main = Start-BoardWindow $workspaceArguments
    $owner = Wait-BoardWindow $main
    $null = Find-BoardControl $owner 'Sprint 看板'
    Invoke-BoardControl $owner '建立範例產品'
    $null = Find-BoardControl $owner '變更產品名稱'
    Invoke-BoardControl $owner '工作流與觀察'
    $null = Find-BoardControl $owner '建立工作流'
    Invoke-BoardControl $owner 'Sprint 看板'
    Invoke-BoardControl $owner '查看 #102'
    $null = Find-BoardControl $owner '重現步驟'
    Invoke-BoardControl $owner 'AI 工作區'
    $null = Find-BoardControl $owner '建立工作流'
    Invoke-BoardControl $owner 'Sprint 看板'
    $null = Find-BoardControl $owner '重現步驟'
    # UI Automation invokes controls without mouse motion. egui-winit needs a
    # client pointer position before it can deliver a button event.
    $handle = [IntPtr]$owner.Current.NativeWindowHandle
    if (!$handle -or $owner.Current.ProcessId -ne $main.Id) { throw 'Expected the test window' }
    if (![BoardWindowProbe]::MouseBack($handle)) { throw 'Send mouse back' }
    # The detail page also has a Quick Task button for #102. Assert a different card.
    $null = Find-BoardControl $owner '快速開 Task  #101'
    Invoke-BoardControl $owner '資料來源　Azure DevOps'
    Invoke-BoardControl $owner '本機產品'
    $null = Find-BoardControl $owner '設計無空位的提示'
    Invoke-BoardControl $owner '依 Sprint 篩選　所有 Sprint'
    Invoke-BoardControl $owner 'Sprint 01'
    $null = Find-BoardControl $owner '依 Sprint 篩選　Sprint 01'
    Invoke-BoardControl $owner 'AI 工作區'
    $null = Find-BoardControl $owner '建立工作流'
    Invoke-BoardControl $owner 'Sprint 看板'
    $null = Find-BoardControl $owner '依 Sprint 篩選　Sprint 01'
    Invoke-BoardControl $owner '資料來源　本機產品'
    Invoke-BoardControl $owner 'Azure DevOps'
    $null = Find-BoardControl $owner '快速開 Task  #102'
    'PASS Windows UI Automation, local Sprint filter, independent workspace and Azure views'
    Invoke-BoardControl $owner 'AI 工作區'
    $null = Find-BoardControl $owner '建立工作流'
    $main.Refresh()
    $metrics.workspaceMiB = [math]::Round($main.WorkingSet64 / 1MB,1)
    Assert-BoardStandalone $main
    try {
        $blocked = Start-BoardWindow $workspaceArguments
        $denied = Wait-BoardWindow $blocked
        $null = Find-BoardControl $denied '工作區正在使用中'
        Invoke-BoardControl $denied '關閉'
        if (!$blocked.WaitForExit(5000) -or $blocked.ExitCode -eq 0) { throw 'Expected a blocked second process' }
    } finally {
        Stop-BoardTestProcess $blocked
    }
    Invoke-BoardControl $owner '另開視窗'
    $peer = Wait-BoardWindow $main $owner.Current.NativeWindowHandle
    $null = Find-BoardControl $peer '變更產品名稱'
    if ($peer.Current.NativeWindowHandle -eq $owner.Current.NativeWindowHandle) { throw 'Missing second HWND' }
    if (!$peer.Current.Name.Contains('Workflow Board') -or !$owner.Current.Name.Contains('Workflow Board')) {
        throw 'A window was exposed with a temporary or missing title'
    }
    Invoke-BoardControl $peer '變更產品名稱'
    $null = Find-BoardControl $peer '儲存'
    $null = Find-BoardControl $owner '變更產品名稱'
    $main.Refresh()
    $metrics.twoWindowsMiB = [math]::Round($main.WorkingSet64 / 1MB,1)
    Invoke-BoardControl $peer '取消'
    $null = Find-BoardControl $peer '變更產品名稱'
    Close-BoardWindow $peer
    $limit = [Diagnostics.Stopwatch]::StartNew()
    while (@(Get-BoardWindows $main).Count -ne 1 -and $limit.Elapsed.TotalSeconds -lt 6) { Start-Sleep -Milliseconds 75 }
    if (@(Get-BoardWindows $main).Count -ne 1) { throw 'Unexpected live window count' }
    $null = Find-BoardControl $owner '變更產品名稱'
    Close-BoardWindow $owner
    if (!$main.WaitForExit(5000) -or $main.ExitCode) { throw 'Workspace shutdown' }
    'PASS Windows UI Automation, workspace lock, second native window, independent form and shutdown'
} finally {
    Stop-BoardTestProcess $main
}
try {
    $reopened = Start-BoardWindow $workspaceArguments
    $saved = Wait-BoardWindow $reopened
    $null = Find-BoardControl $saved '變更產品名稱'
    $null = Find-BoardControl $saved '預約服務'
    Close-BoardWindow $saved
    if (!$reopened.WaitForExit(5000) -or $reopened.ExitCode) { throw 'Shutdown after reopening' }
    'PASS Windows UI Automation, workspace persistence'
} finally {
    Stop-BoardTestProcess $reopened
}
$setup = (Resolve-Path -LiteralPath (Join-Path $Package 'wb-workspace.exe')).Path
$practice = Join-Path $directory '練習區'
$created = & $setup demo --output $practice | ConvertFrom-Json
if ($LASTEXITCODE -or !$created.ok -or $created.cards -ne 7 -or $created.tasks -ne 4) { throw 'Demo creation' }
$demoArguments = '--local-sprint --data-dir "' + $practice + '"'
try {
    $demo = Start-BoardWindow $demoArguments
    $mainWindow = Wait-BoardWindow $demo
    $null = Find-BoardControl $mainWindow '預約服務 · 操作範例'
    Invoke-BoardControl $mainWindow 'Sprint 看板'
    $null = Find-BoardControl $mainWindow '資料來源　本機產品'
    $null = Find-BoardControl $mainWindow '設計無空位的提示'
    if (Test-Path -LiteralPath (Join-Path $practice 'sprints')) { throw 'Unexpected Azure profile' }
    Invoke-BoardControl $mainWindow 'AI 工作區'
    Invoke-BoardControl $mainWindow '工作流與觀察'
    $null = Find-BoardControl $mainWindow 'review · 試用時段查詢'
    Invoke-BoardControl $mainWindow '認領任務'
    Invoke-BoardControl $mainWindow '確認認領任務'
    $null = Find-BoardControl $mainWindow 'demo-appointments · 修訂 11 · 進行中'
    Assert-BoardStandalone $demo
    Close-BoardWindow $mainWindow
    if (!$demo.WaitForExit(5000) -or $demo.ExitCode) { throw 'Demo shutdown' }
} finally {
    Stop-BoardTestProcess $demo
}
try {
    $again = Start-BoardWindow $demoArguments
    $reopenedDemo = Wait-BoardWindow $again
    $null = Find-BoardControl $reopenedDemo '預約服務 · 操作範例'
    Invoke-BoardControl $reopenedDemo '工作流與觀察'
    $null = Find-BoardControl $reopenedDemo 'demo-appointments · 修訂 11 · 進行中'
    Invoke-BoardControl $reopenedDemo 'Sprint 看板'
    Invoke-BoardControl $reopenedDemo '資料來源　本機產品'
    Invoke-BoardControl $reopenedDemo 'Azure DevOps'
    $null = Find-BoardControl $reopenedDemo '離線模擬'
    Invoke-BoardControl $reopenedDemo 'AI 工作區'
    $null = Find-BoardControl $reopenedDemo 'review · 試用時段查詢'
    Close-BoardWindow $reopenedDemo
    if (!$again.WaitForExit(5000) -or $again.ExitCode) { throw 'Reopened demo shutdown' }
    'PASS Demo opens on the local Sprint, claims a task, reopens and can switch to offline Azure'
} finally {
    Stop-BoardTestProcess $again
}
$metrics | ConvertTo-Json -Compress
